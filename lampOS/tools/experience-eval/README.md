# Acoustic response time on the experience-eval host

The interval starts at the direct arrival of the last word of the scored synthetic ask and ends at the direct arrival of the first audible lamp answer. Both endpoints are samples on the same 16 kHz Mac microphone track. A negative interval records the lamp speaking over the end of the ask. The existing `latency_s` measures play-process end to speaker handoff.

## Use with the interleave runner

On the eval Mac, put this directory on the host runner's Python import path. The report uses only the standard library. Capture analysis requires Python 3.10+, NumPy and SciPy with the `cg(rtol=...)` interface. The fixture renderer also requires macOS `say` and its named voices.

1. In the play scheduler, retain the synthetic text and actual voice by utterance ID in RAM. Render one reference per distinct pair with `render_ask(text, voice)` and index it as `references[uid] = (pcm, 16000)`. Rendering can take place before capture or after recording stops. Use the live scheduler's default speech rate. If rendering fails, omit the reference. In scene B the scored question and the call have different IDs.
2. In the stopped-recorder scoring path, build `owned_windows` for scored, direct turns in the authorized empty room. Check each turn against the raw journal before passing its window to `annotate`:

   - Match the request epoch and ID to one start, one heard event and one streamed first-answer event. Duplicate start or heard events make the lifecycle ambiguous. Omit windows with preserved voice reminder offers, recovery speech, other plays, unrelated lamp lines, tones or media that could account for the audio. The scored ask itself may overlap its answer.
   - Anchor the window to the **journal timestamp** of the unique raw `first_audio` event whose complete message ends in `request N first answer audio M ms after the words were heard`. The streamed path writes it after the first successful answer Audio emit. The fixed-line variant appends `: its fixed line, …` and logs while constructing its packet, so a prefix match is insufficient. [Streamed first packet](../../crates/voice/src/second_provider.rs#L25542) · [Fixed-line variant](../../crates/voice/src/second_provider.rs#L4785)
   - Require evidence of answer piece **1** for that same lifecycle. The provider increments the piece counter and logs completion after the packet loop. This corroborates ownership. Using the earliest piece timestamp (`min(q.audio)`) can start the search after the answer is already audible. Omit the window if either the first-packet event or corroboration is missing. [Piece completion](../../crates/voice/src/second_provider.rs#L25572)
   - Subtract the run's `clock_offset_s` from the raw first-packet journal timestamp to obtain `handoff_mac_s`. Call `search_window(handoff_mac_s, uncertainty_s)`. It allows 200 ms before and 1.5 s after handoff plus mapping uncertainty. An uncertainty above 100 ms or missing input gives an unknown result.

3. After the scorer has created the raw lines, before the final JSON write and the recorder's RAM clear, attach the measurements. In `architecture_report.snapshot`, copy the raw line's acoustic record onto the normalized row **while constructing that same row**. This preserves the raw run's ID join even when two blocks reuse IDs.

```python
from acoustic_capture import annotate

annotate(RECORDER.buffer, plays, result["lines"], references, owned_windows)
# Inside snapshot's existing per-line construction:
normalized_row["acoustic"] = raw_line.get("acoustic")
```

From this directory, add the per-turn acoustic column to a view of a saved interleave report:

```sh
python3 acoustic_report.py interleave.json > interleave-acoustic.tsv
```

The first table keeps block, pair, arm, scene, index, role, outcome, proxy seconds, acoustic seconds and reason. The second gives descriptive p50/p90 seconds with linear interpolation, measured/unknown/excluded counts and the number of signed overlaps per arm. Arm names come from the input. Build and arm verification stay with the original report. An old snapshot gives an empty acoustic cell with `unavailable` on answered rows. No historical waveform survives to rescore.

## Measurement and retained fields

The detector correlates the independently rendered synthetic ask against the mic and rejects a weak or nonunique match. It fits the room impulse response from the part of the ask before the answer search, locates the direct ask end and subtracts the predicted ask and its reflections. A sustained residual above the local room floor and echo budget supplies the answer onset. Extra checks reject weak overlap evidence and delayed copies of earlier room speech. The broad handoff window bounds the search. Neither measured endpoint comes from the journal.

The scorer accepts continuous ADC-stamped chunks, checking lengths and accumulated offsets within half a 16 kHz sample. A capture error, gap, missing coverage, mismatched ask or uncertain answer produces an explicit reason. The processed turn window is at most 25 seconds. Raw audio, decoded words and synthetic references do not enter the report.

Measured rows have exactly `version="kr3-acoustic/1"`, `reason="measured"`, `origin_mac_s`, `rate=16000`, `ask_end` (exclusive) and `answer_start` (inclusive). Both indices are integers relative to the first selected mic sample. The signed seconds are `(answer_start - ask_end) / rate`. An unavailable row has only the version and a fixed reason. The report validates the schema and leaves corrupt measurements blank.

## Reproduce host checks

```sh
OPENBLAS_NUM_THREADS=1 python3 -B -m unittest discover -v
OPENBLAS_NUM_THREADS=1 python3 -B qualify_acoustic.py --split held-out \
  --seed 390181 --per-condition 64 --out /tmp/kr3-boundary-errors.json
```

The qualification uses independently rendered synthetic speech, random gains, noise and room responses. Known boundaries are set when the dry sources are mixed. The source definition trims the isolated word waveform at 1 ms resolution at 0.003 of peak amplitude. Last-word end excludes synthetic trailing silence and reverberation. The detector receives the full separately rendered ask, the mixed track and a broad simulated handoff window. It receives neither the answer waveform nor the boundary labels. Each condition reuses six utterance pairs across 64 room/noise draws. These counts describe fixtures. Real microphones, loudspeakers, other speech sources, clock drift and the product voice can change both error and coverage.

## Held-out qualification, December 1, 2026

The frozen detector ran on ARM64 macOS 26.6.2, Python 3.14.7, NumPy 2.4.6 and SciPy 1.18.0. Six fresh ask/answer pairs used Fred, Moira and Ralph. Each cell gives absolute error in milliseconds, p50 / p90, on accepted turns. Engineering targets selected before this run were 100 ms or less at p90 for each boundary, at least 80% coverage in each positive condition, and zero accepted echo-only controls.

| Fixture | Measured / total | Ask end | Answer onset | Signed interval error, absolute |
|---|---:|---:|---:|---:|
| Quiet speech in noise | 64 / 64 | 4.0 / 8.2 | 22.4 / 56.6 | 20.9 / 60.6 |
| Reverberant ask and answer | 64 / 64 | 4.0 / 8.1 | 5.2 / 13.2 | 8.6 / 16.5 |
| Answer begins 120–420 ms before ask ends | 56 / 64 | 4.0 / 8.2 | 12.2 / 39.4 | 14.7 / 39.7 |

Seven overlaps lacked enough independent answer energy and one started at the search edge. Four quiet fixtures had an interval error above 100 ms. The worst was 460 ms. Dropping unknowns can bias the latency distribution, especially on overlaps. Always report coverage beside quantiles.

| No new answer on the track | False answers / controls |
|---|---:|
| Ask and its room echo only, including windows during speech | 0 / 64 |
| Earlier lamp speech repeats at lower level through another room response | 0 / 64 |
| Lamp's own short reflection, 110–190 ms after the direct phrase | 0 / 64 |

An earlier challenge run produced four false answers on 128 echo-only clips. That run informed the overlap and repeat checks and is excluded from the figures above. The fresh held-out run met the host fixture targets. The sample clock and source attribution still need validation with the actual room, playback voice and host runner. The scorecard proxy is 2.96 s p50 / 3.59 s p90 on 32 turns until there are usable field measurements.

## Delayed-copy regression and requalification

On a separate x86_64 Mac, one fresh render at seed 390181 made the original detector report a 2161.75 ms answer for a delayed copy of prior lamp speech. Its five probes selected different pitch-cycle peaks. The revised detector also checks whether two disjoint 80 ms probes support the same earlier onset anywhere above the correlation threshold, including secondary peaks. The source-only regression recreates the original false sample indices (50452 and 85040 at 16 kHz) with a generated vowel and filtered echo. Removing the earlier vowel provides a positive control. The Reviewer's frozen input has SHA-256 `0d5fe010385e7b493c21f03771ae0590dbb984c22f8968924954b06c4b858984` and stays on the review host.

Fresh ARM64 qualification used six new prompt pairs, independent file-only TTS renders and seed 1559831. Errors below are absolute milliseconds on accepted measurements. The last column includes every attempted positive fixture in the denominator.

| Fixture | Measured | Ask end p50 / p90 | Answer onset p50 / p90 | Interval p50 / p90 | Measured within 100 ms interval error |
|---|---:|---:|---:|---:|---:|
| Quiet | 61/64 | 3.0 / 8.2 | 12.4 / 48.5 | 13.9 / 56.4 | 61/64 |
| Reverberant | 59/64 | 3.0 / 8.0 | 5.5 / 9.2 | 6.9 / 15.7 | 59/64 |
| Overlapping | 58/64 | 3.0 / 8.3 | 8.4 / 28.0 | 8.7 / 36.4 | 58/64 |

Each of the three echo-only conditions had 0 false answers out of 64. Earlier held-out renders had larger individual errors, including 460 ms on a quiet fixture and 293 ms on the Reviewer's overlap fixtures. Report coverage and tail errors when interpreting these host measurements. The qualification command writes its results and exits unsuccessfully if any condition misses the stated targets.

```sh
OPENBLAS_NUM_THREADS=1 python3 -B qualify_acoustic.py --split requalification \
  --seed 1559831 --per-condition 64 --out /tmp/kr3-requalification.json
```

## Joining the raw block and backend timing (#9658)

Keep the raw played-run JSON, sanitized journal and plays JSON together. The
interleave snapshot omits the request identity. Record their SHA-256 hashes
and the optional stage export hash with the lamp, build, model, routing and
switch settings, run/block/pair/arm, boot, voice process and invocation. Give
each block its own files. This report accepts a single voice worker lifecycle
per block. Missing or duplicated boundaries and mixed lifecycles remain
unscored. An ordinal request epoch is meaningful only inside its original run.

On the collection host, pipe the already scoped voice journal for that block
in journalctl JSON format into the exporter. It reads stdin, filters the exact
lamp-voice service and writes IDs, event names, timestamps and elapsed times.
Keep the numeric export. The original messages can contain speech. The filter
runs before saving or transferring anything. The operator supplies the bounds
and invocation from the run manifest.

```sh
journalctl -u lamp-voice.service --since "$block_start" --until "$block_end" \
  "_SYSTEMD_INVOCATION_ID=$voice_invocation" -o json --no-pager |
  python3 -B kr3_join.py export > block.stages.jsonl
python3 -B kr3_join.py join block.json block.journal block.plays.json \
  --stages block.stages.jsonl > block.joined.jsonl
```

The stage file is optional. With only the three runner files, the diagnostic
reports acoustic interval and heard/first-streamed-audio boundaries where
attribution holds. With a stage file it also checks boot/PID/request, a single
invocation and the exact journal times of both common events. It reports the
round-one first event and piece-one ElevenLabs elapsed time. Heard-to-first-event
includes work before the chat was sent. When the optional round-one marker is
present, two further columns split at that pre-dispatch journal entry. Prepared
chat can already be in flight at this marker; this split measures journal events. Finalize start is estimated from the
heard log and its elapsed time. The TTS interval is nested inside the later
stages. Journal receipt and the cross-clock uncertainty limit individual legs.
Overlap can produce a negative acoustic interval.

Use the independently verified first **answer word** for the field checkpoint.
The join consumes the detector's estimated onset; it does not verify word
ownership, answer quality or completeness of the run manifest. The older
play-process-to-handoff proxy and lamp monotonic turn-clock records retain their
own time boundaries. The CLI does not pool arms, lamp IDs or unscored attempts.

### Operator listening marks

For authorized synthetic desk plays only, the candidate runner can call
`kr3_word_marks.mark_play(buffer, play, end_mac_s, headphone_device)` after
the microphone stops and before the RAM buffer is released. Run from an
interactive terminal with NumPy, SciPy and python-sounddevice available.
Select and verify the headphone output device before the session. Set
`end_mac_s` from the schedule before the next possible play, within the
25-second slice limit. The helper plays only this isolated clip and allows
the listener to audition smaller slices in RAM. Keep the returned record by
utterance ID; keep arm, detector result and timing journals hidden from the
listener. Choose unknown if the word or its onset is unclear. A separate
observer can record answer accuracy and cutoffs. On the field rig, verify
output routing and an independently marked known-boundary sample before
using operator marks. Importing the helper alone does not install a
runner hook.

### Installed voice receipt for the 18263 dbda run

The read-only identity check pins release 18263, its commit and the published
ARM64 lamp-voice SHA-256. The PM can stream the script over the existing
authorized SSH connection; it writes each receipt on the operator host.
Use fresh output filenames per block. Run the first command immediately before
capture, the second immediately after the microphone stops (before listening
marks). A failed command or mismatch makes that block unavailable for the
18263 comparison. Check the runner's stale-state and cleanup preflight
separately before playback.

```sh
ssh "$desk" 'sudo -n python3 -IB - lamp-dbda' < kr3_voice_identity.py > block.before.json
ssh "$desk" 'sudo -n python3 -IB - lamp-dbda' < kr3_voice_identity.py > block.after.json
test -s block.before.json && test -s block.after.json && cmp block.before.json block.after.json
```

Keep the two SSH exit statuses too. The script reads the updater state,
systemd unit properties and Linux procfs. It checks the mapped executable of
both the serving coordinator and its second-route child against the installed
voice path and published hash. The two observations also identify the boot,
voice invocation, PID and process start ticks, and fingerprint the unit and
its existing drop-in files. Record and review those existing overrides and
the run's model/flags in the block manifest. These snapshots neither reserve
the updater nor detect a transient file edit reverted between snapshots.

## Recorded desk baseline on lamp-dbda (8 Dec)

From this directory, run these commands on the Mac holding the completed kit.
Each command scores one segment and emits one JSON object of counts and
millisecond distributions. The scorer reads the kit in place. The optional
word reader runs on the same Mac through a private pipe and loads a local model.

```sh
export ANSWER_VENV="$HOME/lamp-tools/experience-eval/.venv-answer"
export ANSWER_MODEL="$HOME/lamp-tools/experience-eval/models/faster-whisper-base.en"
python3.12 -I score.py "$KIT_DIR" s0
python3.12 -I score.py "$KIT_DIR" c
```

The main Python needs NumPy and SciPy. With both environment variables unset,
only acoustic candidates are available. The kit root contains
`live-playlist.tsv`, `scripts.tsv`, `clips/ID.wav`, `plays-SEG.tsv` and
`SEG/{audio1,audio,bus}/`. Leading zeros in IDs matter. The per-play offset
maps ledger time onto lamp wall time to select bus events. Both acoustic
endpoints use the sample count on one channel. Gaps, publisher changes and
ambiguous replies receive explicit exclusion counts. Raw ears mic1 can supply
word measurements. With only mic2 the output is diagnostic.

Read the two segment tables separately. `played` and `unplayed` count the
segment's playlist, and `cohorts` splits actual plays by the kit's labels.
For the question/request cohort, `admitted` counts a lamp verdict and
`answer_packet` counts requests with a provider audio receipt.
`question_receipts` compares the final recognized question with the script,
ignoring case, punctuation and an optional greeting. A missing suffix is a
possible cutoff. An unmatched transcript alone cannot establish a cutoff.

The distributions use nearest-rank percentiles with their own n. A null
percentile means zero qualifying observations.

- `acoustic_candidate_ms` measures from the aligned last question word to a
  sustained rise in sound in the attributed playout window.
- `word_verified_ms` also requires the raw room mic, an audible opening
  matching the reply's first words, and evidence for the first word in a
  separate leading excerpt. The scorer abstains on ambiguous sounds,
  unmatched words and recognized stock openings.
- `spoken_reply_ms` further requires evidence that the lamp heard the
  complete question. This measures an attributed reply's opening. Open-ended
  requests still need a relevance check before claiming a goal result.
- `direct_answer_ms` is the subset with a recognized direct answer form.
  Both the attributed reply text and independently decoded audio must match
  the opening form for the played script. Report the played and verified
  counts by form in `question_forms`. The check concerns when the answer starts;
  factual accuracy, appropriateness and a matched quality comparison are
  separate. A small selective sample cannot establish whole-block performance.
- `playout_to_word_ms` is the signed difference between the room word and a
  corroborated `voice/timing.first_audio_us`. Its clock alignment depends on
  block capture timestamps. The three exchange stage distributions use the
  lamp's elapsed times. A chat piece and a model first token are distinct.

A cue with a separated answer burst can be recovered using the exchange's
cue-to-answer interval and the recorded playout. Ambiguous cues and failed
answers stay in the denominator. Compare coverage and exclusions beside any
timing. Of the 37 question-labeled scripts in s0, one is a bare greeting
and one asks the lamp to stop. In c, eight of 173 are greetings and two
ask it to stop. That leaves at most 35 and 163 opportunities for a spoken
reply, respectively. The segments have different wake
settings. They cannot establish the causal effect of prepared chat.
