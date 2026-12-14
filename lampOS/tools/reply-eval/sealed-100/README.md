# Saturday’s sealed 100 · transfer for #10528

This is an offline reproduction of the 12 December 2026 input set. It contains no run authorization. The test holder controls the lamp. Keep 12:30–13:30 GMT+7 free every day. Allow time for cleanup and handback.

## Reconstruct or verify

Use Node 22 or later from this directory. On macOS with the original two system voices installed, choose a new private output directory outside the checkout. The render command writes speech to files only. The verify command also works on another host with the transferred subset.

```sh
umask 077
shasum -a 256 -c SHA256SUMS
node kit.mjs render "$NEW_KIT"
node kit.mjs verify "$NEW_KIT"
```

All 244 files must match byte for byte. A voice, OS or encoding change can break a hash. Stop on any mismatch and use a verified copy. Never update the hashes to accept a different render.

The 100 requests include 20 each of facts, context, uncertainty, tools and social. SET-2B selected 88 from slot 2 and 12 from slot 1. The inventory follows Saturday's observed start and end order. Each request has a wake and target, with 44 intervening context clips overall. Voice index 0 or 1 follows the original slot position at 170 words per minute. The renderer selects only the spoken fields from the repository's frozen corpus. The two playlists retain their original hashes. Selection and seal are new, limited to this replay subset. Original identifiers are in source-hashes.json.

## Holder card

Use the Saturday driver with the reconstructed selection for rehearsal. Obtain the source supplement through the team. Use a fresh output directory. The rehearsal uses simulated answers and never needs a device.

```sh
python3.12 -B "$SUPPLEMENT/third-full100-drive.py" --rehearse \
  --kit "$NEW_KIT" --slot 2 --set "$NEW_KIT/selection.json" \
  --order round-robin --out "$NEW_OUTPUT" --end-by none
```

The physical protocol has one first attempt per request. The holder checks the booking, lock, released build, invocation, privacy, mute, fresh room readings, movement clearance and original light and audio state before any playback. Start after 45 seconds at rest. Wait up to 15 seconds for the wake response and 60 seconds for each subsequent response. Allow 1.5 seconds at rest after speech and at least 22 seconds between cases. Stop on a failed guard or changed identity. Verify restoration and release separately. The archived driver predates timeout recovery. Never use an unlimited rehearsal clock for a live booking.

For a new matched comparison, use the same inputs and order in each arm. Record fallback attribution separately. Confirm the target request and any follow-on action. A cue or a chat event cannot establish answer playback. Retain failed and interrupted cases in the denominator. Collect no bystander speech. Do not substitute the independent wake experiment for this sequence.

## Judges and calibration

Saturday used Reviewer 1 and Reviewer 3 independently with the same [instructions](judge-instructions.md). No exact Saturday model version is established here. The later paired evaluation uses two independent ephemeral Codex runs with the CLI default model, medium reasoning, user configuration ignored and tools disabled. Record the resolved model and CLI version for any new run. Use fresh private vote caches. Supply only masked, randomized replies and the authorized case materials to each judge. Keep mappings and votes separate. Require both judges to pass correctness, brevity and character. Preserve the original instructions as historical evidence, including their two-lamp target. This Saturday baseline covers one lamp.

| Saturday classification | Later pass | Later fail |
|---|---:|---:|
| Pass | 28 | 14 |
| Fail | 0 | 58 |

Agreement was 86/100 overall and 52/66 on completed replies. Both protocols failed the same 34 missing replies automatically. Apply one protocol to both comparison arms. Comparing Saturday's 42 directly to a later model's score would mix judge effects with model effects.

The private scoring supplement expects authorized case materials in items.json, plus a first-attempt record for every case and arm. Represent an incomplete reply as null. Reject duplicate attempts before import. Run the independent aggregate check on its results with `node paired.mjs "$RESULTS"`. It requires both arms for the full inventory and reports discordant counts and exact two-sided McNemar probabilities. Decide the minimum effect and decision rule before collecting results.

## Transfer boundaries

- The Saturday driver starts with hash `fb59dbe7`. The requested `b856b6c1` player and `a2c0e4de` follower are from a separate wake bank. That player handles individual WAV clips with different retry rules. Its original includes private meeting paths. The supplemental copy strips those inputs and allows only clip and check modes.
- The source hashes refer to historical originals. The separate transfer includes the synthetic AIFF subset, original Saturday driver, wake reference and a portable judge script with private calibration inputs removed. Verify the transfer against its own checksums.
- Excluded from Git are binary audio, Python sources, machine-specific scripts and settings, recordings of people, credentials, private addresses, blind keys, corrected answer materials, votes, raw replies, device logs and per-case calibration outcomes. The calibration table is aggregate. The branch contains no listener or meeting recordings.
