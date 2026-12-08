# A single missing mic block can move a verified answer onset

On ten intact synthetic plays the scorer located the same question and answer marks as the frozen room ledger. After replacing a single 20 ms mic block with silence, all 70 variants still passed word verification and kept the original direct-opening grade. Sixteen variants moved the answer mark. Eight crossed the 1,500 ms threshold from within to over it.

| Block containing the indicated time | Measured | Changed input marks | Changed answer marks | Change in latency across all ten | Threshold crossings |
|---|---:|---:|---:|---:|---:|
| 650 ms before last input | 10 | 0 | 0 | 0 ms | 0 |
| 300 ms before last input | 10 | 0 | 0 | 0 ms | 0 |
| Last input | 10 | 0 | 0 | 0 ms | 0 |
| Halfway between both sound marks | 10 | 0 | 0 | 0 ms | 0 |
| 20 ms before answer onset | 10 | 0 | 0 | 0 ms | 0 |
| Answer onset | 10 | 0 | 8 | 0 to +15 ms | 4 |
| 20 ms after answer onset | 10 | 0 | 8 | 0 to +35 ms | 4 |

Each variant starts from the same intact track and replaces exactly 320 samples at its native block boundary. The scorer gets the original timing, decoded reference and word checks. Removing energy just after onset can delay the sustained-rise detector past the missing block. Five original latencies were 1,495.88–1,499.25 ms. The five other plays used the same question clips with a 200 ms shorter wait. The eight threshold crossings occurred on four distinct plays. There are three distinct reference WAV byte streams in the ten plays.

The earlier hole placements reproduced the input mark even when the last-input block was silenced. The estimator locates that edge using the aligned clean reference. Matching its result does not show what the missing microphone samples contained. Keep a loss touching the acoustic evidence unresolved. The s0 count remains two timed replies until another method qualifies an additional recording. [Native s0 gap census](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7530627584)

The [70 numeric results](gap-fill-controls.jsonl) retain each intact latency and each signed change. Run the following with NumPy and SciPy available, the original scorer files from `5657c4f81`, and the local base.en decoder configured with `ANSWER_VENV` and `ANSWER_MODEL`. The program opens only the bundled synthetic recording and needs no retained lamp kit.

```sh
python3.12 -IB gap_fill_sensitivity.py SCORER_DIR
```
