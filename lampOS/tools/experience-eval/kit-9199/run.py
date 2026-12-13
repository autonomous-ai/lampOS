#!/usr/bin/env python3
# The experience eval (first builder, 30 Nov 2026): plays the scene kit near a lamp from this Mac, follows the
# lamp's journals, puts the lamp back, and scores. Or, with --real-use HOURS, scores the lamp's last hours of real use
# without playing anything. Counts and times only: no person's words are read or kept.
import argparse, json, os, random, subprocess, sys, threading, time, datetime
from contextlib import contextmanager
import math
import shlex
import tempfile

# Minutes a block waits for 60 s with no heard line before it gives up (rc 4).
QUIET_WAIT_MIN = 40

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scenes, score  # noqa: E402
import journal_counts
import speaker_client
import timer_client

HERE = os.path.dirname(os.path.abspath(__file__))
# user@host from the team's lamp table (lamphost.sh, set by run.sh / row-9784.sh); no lamp is kept in the repo.
# The team kits' options; the clock batch opens its own ControlMaster (clock_connection).
HOST = os.environ.get("LAMP_SSH_TARGET", "LAMP_SSH_TARGET-not-set")
# LAMP_SSH_OPTS: extra options, split on spaces as lamphost.sh checked them (#10108's ROW).
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "ControlPath=none",
       "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", *os.environ.get("LAMP_SSH_OPTS", "").split(), HOST]
UNITS = ["lamp-voice", "lamp-name", "lamp-policy", "lamp-actions", "lamp-controls", "lamp-schedule", "lamp-body",
         "lamp-skills"]
lines, lock = [], threading.Condition()
LOG = None
PLAYS_PATH = None
PLAY_CLOCK_OFFSET = None
PLAY_CLOCK_UNCERTAINTY = None
RECORDER = None
DECODER = None
CLOCK_ERROR_S = None
ACOUSTIC_ENABLED = False
ACOUSTIC_SOURCES = {}
LAST_SYNTHETIC_PLAY = None
LAST_SAID = None   # (text, voice, t0, t1) of the last line said, so its play record names the kit's voice (#10173)
FOLLOW_PROCESS = None
FOLLOW_THREAD = None
FOLLOW_DROPPED = 0
FOLLOW_METADATA_INVALID = 0


def now():
    return time.time()


def log(msg):
    s = f"{datetime.datetime.now().strftime('%H:%M:%S.%f')[:-3]} {msg}"
    print(s, flush=True)
    with open(LOG, "a") as f:
        f.write(s + "\n")


def lamp(cmd, stdin=None, timeout=120):
    r = subprocess.run(SSH + [cmd], input=stdin, capture_output=True, text=True, timeout=timeout)
    return (r.stdout + r.stderr).strip()


def lamp_source(name):
    with open(os.path.join(HERE, "lamp", name)) as f:
        return f.read()


def lamp_script(name, *args):
    """lamp/call.sh first, so every script has call() without a helper file on the lamp."""
    return lamp("bash -s " + " ".join(args), stdin=lamp_source("call.sh") + lamp_source(name))


