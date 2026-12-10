"""A fake lamp-dbda for dry runs of friday_run.py: `fake_lamp.py STATE COMMAND`.

It answers only the exact commands friday_run.py sends. The voice's environment
is a product base plus the drop-in's Environment lines; each restart gives a new
pid and invocation. `observe` runs the real arm_settings.snapshot over a fake
/proc. Restarts go only through the staged guard (`guard_fri.py arm-env` and
`back --until`), as on the lamp. Faults are set with FAKE_FAULT: dropin_present,
restart_fails, wrong_binary, ignores_dropin, restore_keeps_dropin, guard_hold,
dies_mid_block.
"""

import hashlib
import json
import os
import re
import sys
from pathlib import Path
from unittest.mock import patch

DROPIN = "/run/systemd/system/lamp-voice.service.d/zz-9658-friday.conf"
PRODUCT = b"LAMP_SIMPLE_CALL=on\0LAMP_SECOND_CHAT_WARM=on\0LAMP_TEST_SECRET=PRIVATE\0"


def main(state, command, stdin):
    state.mkdir(exist_ok=True)
    fault = os.environ.get("FAKE_FAULT", "")
    calls = state / "calls.log"
    with calls.open("a") as log:
        log.write(command.splitlines()[0] + "\n")
    dropin = state / "dropin.conf"
    status = state / "status.json"
    s = json.loads(status.read_text()) if status.exists() else {"restarts": 0, "active": True}
    if fault == "dropin_present" and not (state / "seeded").exists():
        dropin.write_text("[Service]\n")
        (state / "seeded").write_text("")
    if command == f"if test -e {DROPIN}; then echo present; else echo absent; fi":
        print("present" if dropin.exists() else "absent")
    elif m := re.fullmatch(r"umask 077; mktemp -d (/var/lib/9658-friday\.)XXXXXX", command):
        print(m.group(1) + "abc123")
    elif m := re.fullmatch(r"cd (\S+) && cat > (arm_settings|endpoint_tiers|case_stages|guard_fri)\.py && sha256sum \2\.py", command):
        (state / f"{m.group(2)}.py").write_bytes(stdin)
        print(hashlib.sha256(stdin).hexdigest(), f"{m.group(2)}.py")
    elif re.fullmatch(r"cd (\S+) && python3 -I case_stages.py [a-f0-9]{32} [0-9]+", command):
        print(json.dumps({"stages": [{"turn": 1, "decided_at_us": 4400000, "cue_ms": None, "first_answer_audio_ms": 1400}]}))
    elif re.fullmatch(r"cd (\S+) && python3 -I endpoint_tiers.py [a-f0-9]{32} [0-9]+", command):
        print(json.dumps({"quiet_ms": [] if fault == "no_endpoint_records" else [400]}))
    elif re.fullmatch(r"cd (\S+) && python3 -I guard_fri\.py arm-env \|\| true", command):
        if fault == "guard_hold" and s["restarts"] >= 2:
            print("GUARD HOLD: gate: no 60 s of nobody within 300 s")
        elif fault == "restart_fails" and s["restarts"] >= 3:
            dropin.write_bytes(stdin)
            s["restarts"] += 1
            s["active"] = False
            print("GUARD HOLD: lamp-voice not active again within 60 s")
        else:
            dropin.write_bytes(stdin)
            s["restarts"] += 1
            print("GUARD OK: running: " + "a" * 64)
    elif command == "systemctl show -p ActiveState -p NRestarts lamp-voice.service":
        s["shows"] = s.get("shows", 0) + 1
        dead = fault == "dies_mid_block" and s["shows"] > 4
        print(f"ActiveState={'failed' if dead else 'active'}\nNRestarts={3 if dead else 0}")
    elif command == "systemctl is-active lamp-voice.service || true":
        print("active" if s["active"] else "failed")
    elif m := re.fullmatch(r"cd (\S+) && python3 -I arm_settings.py observe", command):
        s["observes"] = s.get("observes", 0) + 1
        if fault == "second_observe_fails" and s["observes"] == 2:
            status.write_text(json.dumps(s))
            return 3
        print(json.dumps(observe(state, s, dropin, fault)))
    elif re.fullmatch(r"cd (\S+) && python3 -I guard_fri\.py back --until [0-9]+ \|\| true", command):
        if fault == "restore_keeps_dropin":
            print("GUARD HOLD: muted: no restart; the arm stays, muted, until unmuted")
        else:
            dropin.unlink(missing_ok=True)
            s["restarts"] += 1
            s["active"] = True
            print("GUARD OK: running: " + "r" * 64)
    elif command.startswith("journalctl -u lamp-voice.service --since @") and "piece 1:" in command:
        print("reused|690")
    elif command.startswith("journalctl -u lamp-voice.service --since @") and "chat request" in command:
        print("23040 4 17 812")
    elif command.startswith("journalctl -u lamp-voice.service --since @") and "chat answer" in command:
        print("900 2400 2176")
    elif command.startswith("journalctl -u lamp-voice.service --since @"):
        print("1 0 1 1 0 0 0")
    elif re.fullmatch(r"rm -rf /var/lib/9658-friday\.\w{6}", command):
        pass
    else:
        print(f"fake lamp: unknown command {command!r}", file=sys.stderr)
        return 2
    status.write_text(json.dumps(s))
    return 0


def observe(state, s, dropin, fault):
    sys.path.insert(0, str(state))
    import arm_settings

    pid = 1000 + s["restarts"]
    root = state / "proc"
    proc = root / str(pid)
    proc.mkdir(parents=True, exist_ok=True)
    env = PRODUCT
    if dropin.exists() and fault != "ignores_dropin":
        for line in dropin.read_text().splitlines():
            if line.startswith("Environment="):
                env += line.removeprefix("Environment=").encode() + b"\0"
    (proc / "environ").write_bytes(env)
    (proc / "cmdline").write_bytes(b"lamp-voice\0serve\0")
    exe = b"wrong" if fault == "wrong_binary" else b"reviewed lamp-voice"
    (proc / "exe").write_bytes(exe)
    boot = root / "sys/kernel/random/boot_id"
    boot.parent.mkdir(parents=True, exist_ok=True)
    boot.write_text("12345678-1234-1234-1234-123456789abc")
    ident = (pid, f"{s['restarts'] + 1:032x}")
    with (
        patch.object(arm_settings.socket, "gethostname", return_value="lamp-dbda"),
        patch.object(arm_settings, "service", return_value=ident),
    ):
        return arm_settings.snapshot(root)


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1]), sys.argv[2], sys.stdin.buffer.read()))
