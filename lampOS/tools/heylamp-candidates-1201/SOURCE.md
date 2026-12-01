# heylamp-7: a name model candidate for a test (#8907)

A test file for the A/B on a second lamp, not a release: it has not shipped, and this branch is never merged. heylamp-4 and heylamp-5 are beside it in `../heylamp-candidates-1130/`. The bar on the lamp is `--least 0.9`. The MUSAN recordings under CC BY that the training used are credited in `CREDITS-MUSAN-CC-BY.tsv`.


Made on 30 Nov 2026 for the "Hey Lamp" retrain (#8907). It has not shipped.
It has the shape, input and front end of `lampOS/models/name/name.onnx` (that file's SOURCE.md) and can be installed
in its place. It hears "Hey Lamp" (also "Hey, Lamp", "Um, hey Lamp", "Okay, hey Lamp"), "Hi Lamp" and "Hello Lamp",
alone or with an ask: heylamp-4's call set (the product owner, 30 Nov 15:5x). "OK Lamp", a bare "Lamp" and the
look-alikes are not calls. It is heylamp-4's recipe with every example, call or not, put through another lamp's
channel at random (training/name/lampchannel.py: a room from a bank of simulated responses and the talker's
distance, a microphone's response, noise and a floor, an AGC; 75 % of examples).

| File | Bytes | SHA-256 | Seed |
|---|---:|---|---|
| `heylamp-7.onnx` (seed 0, the candidate) | 124,135 | `d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35` | 0: the candidate |

## Attribution (it ships with the model)

- LibriTTS (Zen et al., 2019), CC BY 4.0, through Piper's en_US-libritts-high voice
- LibriSpeech (Panayotov, Chen, Povey and Khudanpur, 2015), CC BY 4.0
- Speech Commands v0.02 (Warden, 2018), CC BY 4.0
- VoxPopuli (Wang et al., 2021), CC0
- MUSAN (Snyder, Chen and Povey, 2015): only its files under CC0, public domain or CC BY were used (976 clips, 12.2 h:
  796 Freesound recordings marked public domain, 20 SoundBible recordings in the public domain, 62 SoundBible
  recordings under CC BY 3.0, and 97 music tracks under CC BY or in the public domain, among them Kevin MacLeod's
  under CC BY 3.0). Each file, its licence and its credit line are listed in
  `CREDITS-MUSAN-CC-BY.tsv` here (the CC BY ones); the CC BY ones need their credit lines
  with the model.

## What it was trained on

| Source | Used for | Licence |
|---|---|---|
| Backend's "Hey Lamp" clips (#8907): ElevenLabs and Gemini voices, 29,558 clips to train on, 2,828 to validate | Calls, near misses and other words | ElevenLabs: the company's plan allows training (the product owner, 29 Nov); Gemini: allowed |
| lamp-dbda's own recordings of 2,400 of those clips (2,191 to train on, 209 to validate), and of fw-blocks 02-05 | The same, through a lamp's room, loudspeaker and mic2; long talk | Ours |
| Piper's `en_US-libritts-high`: 5,808 lines in 726 voices to train on, 520 in 65 to validate (set `piper-1128-7`) | Calls, near misses and other words | The voice: trained from scratch on LibriTTS train-clean-360, CC BY 4.0; the piper-voices repository: MIT. `piper-tts` 1.8.0 (GPL-3.0-or-later) only made the audio |
| Speech Commands v0.02: its words, and the first 70 % of its six noise recordings | Other words; noise | CC BY 4.0 |
| LibriSpeech dev-clean and dev-other; fw-blocks 02-03 (train-clean-100, two shards, 19 readers each) | Talk around a call, long talk | CC BY 4.0 |
| VoxPopuli English train (fw-blocks 04-05, 22 speakers a block) | Long talk | CC0 |
| MUSAN's CC0, public-domain and CC BY noise and music (above) | Noise under the sound (the channel stage) | As listed per file |
| 3,000 room responses made with pyroomacoustics 0.8.4 (MIT): shoebox rooms, RT60 0.06-1.24 s, 0.3-4 m (`rirs-1130.npz`, SHA-256 `2ef4edfd…`) | Rooms and distance (the channel stage) | Made here; no recording in them |
| wav2vec 2.0 base 960 h (torchaudio) | Only to find where a word ends | MIT |

Never trained on, and kept that way as held-out lamps (the first builder, 30 Nov 19:1x): October's lamp recordings
and lamp-52e6's recording of the 3,200 clips (30 Nov). Tested on only: Backend's held-out voices and OpenAI's 4,500 clips
(OpenAI's output is for tests only), Piper's 113 held-out LibriTTS speakers, `en_GB-cori-medium` (Hi-Fi TTS, CC BY 4.0)
and `en_US-ljspeech-medium` (public domain), LibriSpeech test-clean and test-other, VoxPopuli English test, October's
macOS voices through a lamp, an office hour lamp-dbda recorded, and lamp-52e6's copies.

## How it was made

`lampOS/training/name/heylamp.py inputs` (branch `first/heylamp-lamp-channel` at `e6cbdfd61b`, local) with
`--talk-scale 1 --calls 2 --hard 2 --partial 0 --augment rirs-1130.npz --augment-noise musan-ok`, then
`lampOS/training/stop/train.py --shape time --hidden 64 --steps 12000 --heard -99 --lowest -99 --against 3 --hard 0
--seed N` with `OMP_NUM_THREADS=3`. The chains are `chain-7a2.sh` and `chain-7b.sh` / `chain-night*.sh` in
`~/lamp-voice-data/heylamp-8907/lamp-channel-1128/work/tools/`, whose `eval-rr/` holds every test's scores.
