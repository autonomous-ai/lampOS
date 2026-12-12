"""Play Friday's frozen three-arm order on lamp-dbda, one arm per case, then restore.

Every case sets its arm with one systemd drop-in, restarts the voice, reads the
running settings, records, plays one frozen clip, records the rest of the
capture window and reads the settings again. The arm changes case by case in
the frozen rotation. Whatever stops the run, the drop-in is removed, the
voice is restarted on its product unit and its absence is confirmed.

The Mac-side recorder and player are the holder's own commands, named in the
config. This script never installs a voice binary: the holder stages the
reviewed build first, and every settings read checks the running binary.
"""

import argparse
import hashlib
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path
from zoneinfo import ZoneInfo

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import arm_settings  # noqa: E402

# The holder's private guard (a port of Third's row-1210-v4 guard.py, the 10 Dec
# rule for any lamp-voice restart): staged on the lamp and checked against this.
GUARD_SHA = "d290e66cf693b4c25bbe52f9c97335ed7f3a56335d9cf0c25b79dfc70ede0be1"
GUARD_WITHIN = 480  # the gate's 300 s, the restart's 60 s, its 30 s and 90 s
ORDER_SHA = "0277585c53ccab42e166e4c5063cc61cb9ea532b75952f578aa6768130242f11"
DROPIN = "/run/systemd/system/lamp-voice.service.d/zz-9658-friday.conf"
STAGE = "/var/lib/9658-friday."
UNIT = "lamp-voice.service"
ZONE = ZoneInfo("Asia/Ho_Chi_Minh")
# Set in every arm: the product unit sets neither, and both booked arms used them.
BASE_ENV = {"LAMP_SECOND_PREPARED": "on", "LAMP_SECOND_STAGE_CLOCKS": "on"}


class Stop(Exception):
    """A condition that ends the run before its next case."""


# The near route as a kit option, off unless given: the voice's existing address
# settings, the same in every arm (the first builder, 9 Dec 18:22).
NEAR = {"chat": "LAMP_SECOND_DEEPSEEK_BASE_URL", "speech": "LAMP_SECOND_SPEECH_BASE_URL"}


def near_url(value):
    if not re.fullmatch(r"https://[A-Za-z0-9.-]+(?::[0-9]{1,5})?(?:/[A-Za-z0-9._~/-]*)?", value):
        raise ValueError("a near address must be an https URL with a host")
    return value


def arm_env(arm, near=None):
    env = dict(BASE_ENV)
    for service, url in (near or {}).items():
        env[NEAR[service]] = near_url(url)
    env.update({k: v for k, v in arm_settings.ARMS[arm].items() if v != "unset"})
    return env


def dropin(arm, near=None):
    lines = ["[Service]"] + [f"Environment={k}={v}" for k, v in sorted(arm_env(arm, near).items())]
    return "\n".join(lines) + "\n"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


