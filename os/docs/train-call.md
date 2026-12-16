# Screen a new wake phrase on a Mac

This is an offline training job for a short English call. The quick grade uses
synthetic voices only. It costs zero speech credits. A job never reads goal
recordings, writes the shipped model, installs a file or contacts a robot.

## Prepare the host once

From `os/`, use the same environment as the stop trainer. If the four
assets already exist, skip their downloads. The job checks their SHA-256
before inference. Keep the default Cargo target directory.

```sh
cargo build --locked --release -p pai-name
cache="$PWD/.cache/stop"
(cd models/training/stop && UV_PROJECT_ENVIRONMENT="$cache/venv" uv sync --locked --python 3.12)
mkdir -p "$cache/oww" "$cache/piper"
for f in melspectrogram.onnx embedding_model.onnx; do
    curl -fLsS "https://github.com/dscripka/openWakeWord/releases/download/v0.5.1/$f" -o "$cache/oww/$f"
done
for f in en_US-libritts-high.onnx en_US-libritts-high.onnx.json; do
    curl -fLsS "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/libritts/high/$f" -o "$cache/piper/$f"
done
```

## Run and read the result

```sh
sh models/training/name/run.sh test_quick.py
sh models/training/name/run.sh quick "Hey Reachy" --near "Hey Richie" --near "Hey Ricky" \
    --near "Hey peechy" --near "Hey Rita" --near "Hey Richard"
```

Piper reads “Reachy” with a hard K. The prompts use “Reechy” for /riːtʃi/ and retain both spellings in the manifest. Check pronunciation before using a new name.

The first line gives the private run folder under `.cache/name/quick/`.
Only a completed run has `scores.json`. Keep it with `name.onnx` and
`replay.tsv`. The folder also holds synthetic clips, labels in `clips.json`
and links to the two shared models. For a retry, replace the `--near`
arguments with `--reuse /absolute/path/to/run` for the same phrase. Keep the
original directory because the retry links to its synthetic clips. Reusing
a split for tuning makes it development data. Use fresh independent evidence
for qualification.

Piper en_US-libritts-high uses [LibriTTS](https://www.openslr.org/60/)
(Zen et al., 2019, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)).
We synthesize calls, other names, questions and replies at varied speeds,
then vary gain, noise and alignment. Speakers whose ID modulo eight is
seven are held out before generation. The remaining 791 speakers supply
training data. The stop trainer’s time convolution network learns from
16 × 96 embeddings for 1,800 optimizer steps. Piper varies between runs.

The [name detector](name.md) runs `pai-name check` to replay the exported classifier at threshold
0.9 and a 10 ms grid. The checker prints an event when a hearing closes.
Each file gets 2.11 seconds of additional silence to close the last hearing.
This padding is excluded from the hourly denominator. The job rejects an
incomplete replay or a peak above the threshold with no closed event.
Read the three measurements separately.

- `call` counts isolated calls heard at least once out of 113 held-out voices.
- `near` counts false accepts on 226 similar or competing phrases.
- `talk` counts events on 226 synthetic utterances joined with 200 ms pauses
  and a final second of silence. The rate is events × 3,600 / elapsed audio
  seconds. Short exposure and repeated text limit the estimate. Zero events
  do not establish a room rate.

## Hey Reachy, Mac 3, 15 December 2026

The command above on an M2 Ultra used zero speech credits. Model SHA-256
`c6010f0e082ee44e66b3831971e5955cb956e12925289a225702718ebf03d23c`.
The corrected synthesis, training and initial check took 904 seconds.
We then replayed the same model with the trailing silence above (232 seconds)
because the original check ended before all hearings closed. The numbers
below use the corrected replay only. The discarded hard-K batch is excluded.

- 111/113 isolated calls heard (98.2%).
- 17/226 competing phrases accepted. Seven “Hello Reachy”, six “They said
  Reachy”, two “Hi Reachy”, one “Hey Rita” and one “Hey Ricky”. None of the
  16 “Hey Lamp” clips woke it.
- Zero events in 369.19 seconds of synthetic talk (observed 0/hour).
  No real voices or Reachy hardware were tested. Keep the current call.

## Qualified grade

Keep the current call until the target body passes an independent test.
Use 500 held-out played calls (at least 475 heard), 200 non-calls, real
speakers at the desk and timed room talk (at most one false wake per hour).
Report real voices separately and check that the voice route answers.
The quick command cannot award this grade.

[Tiếng Việt](vi/train-call_vi.md)
