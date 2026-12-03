# Quiet-call input gain on heylamp-7

Keep digital gain off. All four settings heard the same 25 of 41 quiet mic2 calls. Each gain setting added at least one false wake during the same recorded human meeting.

| Paired cohort | Off | Fixed +2.25 dB | Fixed +6 dB | Slow normalizer |
| --- | ---: | ---: | ---: | ---: |
| Quiet mic2 calls heard, 41 | 25 | 25 | 25 | 25 |
| Lower playback setting, 209 calls | 174 | 173 | 160 | 174 |
| Higher playback setting, 191 calls | 165 | 161 | 156 | 166 |
| All held-out calls heard, 400 | 339 | 334 | 316 | 340 |
| Held-out non-call clips that woke, 400 | 25 | 23 | 30 | 24 |
| AMI meeting, 29.78 min, false wakes | 6 | 7 | 8 | 7 |
| Recorded ordinary-sentence montage, 86.31 s, false wakes | 1 | 0 | 0 | 1 |
| Digital scene D, 179.89 s, false wakes | 0 | 0 | 0 | 0 |
| Same scene D at −12 dB, false wakes | 0 | 0 | 0 | 0 |

The two playback settings are afplay 0.5 and 1.0, with the Mac at volume 70 and the lamp about 0.4–0.6 m away. Quiet is defined on the unmodified clip as its 90th percentile 20 ms RMS below −25 dBFS. These rows overlap. Across the 41 quiet calls the median peak scores in column order were 0.9881, 0.9890, 0.9882 and 0.9881. Among the 16 misses they were 0.2314, 0.2091, 0.2414 and 0.2367.

We included fixed +2.25 dB to match the magnitude of the reported mic2 mixer attenuation. Across the 400 calls it recovered one and lost six. On the 400 non-calls it introduced one false wake and removed three. Fixed +6 dB recovered eight calls and lost 31, introduced ten false wakes and removed five. It would saturate at least one original sample in 683 of the 800 speech intervals. Slow normalization recovered one call at the higher playback level and removed one isolated false wake. All three settings retained the original six meeting wakes. Fixed +2.25 dB added a wake at 1127.52 s, slow normalization added one at 636.16 s, and fixed +6 dB added both.

## Detector and inputs

All arms used heylamp-7 seed zero, SHA-256 `d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35`, the product front-end models, 10 ms grid spacing, wake gate 0.03 and hearing threshold 0.90. Counts use the detector’s emitted hearings. Peaks use its highest score per file. The `check` runner waits for supplementary grids deterministically. Each clip starts with fresh detector and gain state. Each continuous recording keeps that state for its full duration.

The private 52e6 draft release contains 32 blocks with a sync chirp and no missing sequence numbers. We verified its four file hashes, aligned each block by correlating the recorded PCM with the known chirp and scored all 800 `split=test` rows in the original manifest. Each window adds 300 ms before and 500 ms after the source interval. The release contains the volume-70 campaign. Sixth’s separate volume-45 run reported 4/10 and 7/10 in two different room conditions. A journal score cannot be replayed through a new audio front end. [Recording and checksums](https://github.com/autonomous-ai/lampOS/issues/8907#issuecomment-7284657740) · [Volume-45 runs](https://github.com/autonomous-ai/lampOS/issues/8907#issuecomment-7300072607)

The continuous human-talk control is AMI Consortium meeting EN2002b, single distant array channel 1, CC BY 4.0. We replayed all 28,589,568 samples at 16 kHz. None of the four manual word transcripts contains “lamp.” The recording SHA-256 is `e3650cc84250caa0992ac0398f4a3127a8c14ed2c93edc10535245335cc41077`. It is distributed in `sdm/test-00000-of-00003.parquet` (SHA-256 `36f277c695a47e4f28b8f73060df611d89fa32deb0a095aca79330eb5d58249c`). The observed rates were 12.1, 14.1, 16.1 and 14.1 false wakes per hour on this meeting. [AMI corpus and annotations](https://groups.inf.ed.ac.uk/ami/download/) · [SDM recording mirror](https://huggingface.co/datasets/diarizers-community/ami)

The recorded montage concatenates, in manifest order, 29 held-out mic2 non-call clips selected by transcript before scoring. We included ordinary sentence openings matching `^(I |I'm |It |It's |That |We |They |Did you |Who |No, |Yes, |Thanks|How |Can you |Nice |See you|Bye, |Send it )` case-insensitively and excluded text matching `\blamp|\bhey\b`. The scene-D control uses all 30 dialogue and 13 monologue lines from the eval, rendered in order with the original macOS voices (Samantha/Daniel alternating, then Ralph) and one second of silence after each line. Its two levels repeat the same content. The historical experience runs retained no scene-D microphone PCM.

## Reproduce the held-out table

Fetch the private recording and check it against `SHA256SUMS`. Use the play list from `2ec92b4ca65a8ad7a6b9da6c1f4d69d40054edbf`, path `lampOS/tools/heylamp-play-52e6/play-list.tsv` (SHA-256 `ccaca6a54d4e5119eabb998c177ea8f5e4c2aad64b286298a76f81746e22f9e6`). Place the pinned candidate and product mel/embedding models in one model directory. From the lampOS workspace:

```sh
cargo build --release -p lamp-name
python3 docs/verification/name-input-gain/replay.py \
  "$recording_dir" "$play_list" "$models" "$lamp_name_binary" "$private_scratch"
```

The replay requires Python, NumPy and SciPy. Its output contains private PCM windows and a numeric scores table. [Paired numeric results](scores.tsv)