class Lamp:
    """The lamp, reached with `ssh` (or the dry-run fake): a fixed set of commands."""

    def __init__(self, ssh, log, near=None, guard=None):
        self.ssh, self.log, self.stage, self.near, self.guard = ssh, log, None, near, guard

    def run(self, command, data=None, timeout=60):
        self.log(f"lamp: {command.splitlines()[0]}")
        done = subprocess.run(
            [*self.ssh, command], input=data or b"", capture_output=True, timeout=timeout
        )
        if done.returncode:
            raise Stop(f"lamp command failed ({done.returncode}): {command.splitlines()[0]}")
        return done.stdout.decode()

    def dropin_state(self):
        state = self.run(f"if test -e {DROPIN}; then echo present; else echo absent; fi").strip()
        if state not in ("present", "absent"):
            raise Stop("the drop-in's state could not be read")
        return state

    def stage_settings(self):
        stage = self.run(f"umask 077; mktemp -d {STAGE}XXXXXX").strip()
        if not re.fullmatch(re.escape(STAGE) + "[A-Za-z0-9]{6}", stage):
            raise Stop("unexpected staging path")
        self.stage = stage
        sources = {name: (BASE / name).read_bytes()
                   for name in ("arm_settings.py", "endpoint_tiers.py", "case_stages.py")}
        if self.guard is not None:
            guard = Path(self.guard).read_bytes()
            if sha256(guard) != GUARD_SHA:
                raise Stop("the guard is not the pinned one")
            sources["guard_fri.py"] = guard
        for name, source in sources.items():
            echoed = self.run(
                f"cd {stage} && cat > {name} && sha256sum {name}", data=source
            ).split()[0]
            if echoed != sha256(source):
                raise Stop(f"the staged {name} differs")

    def guarded(self, command, data=b""):
        """A restart only through the guard: GUARD OK, or a stop with its reason."""
        out = self.run(f"cd {self.stage} && python3 -I guard_fri.py {command} || true", data=data,
                       timeout=GUARD_WITHIN + 60).strip().splitlines()
        last = out[-1] if out else ""
        if not last.startswith("GUARD OK"):
            raise Stop(f"guard: {last or 'no answer'}")

    def voice_state(self):
        """lamp-voice's ActiveState and NRestarts: between a block's guarded restarts
        nothing else restarts it, so a change means it went down mid-block."""
        out = self.run(f"systemctl show -p ActiveState -p NRestarts {UNIT}")
        state = dict(line.split("=", 1) for line in out.splitlines() if "=" in line)
        if not state.get("NRestarts", "").isdigit() or not state.get("ActiveState"):
            raise Stop("the voice's state could not be read")
        return state["ActiveState"], int(state["NRestarts"])

    def set_arm(self, arm, ready_within):
        self.guarded("arm-env", dropin(arm, self.near).encode())
        self.wait_active(ready_within)

    def wait_active(self, within):
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            if self.run(f"systemctl is-active {UNIT} || true").strip() == "active":
                return
            time.sleep(0.5)
        raise Stop("the voice did not become active")

    def route_counts(self, since_s, timeout=60):
        """Counts of this case's journal lines since its restart, never their text:
        relay routes, and early chats begun, kept and dropped (the keep rate)."""
        out = self.run(
            f"journalctl -u {UNIT} --since @{since_s} --no-pager -o cat | awk '"
            "/routes: chat near/{n++} /routes: .*speech near/{s++} /route=fallback/{f++} "
            "/chat is begun on the line.s early words/{b++} "
            "/chat begun on its early words is kept/{k++} "
            "/chat begun on its early words is dropped/{d++} "
            "/made a sound while its chat had not begun/{c++} "
            "END{print n+0, f+0, b+0, k+0, d+0, s+0, c+0}'",
            timeout=timeout,
        ).split()
        if len(out) != 7 or not all(x.isdigit() for x in out):
            raise Stop("the journal counts could not be read")
        # cued: the wait sound played before chat began (CUE_AFTER), which the
        # first-reply-sound measure takes as the reply's start.
        keys = ("chat_near", "fallback", "early_begun", "early_kept", "early_dropped", "speech_near", "cued")
        return dict(zip(keys, map(int, out)))

    def chat_usage(self, since_s, timeout=10):
        """Each chat answer's first-content ms, prompt tokens and cached tokens
        since this case's restart, from the voice's own `chat answer:` line."""
        out = self.run(
            f"journalctl -u {UNIT} --since @{since_s} --no-pager -o cat | "
            "grep -o 'chat answer: its first words or call [0-9]* ms.*; [0-9]* prompt tokens, [0-9]* from the cache' | "
            "sed -E 's/.*call ([0-9]+) ms.*; ([0-9]+) prompt tokens, ([0-9]+) from the cache/\\1 \\2 \\3/' || true",
            timeout=timeout,
        )
        rows = [line.split() for line in out.splitlines() if line.strip()]
        if not all(len(r) == 3 and all(x.isdigit() for x in r) for r in rows):
            raise Stop("the chat usage could not be read")
        return [dict(first_ms=int(a), prompt_tokens=int(b), cached_tokens=int(c)) for a, b, c in rows]

    def chat_requests(self, since_s, timeout=10):
        """Each chat request's bytes, messages, tools and answer-began ms since
        this case's restart, from the voice's own `chat request …` line."""
        out = self.run(
            f"journalctl -u {UNIT} --since @{since_s} --no-pager -o cat | "
            "grep -o 'chat request [0-9]* bytes, [0-9]* messages, [0-9]* tools; its answer began in [0-9]* ms' | "
            "sed -E 's/chat request ([0-9]+) bytes, ([0-9]+) messages, ([0-9]+) tools; its answer began in ([0-9]+) ms/\\1 \\2 \\3 \\4/' || true",
            timeout=timeout,
        )
        rows = [line.split() for line in out.splitlines() if line.strip()]
        if not all(len(r) == 4 and all(x.isdigit() for x in r) for r in rows):
            raise Stop("the chat requests could not be read")
        keys = ("bytes", "messages", "tools", "answer_began_ms")
        return [dict(zip(keys, map(int, r))) for r in rows]

    def speech_first_pieces(self, since_s, timeout=10):
        """Each answer's first speech piece since this case's restart: its
        connection (`reused`, `new` or `socket`) and its first audio byte's ms
        after it went, from the voice's own `ElevenLabs piece 1: …` line
        (tts.rs `told`, #9658: whether `LAMP_SECOND_SPEECH_WARM_SOON` is owed)."""
        out = self.run(
            f"journalctl -u {UNIT} --since @{since_s} --no-pager -o cat | "
            "grep -oE 'piece 1: [0-9]+ chars, sent [0-9]+ ms after the words were heard on (a reused connection|a new connection|the speech socket opened [0-9]+ ms before); its first audio byte [0-9]+ ms' | "
            "sed -E 's/.* on (a reused connection|a new connection|the speech socket[^;]*); its first audio byte ([0-9]+) ms/\\1|\\2/; s/^a reused connection/reused/; s/^a new connection/new/; s/^the speech socket[^|]*/socket/' || true",
            timeout=timeout,
        )
        rows = [line.split("|") for line in out.splitlines() if line.strip()]
        if not all(len(r) == 2 and r[0] in ("reused", "new", "socket") and r[1].isdigit() for r in rows):
            raise Stop("the speech pieces could not be read")
        return [dict(connection=r[0], first_audio_ms=int(r[1])) for r in rows]

    def endpoint_waits(self, invocation, since_s, timeout=10):
        """This case's end-of-turn quiet waits, from its own session records since its start."""
        out = json.loads(self.run(
            f"cd {self.stage} && python3 -I endpoint_tiers.py {invocation} {int(since_s)}", timeout=timeout
        ))
        waits = out["quiet_ms"]
        # A played case always has at least one end of turn: an empty read means
        # the records were not found, so it counts as unread, never as none.
        if not waits or not all(type(w) is int and w >= 0 for w in waits):
            raise Stop("the endpoint waits could not be read")
        return waits

    def answer_stages(self, invocation, since_s, timeout=10):
        """This case's answer stages since its start (turn, decided_at_us, cue_ms,
        first_answer_audio_ms; numbers only): they mark a wait sound and the
        answer's own first audio, so the goal's measure can skip the cue."""
        out = json.loads(self.run(
            f"cd {self.stage} && python3 -I case_stages.py {invocation} {int(since_s)}", timeout=timeout
        ))
        stages = out["stages"]
        if not isinstance(stages, list) or not all(isinstance(s, dict) for s in stages):
            raise Stop("the answer stages could not be read")
        return stages

    def observe(self):
        return json.loads(self.run(f"cd {self.stage} && python3 -I arm_settings.py observe"))

    def restore(self, ready_within):
        # The back timer's form: the gate is tried again for up to 10 min, never a bare restart.
        self.guarded(f"back --until {int(time.time()) + 600}")
        self.wait_active(ready_within)
        if self.dropin_state() != "absent":
            raise Stop("the drop-in is still present")

    def cleanup(self):
        if self.stage:
            self.run(f"rm -rf {self.stage}")
            self.stage = None

    def stages_again(self, reads):
        """Each block's answer stages read again, once its voice has stopped and its
        session files are written (12 Dec: read seconds after a case, 158 of 159 came
        back empty). `reads`: (attempt, invocation, since_s) per played case. A case
        gets its block's records from the block's first case on; the case reader
        keeps only its own (its request, its line-end decision at most 5 s before the bus verdict)."""
        first = {}
        for _, invocation, since in reads:
            first.setdefault(invocation, since)
        block = {inv: self.answer_stages(inv, since, timeout=30) for inv, since in first.items()}
        return [(attempt, block[invocation]) for attempt, invocation, _ in reads]


