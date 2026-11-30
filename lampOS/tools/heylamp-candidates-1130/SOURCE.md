# heylamp-4 and heylamp-5: name model candidates for a test (#8907)

These are test files for the A/B/C on a second lamp, not a release. Neither model has shipped, and this branch is never merged. Each has the shape, input and front end of `lampOS/models/name/name.onnx` (input `[1, 16, 96]` float, output `[1, 1]`), and can be staged in its place in a /run models folder.

| File | Bytes | SHA-256 | Hears |
|---|---:|---|---|
| `heylamp-4.onnx` | 124,135 | `a1a2ac235a023ca25554b9b905d3b19f6ae878cb5bc89261577bd0899262f7c5` | "Hey Lamp" (also "Hey, Lamp", "Um, hey Lamp", "Okay, hey Lamp"), "Hi Lamp", "Hello Lamp" |
| `heylamp-5.onnx` | 124,135 | `9a58ea2e7c1b8e3fbd12fd3c32d3cfd0073829e7c196e2477fa499d7f5e45682` | The same, plus "OK Lamp" |

A bare "Lamp" and the look-alikes are not calls for either model. The bar on the lamp is `--least 0.9`.

## Attribution

- LibriTTS (Zen et al., 2019), CC BY 4.0, through Piper's en_US-libritts-high voice
- LibriSpeech (Panayotov, Chen, Povey and Khudanpur, 2015), CC BY 4.0
- Speech Commands v0.02 (Warden, 2018), CC BY 4.0
- VoxPopuli (Wang et al., 2021), CC0
