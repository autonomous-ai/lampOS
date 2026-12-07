# PM's one-clip preflight — pending exact-kit read

This command is for the separately authorized quiet slot on lamp-dbda. It records
private text and microphone PCM locally on the lamp and operator's Mac. Fourth
has not run it on a device. Do not use it before Tests clears the exact archive.
It does not run the 36-case A/B, change an instruction, restart Voice, or replace
the existing speaker route.

1. Extract the exact named replacement archive to a fresh private directory.
   Verify its archive SHA-256 and `SHA256SUMS.bus-preflight` before running any
   helper. It includes `release-tools/lamp-bus` from release 18263. Do not supply
   another bus binary, install it into the product, or reuse the old archive.
2. Set `PY` to the experience-eval Python 3.12 venv, `KIT` to that extraction,
   and `LAMP_SSH` to the approved key-only alias. Prepare a new `RIG` using the
   inherited agent rig template, with lamp-dbda's trusted machine digest,
   `recording_authorization_ref` equal to `SLOT_URL`, the PM's empty-room report,
   human measurements unmeasured and preflight fields still pending. No fake
   consent or pre-ticked microphone result. Keep all files private.
3. Supply `BUILD_BINDING`, frozen from the real found receipt by the existing
   offline `development_build.py` command. This preflight accepts only 18263 /
   e448501aa1 and the matching Voice/Name/bus bytes. If the found build differs,
   stop and request a new source read. Do not downgrade or repin a test fixture.
4. Use a fresh, nonexistent `OUT` under a private existing parent. Keep the Mac
   output level as found; the helper changes no level. Check the quiet slot and
   physical setup as PM's runbook requires.

Offline plan, no device or model call:

```sh
"$PY" -B "$KIT/bus_preflight.py" dry-run
```

One authorized played calibration, with the built-in owned supervisor:

```sh
nice -n 10 "$PY" -B "$KIT/bus_preflight.py" run --host "$LAMP_SSH" --build-binding "$BUILD_BINDING" --rig "$RIG" --out "$OUT" --approved-slot "$SLOT_URL"
```

Do not call `_worker` directly or wrap this command in another process group.
Only the public `run` entry adds its reviewed outer supervisor. It plays exactly
one unchanged `bus-control-0026/control.wav` (candidate 0026, 4.04025 s), after subscriber readiness and retained ambient input. It first
checks the local release bytes and stages the pinned binary in a fresh private
remote directory (20-second upload and receipt limits). No recorder or
clip starts until staging is verified. The readiness target is 10 seconds (checked after the predicate), with a separate
20-second host ready wait; the remote recorder requests 90 seconds. See README
for cooperative transfer and filesystem bounds.
The host supervisor is 180 seconds plus at most 16.2 seconds of owned cleanup.
Stop with the foreground supervisor's interrupt, never broad process matching.

Read `allocation.json`, `stage.json`, any `remote-error.json`,
`driver-receipt.json`, `remote-manifest.json`, `preflight-audit.json`, the
before/after receipts, `calibration.json` and checksums. An exit 0 means only this diagnostic's
executable source checks were observed. It does not clear private semantic review. Unknowns/errors and absent output files are not a
pass. The remote directory is named in early `allocation.json`, then `stage.json`,
`ready.json` and the manifest. Raw files and the staged binary remain there if
later transfer fails. A disconnect before allocation can still omit the remote
path; that is unresolved recovery, not success.
Do not delete them or retry the clip to hide a failure. If remote cleanup is
unverified, resolve that exact owned recorder before another run; its own duration cap is not evidence it stopped.

Send counts, missing fields, stage times and evidence paths to #9711. Do not post
transcripts, raw bus files, private rig details or audio. Request numbers and
publisher/session proof remain in private receipts. PM/Tests must inspect actual
publication, input matching, whole reply assembly and cleanup before the full
block profile is used. This preflight has no automatic device ROW, human
preference, staged score or goal qualification.

For this replacement, 0026 is the sole control. Candidate 0005 is superseded and
is not a fallback. Do not use the old kit to play the new file. The helper pins
the original whole WAV and manifest before SSH and again before playback; there
is no clip-selection option. It compares the whole input and a frozen set of
complete affirmative reply forms. A reply merely containing the expected word
cannot pass. Unlisted wording stays unknown. If this clip is held back, stop.

Inspect the full private `reply.txt` against the exact script in
`bus-control-0026/selection.json`. PM and Tests each record privately whether the
complete reply affirmatively answers that input, with no negation, unrelated
quotation or contradiction. Bind the finding to the reply/heard hashes, request
and calibration in `semantic-review-required.json`, and keep the raw words local.
The generated review request stays pending; it is not an operator approval form
that the helper fills. Report only the finding and evidence reference publicly.
`source_qualified` remains false in the automated report. A private semantic read
cannot override any failed executable gate. Both the exact-kit read before play
and this evidence read after play are needed before considering a full block.