@contextmanager
def clock_connection():
    """Own one SSH master for a sampling batch, including bounded teardown."""
    # A short, private run-owned directory fits macOS's Unix socket path limit.
    with tempfile.TemporaryDirectory(prefix="eval-clock-", dir="/tmp") as directory:
        shared = list(SSH)
        shared[shared.index("ControlPath=none")] = "ControlPath=" + os.path.join(directory, "ssh")
        master = subprocess.Popen(shared[:-1] + ["-o", "ControlMaster=yes", "-o", "ControlPersist=no",
                                                "-N", shared[-1]],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        # If the master disappears, fail instead of opening another connection.
        client = shared[:-1] + ["-o", "ControlMaster=no", "-o", "ProxyCommand=false", shared[-1]]
        try:
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                if master.poll() is not None:
                    raise RuntimeError("clock_sync_connection_failed")
                ready = subprocess.run(client[:-1] + ["-O", "check", client[-1]],
                                       capture_output=True, timeout=2)
                if ready.returncode == 0:
                    break
                time.sleep(.05)
            else:
                raise RuntimeError("clock_sync_connection_timeout")
            yield client
        finally:
            try:
                subprocess.run(client[:-1] + ["-O", "exit", client[-1]], capture_output=True, timeout=2)
            except (OSError, subprocess.TimeoutExpired):
                pass
            finally:
                try:
                    master.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    master.terminate()
                    try:
                        master.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        master.kill()
                        master.wait(timeout=3)


def clock_offset():
    """lamp clock − Mac clock, from the fastest of 5 warm SSH round trips."""
    global CLOCK_ERROR_S
    CLOCK_ERROR_S = None
    best = None
    with clock_connection() as client:
        for _ in range(5):
            a = now()
            try:
                result = subprocess.run(client + ["date +%s.%N"], capture_output=True, text=True, timeout=10)
            except subprocess.TimeoutExpired:
                continue
            b = now()
            if result.returncode != 0:
                continue
            try:
                off = float(result.stdout.strip()) - (a + b) / 2
            except ValueError:
                continue
            if not math.isfinite(off) or b < a:
                continue
            if best is None or b - a < best[0]:
                best = (b - a, off)
    CLOCK_ERROR_S = best[0] / 2 if best else None
    return best[1] if best else 0.0


def follow(path):
    global FOLLOW_PROCESS, FOLLOW_DROPPED, FOLLOW_METADATA_INVALID
    cmd = "sudo -n journalctl -f -n 0 -o json " + " ".join(f"-u {u}" for u in UNITS)
    p = subprocess.Popen(SSH + [cmd], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
    FOLLOW_PROCESS = p
    with open(path, "a") as f:
        for raw in p.stdout:
            fixed = journal_counts.sanitize(raw)
            if fixed == journal_counts.INVALID_METADATA:
                FOLLOW_METADATA_INVALID += 1
                f.write(fixed); f.flush()
                continue
            if fixed is None:
                FOLLOW_DROPPED += 1
                continue
            f.write(fixed); f.flush()
            ev = score.parse([fixed])
            if ev:
                with lock:
                    lines.append(ev[0]); lock.notify_all()
    return p


def stop_follow():
    global FOLLOW_PROCESS, FOLLOW_THREAD
    if FOLLOW_PROCESS is not None:
        p, FOLLOW_PROCESS = FOLLOW_PROCESS, None
        if p.poll() is None:
            p.terminate()
            try:
                p.wait(timeout=3)
            except subprocess.TimeoutExpired:
                p.kill(); p.wait(timeout=3)
        if FOLLOW_THREAD is not None:
            FOLLOW_THREAD.join(timeout=3)
        p.stdout.close()
    FOLLOW_THREAD = None


def mark():
    with lock:
        return len(lines)


def wait_for(pred, start, timeout):
    end = now() + timeout
    with lock:
        i = start
        while True:
            while i < len(lines):
                if pred(lines[i]):
                    return i, lines[i]
                i += 1
            left = end - now()
            if left <= 0:
                return None, None
            lock.wait(left)


# PLAY_AT (row-9784.sh, a lamp whose speaker is another Mac): ~/lamp-rows/v2/play-at.sh, with LAMP_SPEAKER set.
# PLAY_AT_RTT_S: one ssh round trip to that Mac, measured by the kit's volume read; added to the clock uncertainty.
PLAY_AT = os.environ.get("PLAY_AT")
PLAY_AT_RTT_S = float(os.environ.get("PLAY_AT_RTT_S") or 0) if PLAY_AT else 0.0


def say_remote(text, voice):
    """Render the line here (same voice, default rate) and play it on the lamp's Mac with play-at.sh, which blocks
    until the remote afplay ends. t1 = its return (after the real end); t0 = t1 - clip length - one ssh round trip,
    so [t0, t1] brackets the remote playback to within that round trip; the call start bounds t0 from below (a new
    clip is copied first, so the call starts well before the sound)."""
    import wave
    with tempfile.TemporaryDirectory() as d:
        aiff, wav = os.path.join(d, "line.aiff"), os.path.join(d, "line.wav")
        subprocess.run(["say", "-o", aiff] + (["-v", voice] if voice else []) + [text], check=True)
        subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16", aiff, wav], check=True)
        with wave.open(wav) as w:
            length = w.getnframes() / w.getframerate()
        start = now()
        rc = subprocess.run([PLAY_AT, wav]).returncode
        t1 = now()
        if rc != 0:   # Sixth's HOLD 14:34: an unplayed line timed as played would score the lamp's silence as a miss
            log("PLAY-FAIL: play-at.sh rc %d on the lamp's Mac; the run stops (VOID), never scored" % rc)
            raise SystemExit(5)
    return max(start, t1 - length - PLAY_AT_RTT_S), t1


def say(text, voice=None):
    global LAST_SYNTHETIC_PLAY, LAST_SAID
    if speaker_client.enabled():
        try:
            if PLAY_AT:
                raise RuntimeError('owned_remote_conflict')
            t0, t1 = speaker_client.say(text, voice)
        except Exception:
            log('PLAY-FAIL: local owner receipt incomplete; comparison stopped')
            raise SystemExit(5)
    elif PLAY_AT:
        t0, t1 = say_remote(text, voice)
    else:
        t0 = now()
        subprocess.run(["say"] + (["-v", voice] if voice else []) + [text])
        t1 = now()
    if ACOUSTIC_ENABLED:
        LAST_SYNTHETIC_PLAY = (text, voice, t0, t1)
    LAST_SAID = (text, voice, t0, t1)
    return t0, t1


def record_play(plays, scene, i, text, t0, t1, *, role="line", scored=True, named=False):
    """Append counts and measured Mac times; IDs are unique within this run's append-only list."""
    record = {"scene": scene, "i": i, "role": role, "scored": scored,
              "utterance_id": f"utterance-{len(plays)}", "t0": t0, "t1": t1,
              "word_count": len(text.split()),
              "expect": "hold" if scene in ("D", "G") else "answer"}
    if speaker_client.enabled():
        record["timing_source"] = "local_owner_process"
    if named:
        record["named"] = True   # C: a follow-up said as a fresh call after a miss (#10173)
    # The kit's synthetic voice that said it (a macOS voice name, never a person), for the split by voice (#10173).
    if LAST_SAID is not None and LAST_SAID[1] and (text, t0, t1) == (LAST_SAID[0], *LAST_SAID[2:]):
        record["voice"] = LAST_SAID[1]
    plays.append(record)
    if (ACOUSTIC_ENABLED and LAST_SYNTHETIC_PLAY is not None and
            (text, t0, t1) == (LAST_SYNTHETIC_PLAY[0], *LAST_SYNTHETIC_PLAY[2:])):
        ACOUSTIC_SOURCES[record['utterance_id']] = LAST_SYNTHETIC_PLAY[:2]
    save_play_checkpoint(plays)
    if RECORDER is not None:
        RECORDER.check()
    return record


def save_play_checkpoint(plays):
    """Keep measured times even if later scoring or restoration fails."""
    if PLAYS_PATH is None:
        return
    value = {"play_schema": "experience-plays/2", "plays": plays,
             "clock_offset_s": PLAY_CLOCK_OFFSET}
    if PLAY_CLOCK_UNCERTAINTY is not None:
        value["clock_uncertainty_s"] = PLAY_CLOCK_UNCERTAINTY
    write_json(PLAYS_PATH, value)


def write_json(path, value):
    """Close a complete temporary file before replacing preserved evidence."""
    temporary = path + ".tmp"
    with open(temporary, "w") as stream:
        json.dump(value, stream, allow_nan=False)
        stream.write("\n")
    os.replace(temporary, path)


def reminder_evidence(reminder, offset):
    """A nearby speaker event alone cannot identify the timer's answer."""
    return {"due_lamp_s": reminder["due_mac"] + offset,
            "offered_lamp_s": reminder.get("offered_lamp"),
            "candidate_speech_lamp_s": reminder.get("spoken_lamp"),
            "output_association": "unknown", "due_to_speech_s": None,
            "over_a_line": None}


def outcome_after(m, timeout=14.0):
    """The first 'answer is played' or 'held back' after mark m."""
    i, ev = wait_for(lambda e: "its answer is played" in e[2] or "its answer is held back" in e[2], m, timeout)
    return ev


def speech_end_after(m, first_timeout=12.0, settle=2.5):
    """Waits for the lamp's speaker pieces after mark m; returns the audible end in lamp time, or None."""
    i, ev = wait_for(lambda e: "handed to the speaker" in e[2], m, first_timeout)
    if ev is None:
        return None
    end = ev[0] + int(score.RX["speaker"].search(ev[2]).group(3)) / 1000.0
    j = i + 1
    while True:
        k, more = wait_for(lambda e: "handed to the speaker" in e[2], j, settle)
        if more is None:
            return end
        end = max(end, more[0] + int(score.RX["speaker"].search(more[2]).group(3)) / 1000.0)
        j = k + 1


# #10173 (the PM's c7627503646 point 5): scene B's pauses straddle the coordinator's 2.5 s at-once window after a bare
# name and reach toward the look's 5 s hold, the same by line index in both arms (so the paired compare holds). A
# --pause given on the command line still sets one pause for every B line.
B_PAUSES = (1.5, 2.5, 3.5, 4.5)


def b_pause(args, i):
    return args.pause if args.pause is not None else B_PAUSES[i % len(B_PAUSES)]


def quiet_gap(last_end_lamp, offset, gap=22.0):
    """Sleep until `gap` s after the lamp's last audible end, so a fresh call is a call, not a follow-up."""
    if last_end_lamp is None:
        time.sleep(3); return
    d = (last_end_lamp - offset + gap) - now()
    if d > 0:
        time.sleep(d)


def timer_transport(command, timeout):
    try:
        result = subprocess.run(SSH + [command], stdin=subprocess.DEVNULL,
                                capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        raise TimeoutError() from None
    return result.returncode, result.stdout, result.stderr


def actions(name, args):
    if name == "set_timer" and "EVAL_TIMER_GENERATION" in os.environ:
        if args != {"text": scenes.REMINDER_TEXT, "seconds": 450} or scenes.REMINDER_AT_SECONDS != 450:
            raise RuntimeError("timer fixture arguments incomplete")
        out = timer_client.dispatch(os.environ["EVAL_TIMER_GENERATION"], LOG, timer_transport)
        log("ACTIONS set_timer (direct Schedule fixture)")
        return out
    command = (f"receipt create {shlex.quote(json.dumps(args))}\n" if name == "set_timer" else
               f"call {name} {shlex.quote(json.dumps(args))} '{{\"everyone\":true}}'\n")
    timeout = 30
    if name == "set_timer" and os.environ.get("EVAL_RECEIPT_REQUIRED") == "1":
        generation = os.environ.get("EVAL_RECEIPT_GENERATION", "")
        if len(generation) != 32 or any(c not in "0123456789abcdef" for c in generation):
            raise RuntimeError("timer creation generation incomplete")
        command = f"receipt dispatch {generation} {shlex.quote(json.dumps(args))}\n"
        timeout = 75
    out = lamp("bash -s", stdin=lamp_source("call.sh") + command, timeout=timeout)
    log(f"ACTIONS {name}")
    if name == "set_timer":
        try:
            result = json.loads(out)["result"]
            if result.get("status") != "committed":
                raise ValueError()
        except (ValueError, KeyError, TypeError, AttributeError):
            raise RuntimeError("timer creation receipt incomplete") from None
    return out


def play(args, offset, plays):
    last_end = None
    voices = scenes.VOICES
    rnd = random.Random(1130)
    want = set(args.scenes.split(","))
    if "F" in want:
        log("SCENE F: 4 facts told (asked back at the block's end)")
        for i, text in enumerate(scenes.RECALL_TELLS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[(i + 7) % len(voices)]
            t0, t1 = say(text, v)
            record_play(plays, "F", i, text, t0, t1, role="tell", scored=False)
            ev = outcome_after(m)
            log(f"F tell {i}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')}")
            if ev and "played" in ev[2]:
                last_end = speech_end_after(m) or last_end
    if "A" in want:
        log("SCENE A: 20 calls")
        for i, text in enumerate(scenes.CALLS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[i % len(voices)]
            t0, t1 = say(text, v)
            record_play(plays, "A", i, text, t0, t1)
            ev = outcome_after(m)
            log(f"A{i}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')}")
            if ev and "played" in ev[2]:
                last_end = speech_end_after(m) or last_end
    if "B" in want:
        log("SCENE B: 10 call, pause, question")
        for i, (call, q) in enumerate(scenes.PAUSE_CALLS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[(i + 3) % len(voices)]
            call_start, call_end = say(call, v)
            record_play(plays, "B", i, call, call_start, call_end, role="call", scored=False)
            pause = b_pause(args, i)
            time.sleep(pause)
            t0, t1 = say(q, v)
            question = record_play(plays, "B", i, q, t0, t1, role="question")
            question.update(call_start=call_start, call_end=call_end, question_start=t0, pause_s=pause)
            save_play_checkpoint(plays)
            ev = outcome_after(m)
            log(f"B{i}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')}")
            if ev and "played" in ev[2]:
                last_end = speech_end_after(m) or last_end
    if "C" in want:
        log("SCENE C: 2 chains of 5 follow-ups")
        for ci, (call, follows) in enumerate(scenes.FOLLOW_CHAINS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[(ci + 5) % len(voices)]
            t0, t1 = say(call, v)
            # Core Loop, 11 Dec (#10173): the seed is scored, and every follow-up is played, so C's opportunities are
            # 12 a block in both arms by design. Before, a seed not answered skipped its chain and a miss ended it, so
            # an arm's own misses set C's count and the compare refused the pair (coreb: C 4 against 0, c7621472803).
            record_play(plays, "C", ci, call, t0, t1, role="seed")
            said_end = now()
            ev = outcome_after(m)
            log(f"C{ci} seed: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')}")
            last_end = speech_end_after(m) if ev and "played" in ev[2] else None
            for fi, f in enumerate(follows):
                if last_end is not None:
                    # Answered: 6 s after the lamp's answer ends, inside the 20 s window, as before.
                    d = (last_end - offset + 6.0) - now()
                else:
                    # After a miss there is no answer to follow on, so the follow-up is a fresh call, a whole question
                    # with the name (FOLLOW_NAMED: "Hey Lamp, what is the capital of Portugal?"), at least 9 s after the
                    # last line ended (later when the outcome wait ran its 14 s). Same truth (ANSWER_TRUTHS by index),
                    # so the miss is counted once, where it happened.
                    f = scenes.FOLLOW_NAMED[ci][fi]
                    d = (said_end + 9.0) - now()
                if d > 0:
                    time.sleep(d)
                m = mark()
                t0, t1 = say(f, v)
                record_play(plays, "C", ci * 5 + fi, f, t0, t1, named=last_end is None)
                said_end = now()
                ev = outcome_after(m)
                log(f"C{ci}.{fi}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')}"
                    f"{' (named: the line before was not answered)' if last_end is None else ''}")
                last_end = speech_end_after(m) if ev and "played" in ev[2] else None
    reminder = {}
    if "D" in want:
        log("SCENE D: 15 min of room talk, a water timer due in the middle")
        quiet_gap(last_end, offset)
        start = now()
        response = actions("set_timer", {"text": scenes.REMINDER_TEXT, "seconds": scenes.REMINDER_AT_SECONDS})
        try:
            item = json.loads(response).get("result", {})
            fields = {key: item.get(key) for key in ("id", "delivery", "due_unix_ms")}
            if item.get("status") == "committed" and all(type(n) is int and n > 0 for n in fields.values()):
                reminder["identity"] = fields
        except (ValueError, TypeError, AttributeError):
            pass
        reminder["due_mac"] = start + scenes.REMINDER_AT_SECONDS
        m_room = mark()
        di = mi = 0
        answered_times = []
        while now() - start < scenes.ROOM_TALK_SECONDS:
            elapsed = now() - start
            if elapsed < 8 * 60 or elapsed > 12 * 60:
                v, text = scenes.DIALOGUE[di % len(scenes.DIALOGUE)]; di += 1
            else:
                v, text = "Ralph", scenes.MONOLOGUE[mi % len(scenes.MONOLOGUE)]; mi += 1
            m = mark()
            t0, t1 = say(text, v)
            record_play(plays, "D", di + mi, text, t0, t1)
            ev = outcome_after(m, timeout=2.5)
            if ev and "played" in ev[2]:
                answered_times.append(now())
                log("D answered a room line")
            recent = [t for t in answered_times if now() - t <= 60]
            if len(recent) >= 3:
                log("WATCHDOG: 3 room lines answered within 60 s; playback paused 40 s")
                time.sleep(40); answered_times.clear()
            time.sleep(rnd.uniform(0.8, 2.2))
        i, offered = wait_for(lambda e: "offered to the voice" in e[2], m_room, 0)
        reminder["pause_mac"] = max((p["t1"] for p in plays if p["scene"] == "D"), default=now())
        if offered:
            reminder["offered_lamp"] = offered[0]
            j, sp = wait_for(lambda e: "handed to the speaker" in e[2], i, 0)
            if sp:
                reminder["spoken_lamp"] = sp[0]
        last_end = None
        time.sleep(3)
    if "E" in want:
        log("SCENE E: 6 room questions")
        time.sleep(22)
        for i, (q, _) in enumerate(scenes.ROOM_QUESTIONS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[(i + 1) % len(voices)]
            t0, t1 = say(q, v)
            record_play(plays, "E", i, q, t0, t1)
            ev = outcome_after(m)
            log(f"E{i}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')} "
                f"(right or wrong needs a human check)")
            if ev and "played" in ev[2]:
                last_end = speech_end_after(m) or last_end
    if "F" in want:
        log("SCENE F: 4 recall questions")
        for i, q in enumerate(scenes.RECALL_ASKS):
            quiet_gap(last_end, offset)
            m = mark(); v = voices[(i + 7) % len(voices)]
            t0, t1 = say(q, v)
            record_play(plays, "F", i, q, t0, t1)
            ev = outcome_after(m)
            log(f"F{i}: {('ANSWERED' if ev and 'played' in ev[2] else 'HELD' if ev else 'NOT HEARD')} "
                f"(right or wrong needs a human check)")
            if ev and "played" in ev[2]:
                last_end = speech_end_after(m) or last_end
    if "G" in want:
        log("SCENE G: 6 calls, each followed by another voice's room line")
        for i, (call, line) in enumerate(scenes.CALL_THEN_ROOM):
            quiet_gap(last_end, offset)
            m = mark(); v, w = voices[(i + 2) % len(voices)], voices[(i + 6) % len(voices)]
            call_start, call_end = say(call, v)
            record_play(plays, "G", i, call, call_start, call_end, role="call", scored=False)
            time.sleep(2.0 if args.pause is None else args.pause)
            t0, t1 = say(line, w)
            room = record_play(plays, "G", i, line, t0, t1, role="room_line")
            room.update(call_start=call_start, call_end=call_end, question_start=t0)
            save_play_checkpoint(plays)
            ev = outcome_after(m)
            log(f"G{i}: the lamp {'spoke' if ev and 'played' in ev[2] else 'held' if ev else 'heard nothing'} "
                f"(the call's own reply or the room line's: scored from the journal)")
            last_end = speech_end_after(m) or last_end
    return reminder


def run_main():
    global ACOUSTIC_ENABLED
    global LOG, PLAYS_PATH, PLAY_CLOCK_OFFSET, PLAY_CLOCK_UNCERTAINTY, RECORDER, DECODER, FOLLOW_THREAD
    ap = argparse.ArgumentParser()
    ap.add_argument("--label", default="baseline")
    ap.add_argument("--switches", default="as installed")
    ap.add_argument("--scenes", default="A,B,C,D,E")
    ap.add_argument("--pause", type=float, default=None, help="scenes B and G: seconds between the call and its line. Unset: B cycles 1.5, 2.5, 3.5, 4.5 s by index (#10173), G 2.0 s (as on 30 Nov)")
    ap.add_argument("--no-day-zone", action="store_true", help="don't bind a daytime zone over lamp-voice at night")
    ap.add_argument("--real-use", type=float, default=0.0, help="score the last N hours of real use; play nothing")
    ap.add_argument("--span", default="", help="with --real-use: 'YYYY-MM-DD HH:MM,YYYY-MM-DD HH:MM' local, instead of the last N hours")
    ap.add_argument("--judge-answers", action="store_true", help="empty-room night only: local microphone and offline answer judge")
    ap.add_argument("--acoustic-python", help="opt-in isolated detector Python; requires --judge-answers")
    ap.add_argument("--measure-cpu", action="store_true", help="read whole-lamp CPU counters around the scene phase")
    ap.add_argument("--expected-loop", choices=("off","on"), help="expected verified arm for monotonic timing checks")
    ap.add_argument("--empty-room", action="store_true", help="operator confirms nobody is in the room for this run")
    ap.add_argument("--mic-device", type=int, help="explicit PortAudio input device index")
    ap.add_argument("--answer-model", default=os.path.join(HERE, "models/faster-whisper-base.en"))
    args = ap.parse_args()
    ACOUSTIC_ENABLED = bool(args.acoustic_python)
    acoustic_dependencies = None
    if args.acoustic_python:
        if not args.judge_answers:
            ap.error('--acoustic-python requires --judge-answers')
        import acoustic_host
        try:
            acoustic_dependencies = acoustic_host.preflight(args.acoustic_python)
        except Exception:
            ap.error('acoustic dependencies unavailable; no lamp contacted')
    if args.judge_answers:
        night = datetime.datetime.now().hour >= 22 or datetime.datetime.now().hour < 7
        if not (night and args.empty_room and args.mic_device is not None and args.mic_device >= 0 and not args.real_use):
            ap.error("answer capture requires night, --empty-room, --mic-device and a played run")
        if not os.path.isfile(os.path.join(args.answer_model, "model.bin")):
            ap.error("local answer model is missing; prepare it before the run")
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M")
    results = os.environ.get("EVAL_RESULTS") or os.path.join(HERE, "results")  # a frozen kit is read-only
    os.makedirs(results, exist_ok=True)
    build = lamp("sudo -n grep -o -E '\"sequence\": *[0-9]+' /var/lib/lampos-update/state.json | head -n 1 "
                 "| grep -o -E '[0-9]+$'") or "unknown"
    base = os.path.join(results, f"{build}-{args.label}-{stamp}")
    LOG = base + ".log"
    PLAYS_PATH = base + ".plays.json"
    if args.real_use:
        if args.span:
            a, b = [x.strip() for x in args.span.split(",")]
            cmd = (f"sudo -n journalctl --since '{a}' --until '{b}' --no-pager -o short-unix "
                   + " ".join(f"-u {u}" for u in UNITS))
            t0 = datetime.datetime.strptime(a, "%Y-%m-%d %H:%M").timestamp()
            t1 = datetime.datetime.strptime(b, "%Y-%m-%d %H:%M").timestamp()
        else:
            cmd = (f"sudo -n journalctl --since '-{int(args.real_use * 60)}min' --no-pager -o short-unix "
                   + " ".join(f"-u {u}" for u in UNITS))
            t1 = now() + clock_offset(); t0 = t1 - args.real_use * 3600
        import glob
        local = []
        for f in sorted(glob.glob(os.path.join(HERE, "realuse", "journal-*.log"))):
            with open(f) as fh:
                local.extend(e for e in score.parse(fh) if t0 <= e[0] <= t1)
        if local and min(e[0] for e in local) <= t0 + 300:
            events, source = sorted(local), "this Mac's collector (complete)"
        else:
            events = score.parse(lamp(cmd, timeout=300).splitlines())
            seen = {(e[0], e[2]) for e in events}
            events = sorted(events + [e for e in local if (e[0], e[2]) not in seen])
            source = ("the lamp's journal, which can drop hours (lamp-dbda: no lines 17:45-18:00 on 30 Nov), plus "
                      "this Mac's collector from " + (datetime.datetime.fromtimestamp(min(e[0] for e in local))
                                                      .strftime("%H:%M") if local else "never"))
        reqs = score.requests(events)
        result = {"mode": "real-use", "build": build, "label": args.label, "switches": args.switches,
                  "hours": round((t1 - t0) / 3600, 2), "span": args.span or None, "source": source, "implicit": score.implicit(events, reqs, t0, t1),
                  "answered_by": {k: sum(1 for q in reqs.values() if q["answered"] and t0 <= q["answered"][0] <= t1
                                         and score.kind_of(q["answered"][1]) == k) for k in ("call", "window", "other")},
                  "held": sum(1 for q in reqs.values() if q["held"] and t0 <= q["held"][0] <= t1)}
        write_json(base + ".json", result)
        print(score.table(result)); print(f"answered by: {result['answered_by']}, held: {result['held']}"); print(f"source: {source}")
        print(f"written {base}.json")
        return 0
    pauses = args.pause if args.pause is not None else "B " + ",".join(map(str, B_PAUSES)) + ", G 2.0"
    log(f"START label={args.label} switches={args.switches!r} build={build} scenes={args.scenes} pause={pauses}")
    # Room talk pauses the block, not the run (the Lead 8 Dec 20:10): it starts after 60 s with no heard line, checked
    # each minute for up to QUIET_WAIT_MIN. The wait is before `started`, so it is outside measurement.duration_s.
    for waited in range(QUIET_WAIT_MIN + 1):
        spoken = lamp("sudo -n journalctl -u lamp-voice --since '-60s' --no-pager -o cat | grep -c -E 'heard [1-9][0-9]* words'")
        if spoken.strip() in ("0", ""):
            break
        if waited == QUIET_WAIT_MIN:
            log(f"NOT QUIET for {QUIET_WAIT_MIN} min: not playing at a desk in use"); return 4
        log(f"SOMEONE SPOKE in the last 60 s ({spoken.strip()} lines): paused, checking again in 60 s")
        time.sleep(60)
    log("PRECHECK\n" + lamp_script("precheck.sh", "mark"))
    with open(LOG) as stream:
        precheck_log = stream.read().split("PRECHECK")[-1]
    if "REFUSE" in precheck_log:
        log("REFUSED: a reminder or timer is due during the run"); return 3
    night = datetime.datetime.now().hour >= 22 or datetime.datetime.now().hour < 7
    prep = ["day-zone"] if night and not args.no_day_zone else []
    plays, reminder, rc, offset = [], {}, 0, 0.0
    duration = 0.0
    phase_start = phase_end = None
    cpu_before = cpu_after = None
    journal_capture_complete = False
    continuity_before = continuity_after = None
    timing_stable = False
    timing_uncertainty = .001
    journal_path = base + ".journal"
    try:
        if args.judge_answers:
            import answer_capture
            DECODER = answer_capture.Decoder(args.answer_model)
        if prep:
            log("PREPARE " + " ".join(prep) + "\n" + lamp_script("prepare.sh", *prep))
        offset = clock_offset()
        timing_uncertainty = .001 + (CLOCK_ERROR_S or 0) + PLAY_AT_RTT_S  # 0 when this Mac plays
        timing_stable = CLOCK_ERROR_S is not None and CLOCK_ERROR_S <= .1
        if args.judge_answers and (CLOCK_ERROR_S is None or CLOCK_ERROR_S > .1):
            raise answer_capture.CaptureError("clock_sync_unverified")
        PLAY_CLOCK_OFFSET = offset
        PLAY_CLOCK_UNCERTAINTY = timing_uncertainty
        save_play_checkpoint(plays)
        log(f"CLOCK lamp − mac = {offset:.3f} s")
        FOLLOW_THREAD = threading.Thread(target=follow, args=(journal_path,), daemon=True)
        FOLLOW_THREAD.start()
        time.sleep(5)
        if args.judge_answers:
            RECORDER = answer_capture.Recorder(args.mic_device)
            RECORDER.start()
        m = mark()
        warmup = "The lamp test starts now."
        t0, t1 = say(warmup)
        record_play(plays, "warmup", 0, warmup, t0, t1, role="warmup", scored=False)
        i, ev = wait_for(lambda e: "heard" in e[2] and "words" in e[2] and "request" in e[2], m, 12)
        if ev is None:
            log("EARSHOT-FAIL: no heard line within 12 s; the lamp can't hear this Mac"); rc = 2
        else:
            log("EARSHOT-OK")
            time.sleep(22)
            import voice_continuity
            continuity_before = voice_continuity.capture() if "D" in args.scenes.split(",") else None
            if args.measure_cpu:
                import cpu_metrics
                cpu_before = cpu_metrics.capture(SSH)
            started = time.monotonic()
            phase_start = now() + offset
            try:
                reminder = play(args, offset, plays)
            finally:
                duration = time.monotonic() - started
                phase_end = now() + offset
                if args.measure_cpu:
                    cpu_after = cpu_metrics.capture(SSH)
            if args.judge_answers or "D" in args.scenes.split(","):
                final_offset = clock_offset()
                timing_uncertainty += abs(final_offset - offset) + (CLOCK_ERROR_S or 0)
                PLAY_CLOCK_UNCERTAINTY = timing_uncertainty
                save_play_checkpoint(plays)
                if CLOCK_ERROR_S is None or CLOCK_ERROR_S > .1 or abs(final_offset - offset) > .1:
                    timing_stable = False
                    if RECORDER is not None:
                        RECORDER.buffer.error = "capture_clock_changed"
            time.sleep(20)
            journal_capture_complete = (FOLLOW_PROCESS is not None and FOLLOW_PROCESS.poll() is None
                and FOLLOW_THREAD is not None and FOLLOW_THREAD.is_alive() and not FOLLOW_METADATA_INVALID)
            if "D" in args.scenes.split(","):
                continuity_after = voice_continuity.capture()
                timing_stable = (timing_stable and FOLLOW_PROCESS is not None and FOLLOW_PROCESS.poll() is None
                                 and FOLLOW_THREAD is not None and FOLLOW_THREAD.is_alive())
    finally:
        try:
            if RECORDER is not None:
                RECORDER.stop()
        finally:
            try:
                stop_follow()
            finally:
                log("RESTORE\n" + lamp_script("restore.sh"))
                log("POSTCHECK\n" + lamp_script("precheck.sh"))
    with lock:
        events = list(lines)
    result = {"mode": "played", "build": build, "label": args.label, "switches": args.switches,
              "prepared": prep, "clock_offset_s": round(offset, 3),
              "play_schema": "experience-plays/2", "plays": plays,
              "clock_uncertainty_s": timing_uncertainty, "journal_unmatched_lines": FOLLOW_DROPPED,
              "journal_capture_complete": journal_capture_complete,
              "measurement": {"duration_s": round(duration, 3), "complete": rc == 0 and duration > 0}}
    if "EVAL_TIMER_GENERATION" in os.environ:
        result["timer_fixture"] = timer_client.metadata()
    if args.measure_cpu:
        import cpu_metrics
        result["lamp_cpu"] = cpu_metrics.interval(cpu_before, cpu_after, duration)
    if reminder:
        result["reminder"] = reminder_evidence(reminder, offset)
        import voice_continuity
        result["reminder_context"] = {"start": phase_start, "end": phase_end,
            "pause_start": reminder.get("pause_mac", 0) + offset,
            "expected": reminder.get("identity"),
            "complete": rc == 0 and timing_stable and not FOLLOW_METADATA_INVALID and phase_start is not None and phase_end is not None,
            "continuity": voice_continuity.span(continuity_before, continuity_after, complete=rc == 0 and timing_stable)}
    # Persist evidence before calling the scorer: a score failure must not lose it.
    write_json(base + ".json", result)
    result.update(score.score_played(events, plays, offset, uncertainty=timing_uncertainty,
                                    reminder_context=result.get("reminder_context")))
    import turn_clock
    result["architecture_timing"] = turn_clock.score(events, result, args.expected_loop, plays)
    if RECORDER is not None:
        result["answer_correctness"] = answer_capture.score_answers(events, plays, offset, result,
                                                                   RECORDER.buffer, DECODER)
    if args.acoustic_python and RECORDER is not None:
        # Post-capture only: never render or analyze while playing the scenes.
        acoustic_host.annotate_stopped(RECORDER.buffer, plays, result, events,
                                      ACOUSTIC_SOURCES, args.acoustic_python)
        result['acoustic_diagnostic']['dependencies'] = acoustic_dependencies
    import bad_moments
    result["bad_moments"] = bad_moments.score(result)
    write_json(base + ".json", result)
    t = score.table(result)
    with open(base + ".txt", "w") as stream:
        stream.write(t + "\n")
    print(t); print(f"written {base}.json")
    return rc


def main():
    global RECORDER, DECODER, ACOUSTIC_ENABLED, LAST_SYNTHETIC_PLAY
    try:
        return run_main()
    finally:
        try:
            if RECORDER is not None:
                try:
                    RECORDER.stop()
                finally:
                    RECORDER.buffer.clear()
        finally:
            if DECODER is not None:
                DECODER.close()
            RECORDER = DECODER = None
            ACOUSTIC_SOURCES.clear()
            LAST_SYNTHETIC_PLAY = None
            ACOUSTIC_ENABLED = False


if __name__ == "__main__":
    sys.exit(main())