def local(template, **values):
    command = template.format(**{k: shlex.quote(str(v)) for k, v in values.items()})
    return subprocess.run(command, shell=True, capture_output=True, text=True, timeout=120)


def wall_ns():
    return time.time_ns()


def sleep_until(monotonic):
    while (left := monotonic - time.monotonic()) > 0:
        time.sleep(min(left, 0.5))


def last_start_ns(spec):
    if spec.isdigit():
        return int(spec)
    return int(datetime.fromisoformat(spec).replace(tzinfo=ZONE).timestamp() * 1e9)


def load_inputs(path, order):
    inputs = json.loads(path.read_bytes())
    for case in order:
        row = inputs.get(case["clip"])
        if not row or not re.fullmatch("[0-9a-f]{64}", row.get("sha256", "")):
            raise Stop(f"no verified input for clip {case['clip']}")
    return inputs


def run(args):
    raw = args.order.read_bytes()
    if sha256(raw) != ORDER_SHA:
        raise SystemExit("wrong frozen order")
    order = json.loads(raw)
    config = json.loads(args.config.read_bytes())
    inputs = load_inputs(args.inputs, order)
    out = args.out
    out.mkdir(mode=0o700)
    (out / "cases").mkdir()
    ledger = (out / "ledger.jsonl").open("a")
    journal = (out / "run.log").open("a")

    def log(line):
        journal.write(f"{wall_ns()} {line}\n")
        journal.flush()

    def write(row):
        ledger.write(json.dumps(row, separators=(",", ":")) + "\n")
        ledger.flush()
        os.fsync(ledger.fileno())

    def interrupted(*_):
        raise Stop("interrupted")

    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    near = {k: v for k, v in (("chat", args.near_chat_url), ("speech", args.near_speech_url)) if v}
    for url in near.values():
        near_url(url)
    lamp = Lamp(shlex.split(args.ssh), log, near, args.guard)
    played, outcome, changed, previous_end = [], "incomplete", False, None
    stage_reads = []  # (attempt, invocation, since_s) per played case, read again after
    block, ready, block_state = None, None, None
    # The case in progress and whether its recorder runs, for an interrupted run.
    current, recording, play_started, stop_confirmed = None, False, False, None
    stop_at = last_start_ns(args.last_start)
    try:
        if lamp.dropin_state() != "absent":
            raise Stop(f"{DROPIN} is already on the lamp: nothing changed")
        lamp.stage_settings()
        for case in order:
            n = case["attempt"]
            if wall_ns() >= stop_at:
                write(dict(case, played=False, reason="after_last_start"))
                continue
            changed = True
            current, recording, play_started, stop_confirmed = case, False, False, None
            # Journal reads count from this case's own start: a block's cases share one voice.
            case_since_s = wall_ns() // 1_000_000_000
            if case["block"] != block:
                lamp.set_arm(case["arm"], args.ready_within)
                block, ready = case["block"], time.monotonic()
                block_state = lamp.voice_state()
            # The voice must still be the block's: up, never restarted by systemd since
            # (Reviewer 3: nothing else watches it between the guarded restarts). A change
            # stops the run, and the restore's guard rolls a down voice back.
            if lamp.voice_state() != block_state or block_state[0] != "active":
                raise Stop(f"attempt {n}: the voice went down or restarted itself mid-block")
            before = lamp.observe()
            if before["voice_sha256"] != args.voice_sha256:
                raise Stop("the running voice is not the reviewed build")
            wanted = arm_settings.ARMS[case["arm"]]
            if any(before["flags"][k] != v for k, v in wanted.items()):
                raise Stop(f"attempt {n}: the {case['arm']} arm was not observed")
            segment = out / "segments" / f"{n:03d}"
            segment.mkdir(parents=True)
            recording = True  # a start that failed half-way is still stopped below
            if local(config["record_start"], attempt=n, segment=segment).returncode:
                raise Stop(f"attempt {n}: the recorder did not start")
            # The rest runs from the previous capture's end, so the restart overlaps
            # it; the voice still gets `settle` seconds after it is active.
            start_rest = ready if previous_end is None else previous_end
            sleep_until(max(start_rest + args.rest, ready + args.settle))
            clip = inputs[case["clip"]]
            wav = Path(clip["wav"])
            if sha256(wav.read_bytes()) != clip["sha256"]:
                raise Stop(f"attempt {n}: clip {case['clip']} changed")
            play_start, began = wall_ns(), time.monotonic()
            play_started = True
            played_ok = local(config["play"], wav=wav, level=clip["level"]).returncode == 0
            play_end = wall_ns()
            sleep_until(began + args.capture)
            previous_end = time.monotonic()
            stopped = False
            for _ in range(2):
                local(config["record_stop"], attempt=n, segment=segment)
                check = local(config["record_stopped"], attempt=n, segment=segment)
                if check.returncode == 0 and check.stdout.strip() == "stopped":
                    stopped = True
                    break
            recording, stop_confirmed = not stopped, stopped
            if lamp.voice_state() != block_state:
                raise Stop(f"attempt {n}: the voice went down or restarted itself during the case")
            after = lamp.observe()
            try:
                routes = lamp.route_counts(case_since_s, timeout=10)
            except (Stop, subprocess.SubprocessError):
                routes = None  # a missing count never stops the measurement
            try:
                chat_usage = lamp.chat_usage(case_since_s)
            except (Stop, subprocess.SubprocessError):
                chat_usage = None
            try:
                chat_requests = lamp.chat_requests(case_since_s)
            except (Stop, subprocess.SubprocessError):
                chat_requests = None
            try:
                speech_first = lamp.speech_first_pieces(case_since_s)
            except (Stop, subprocess.SubprocessError):
                speech_first = None
            try:
                endpoint_quiet_ms = lamp.endpoint_waits(before["invocation"], case_since_s)
            except (Stop, subprocess.SubprocessError, ValueError, KeyError):
                endpoint_quiet_ms = None
            stage_reads.append((n, before["invocation"], case_since_s))
            try:
                answer_stages = lamp.answer_stages(before["invocation"], case_since_s)
            except (Stop, subprocess.SubprocessError, ValueError, KeyError):
                answer_stages = None  # unread: the case's answer start stays untimed

            files = {}
            for name, receipt in (("before", before), ("after", after)):
                data = json.dumps(receipt, sort_keys=True).encode()
                (out / "cases" / f"{n:03d}-{name}.json").write_bytes(data)
                files[name] = sha256(data)
            write(
                dict(
                    case,
                    played=played_ok,
                    reason=None if played_ok else "player_failed",
                    wav_sha256=clip["sha256"],
                    level=clip["level"],
                    play_start_ns=play_start,
                    play_end_ns=play_end,
                    settings_sha256=files,
                    recorder_stopped=stopped,
                    routes=routes,
                    endpoint_quiet_ms=endpoint_quiet_ms,
                    chat_usage=chat_usage,
                    chat_requests=chat_requests,
                    speech_first=speech_first,
                    answer_stages=answer_stages,
                )
            )
            played.append((case["arm"], before, after))
            current = None
            if not stopped:
                raise Stop("RECORDER NOT STOPPED")
        outcome = "complete"
    except Stop as stop:
        outcome = str(stop)
        log(f"STOP {outcome}")
    except BaseException as failure:
        outcome = f"error: {type(failure).__name__}: {failure}"
        log(f"STOP {outcome}")
        raise
    finally:
        # Nothing may cut the clean-up short.
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        if current is not None:
            segment = out / "segments" / f"{current['attempt']:03d}"
            stopped = stop_confirmed  # None: never started; True: already confirmed
            if recording:
                stopped = False
                for _ in range(2):
                    try:
                        local(config["record_stop"], attempt=current["attempt"], segment=segment)
                        check = local(config["record_stopped"], attempt=current["attempt"], segment=segment)
                    except (subprocess.SubprocessError, OSError):
                        continue
                    if check.returncode == 0 and check.stdout.strip() == "stopped":
                        stopped = True
                        break
                if not stopped:
                    log("RECORDER NOT STOPPED")
            write(dict(current, played=False, reason="interrupted",
                       play_started=play_started, recorder_stopped=stopped))
        done = {json.loads(line)["attempt"] for line in (out / "ledger.jsonl").read_text().splitlines()}
        for case in order:
            if case["attempt"] not in done:
                write(dict(case, played=False, reason="not_reached"))
        restored = "PRODUCT NOT RESTORED"
        if changed or lamp.stage:
            try:
                lamp.restore(args.ready_within)
                restored = "PRODUCT RESTORED"
            except (Stop, subprocess.SubprocessError, OSError) as failure:
                log(f"restore failed: {failure}")
            if restored == "PRODUCT RESTORED" and stage_reads:
                try:
                    again = lamp.stages_again(stage_reads)
                    (out / "stages-after.jsonl").write_text(
                        "".join(json.dumps(dict(attempt=a, answer_stages=s)) + "\n" for a, s in again)
                    )
                except (Stop, subprocess.SubprocessError, OSError, ValueError, KeyError) as failure:
                    log(f"stages not read again: {failure}")
            # As before: the stage folder goes only once the product is back (a failed
            # restore leaves the staged guard for the back timer).
            if restored == "PRODUCT RESTORED":
                try:
                    lamp.cleanup()
                except (Stop, subprocess.SubprocessError, OSError) as failure:
                    log(f"stage folder not removed: {failure}")
        else:
            restored = "PRODUCT UNCHANGED"
        verdict = None
        if played:
            try:
                verdict = arm_settings.verify_cases(args.voice_sha256, played)
            except ValueError as failure:
                verdict = {"error": str(failure)}
        summary = dict(
            near_route=sorted(near),
            outcome=outcome,
            product=restored,
            played={a: sum(1 for x, _, _ in played if x == a) for a in arm_settings.ARMS},
            settings=verdict,
        )
        (out / "summary.json").write_text(json.dumps(summary, indent=1) + "\n")
        print(json.dumps(summary))
        print(restored)
        ledger.close()
        journal.close()
    ok = outcome == "complete"
    good = verdict is None or "error" not in verdict
    return 0 if ok and good and restored == "PRODUCT RESTORED" else 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("order", type=Path, help="friday-three-order.json")
    parser.add_argument("inputs", type=Path, help="clip -> {wav, sha256, level}")
    parser.add_argument("config", type=Path, help="recorder and player commands")
    parser.add_argument("voice_sha256", help="the reviewed lamp-voice build")
    parser.add_argument("out", type=Path)
    parser.add_argument(
        "--ssh",
        default="ssh -o BatchMode=yes -o StrictHostKeyChecking=yes lamp-dbda",
        help="how to reach the lamp",
    )
    parser.add_argument("--last-start", default="2026-12-11T07:45:00")
    parser.add_argument("--rest", type=float, default=22.0)
    parser.add_argument("--capture", type=float, default=20.0)
    parser.add_argument("--settle", type=float, default=8.0, help="minimum seconds after the restart")
    parser.add_argument("--near-chat-url", help="off unless set: the chat's near relay address, every arm")
    parser.add_argument("--near-speech-url", help="off unless set: speech's near relay address, every arm")
    parser.add_argument("--ready-within", type=float, default=60.0)
    parser.add_argument("--guard", type=Path, required=True,
                        help="the holder's guard_fri.py (private; checked against GUARD_SHA)")
    return run(parser.parse_args(argv))


if __name__ == "__main__":
    sys.exit(main())
