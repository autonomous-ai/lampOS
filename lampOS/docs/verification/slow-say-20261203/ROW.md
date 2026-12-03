# #9461 bridge probes for Fifth's night gate

Use the second night train's **actual SEQ** containing #9461 (`63af498cbd`) and #9564 on **Kai after 23:00**, as assigned by First. Record Kai's actual `lamp-xxxx` hostname, installed SEQ/commit, and running Bridge, Tasks and Voice identities in the gate receipt. All three must contain #9461; an updated Tasks with old Voice does not prove silence. This script installs nothing, uses no SSH, changes no settings and never calls `voice/say`.

Use `lm`/`lamp` **0.1.48+** in the same active venv. Set `LAMP` to Fifth's approved bridge endpoint. Read `row_probe.py` before running it; it submits one real agent job per invocation. Reserve the lamp under the existing gate/lock procedure, with no competing jobs or speakers. A timeout or disconnect can leave the job running: inspect it, do not automatically resubmit.

```sh
set -o pipefail
lm --version
python row_probe.py silent | tee silent.jsonl
python row_probe.py say | tee say.jsonl
```

The API calls are exactly `think_slow(task)` and `think_slow(task, say=True)`, the same request forms as `lm slow TASK` and `lm slow TASK --say`. The script also sends an empty task with `say:false` as a non-admitting schema/subscription barrier. An old bridge or any unexpected response stops before the real task. Keep the JSONL files local with the gate evidence; they contain UTC windows, task/store IDs, test answer, state timing and speech metadata, but no microphone/camera input or unrelated spoken words.

## 1. Silent default

Keep someone in view and the room quiet, so absence is not merely a closed news gate. The printed answer must contain **amber lantern**. From submission through **35 seconds after the answer**, the summary must show `voice_lines:0`, zero dropped messages and an open connection; the person must hear no task speech. In the matching journal window, find the Tasks completion/read for that exact task and **no** offered/told/played news for it. Other speech contaminates this scene; do not count that as a clean row.

The reviewers also require a long silent job through a periodic working beat. Use this **instead of** the short silent invocation when the installed agent supports waiting:

```sh
python row_probe.py silent --task 'Use a wait or sleep tool to wait 70 seconds without changing files or settings. Then reply exactly: The amber lantern is ready.' | tee silent-long.jsonl
```

Check actual `working_at_s`, answer time and journal: the agent must really work past the configured first beat (normally 60 s). If it finishes early, that portion is untested, not PASS. The script does not force a timer or synthesize a task state. Keep at least 35 s of silence after completion. Also retain the existing gate's immediate ordinary spoken follow-up / stored-answer check; do it as a separate scene so it cannot contaminate this silence window. The two basic probes alone do not certify pane release or every ordinary-task control.

## 2. Explicit speech, through news

To show the presence hold, begin out of view after at least 20 seconds with nobody speaking. Run the `say` probe. After its **teal lantern** answer is printed, look for `task news held: task ID, nobody_there` in the journal, then have the tester enter view quietly. If that hold never occurred, do not claim the absent-person control. The script observes for **90 seconds after the answer**. It must see a finished `voice/said` line matching the test phrase, and the person must hear the answer. Journal proof must tie that task to the normal news path; merely receiving text or `voice/said` is not a playback receipt.

If the news paraphrases away the canary, the script returns 2; inspect the exact task/news/request and heard answer rather than calling the numeric result a physical failure or pass. The same applies to a busy room, provider failure or a legitimate longer hold. Do not bypass the gates with `voice/say`, a fake presence event or a changed setting.

## Journal evidence and ROW

Fifth uses the gate's existing journal collector. On the lamp, the equivalent bounded read is:

```sh
journalctl --utc --since "$START_UTC" --until "$END_UTC" \
  -u lamp-tasks -u lamp-voice -u lamp-bridge -u lamp-play \
  --no-pager -o short-iso-precise > row-journal.txt
```

Set the UTC bounds from each JSONL `begin`/`summary`; retain the complete bounded journal locally and quote only relevant, non-private lines. These are **source patterns to find, not fabricated evidence**:

- `tasks: read of task ID found it ...` — associate the printed answer with the finished task.
- `lamp-voice: task news held: task ID, nobody_there, ...` (or the actual quiet/wording hold reason) — pending news; `think/slow`'s `queued` state alone is not queued speech.
- `lamp-voice: task news told: task ID, ... ms after it landed` and `lamp-voice: telling news from the work handed over (STORE:ID:...)` — ordinary news path. These are decisions, not proof of completed audio.
- The actual output/playback receipt for the same request and the tester's heard result. Also check for `task news still beat ...` for the silent long job.

Post the real result on #9461 and the gate issue, with this first-line shape filled from the **actual** lamp/build (no placeholder PASS): `ROW #9461 63af498cbd on lamp-xxxx build SEQ: PASS ...` or `FAIL/INCONCLUSIVE ...`. Include the IDs, UTC windows, quoted real journal lines, observed speech/silence, working pose/light observations, timings and any uncovered long-task/follow-up controls. Never copy the patterns above as if observed.

The recorder's exit 0 means only **bridge candidate**, not physical PASS. It always prints `physical_row: NOT ASSESSED`. Exit 2 means the expected bridge evidence was absent/contaminated; exceptions invalidate the run. Host checks on released 0.1.48 cover silent/say positives, unwanted/missing speech, old schema, missing topic and disconnect. They use local fake bridges with shortened windows and prove only the recorder; no lamp was used by Fourth.
