# Prepared chat desk ROW, 9 December

The dbda holder runs this kit from the adjacent Mac during the 14:00–15:30 GMT+7 booking, with the room empty and office quiet. Use the KIT READ on this exact kit and the holder's go at the slot. Stop the host controller if anyone enters, other speech is heard or a control changes. Announce PLAYING on #8309 before the first play and QUIET after put-back.

Both arms run PR #9216 at f816173fd18810f1ce928911300437fdfa02cd1e. The runtime drop-in binds only lamp-voice and sets LAMP_ENDPOINT_CALLED_QUESTION to off or on. The install accepts promoted voice 18572, checks its on-disk and running digests and keeps its original unit and executable in place. The on-lamp timer starts put-back at 15:22 GMT+7 even on loss of SSH. The units and runtime drop-in do not survive reboot. The stage under /var/lib is inert after restore.

## Before the slot, on the Mac

Use an authenticated lampOS checkout containing the kit commit and scorer 5657c4f81, GitHub CLI access to CI artifacts, Python 3.12 with NumPy/SciPy, macOS afplay and the existing local word decoder. Set ROW_LEVEL to the calibrated output gain (0–1). Keep output device, system volume, geometry, distance, level and software fixed for all four blocks. Record these values in the operator receipt. Mac SSH alias lamp-dbda must reach the booked lamp with noninteractive sudo. Raw captures belong only on the adjacent Mac in a private output folder.

From the directory of bootstrap.sh, supply the checkout and a new private destination:

```sh
bash bootstrap.sh "$(git rev-parse --show-toplevel)" "$HOME/row-9216-wed"
cd "$HOME/row-9216-wed"
python3.12 -m unittest -q test_kit
python3.12 row.py --plan
export ANSWER_VENV="$HOME/lamp-tools/experience-eval/.venv-answer"
export ANSWER_MODEL="$HOME/lamp-tools/experience-eval/models/faster-whisper-base.en"
test -x "$ANSWER_VENV/bin/python" && test -d "$ANSWER_MODEL"
```

## At the slot

Verify SHA256SUMS on the Mac. Create a new root-owned stage at the fixed path. Run these commands once. A pre-existing stage is a reason to inspect its ownership and contents. Each file travels on SSH stdin directly into the new stage. Confirm both Python hashes on the lamp against SHA256SUMS before running either.

```sh
bash stage.sh
```

Before starting, inspect the active unit drop-ins (below). Any path under /run causes admission to refuse, including a pre-existing runtime shadow. If one exists, leave it in place, report the conflict to the holder and skip the run until the promoted configuration is restored.

```sh
ssh lamp-dbda 'systemctl show lamp-voice.service -p DropInPaths --value'
```

After these checks pass and the operator confirms an empty, quiet room:

```sh
python3.12 row.py --out "$HOME/row-9216-dec9-data" --level "$ROW_LEVEL" --holder-confirmed-empty-and-quiet
```

The controller restarts the same candidate for OFF/ON/ON/OFF. Each half has 25 questions and identical clip order in its opposite arm: 50 paired opportunities, 15 distinct synthetic clips including delayed qualifiers. The 22 s continuously resting guard clears the ordinary follow-up window. Each shot starts a new bounded lamp-bus record, verifies fresh empty face and mute state, confirms raw room mic1 before READY and captures the played question, answer and attribution topics for up to 20 s. The controller accounts for unplayed and partial blocks if time runs out. A recording, routing or guard failure stops the run. If quiet or other gates fail partway, restore and report the available denominator. Do not replace excluded plays after seeing their results.

The controller restores in finally. The holder may restore immediately or retry after a broken SSH connection:

```sh
ssh lamp-dbda 'sudo -n /usr/bin/python3 -Es /var/lib/lamp-row-9216/board.py restore'
```

The restore receipt checks running SHA, switch and remaining LAMP environment/cmdline against the original, and the installed sequence/digest and timer. Check the lamp is healthy and unmuted, and post the restored sequence and SHA on #8309. The hard end is 15:30 GMT+7.

## Local report after restore

```sh
python3.12 report.py "$HOME/row-9216-dec9-data"
```

The scorer requires a complete attributed question, one answered turn, corroborated playout, raw mic1 and two offline word decodes. Qualified p50/p90s use the same pair IDs in both arms and a complete answer matching one predeclared short form (including its optional units). Latency runs from the acoustic end of the last question word to the acoustic onset of the first answer-bearing word. The completed emitted reply must contain only words or digits separated by whitespace, with an optional final period or exclamation mark. Signs, symbols and operators make it ineligible before number normalization. Both room decodes retain signs and symbols until the form check. The long decode must match the same entire short form. The independent short decode must confirm its first word. Generic introductions, corrections, and longer explanations are excluded. Full audible completion is a separate, unaudited outcome and stays unknown. Positive delta means faster with preparation. Unknowns, suspected input cutoffs, multiple verdicts, kept/fallback evidence and observed attempt origins stay visible. Missing accounting receipts cannot establish zero calls. Each capture carries its arm, service invocation, play number, case and voice digest. The report validates the play order, common configuration, distinct service invocations and the verified 18572 restore. The qualifier table gives its classifiable and unknown denominators. Results are scoped to this synthetic desk set. A correctness judgment on excluded or ambiguous answers and approval to switch on require separate evidence. Report counts and timings only. Keep recordings local, remove the private trial data through the holder's usual retention procedure.
