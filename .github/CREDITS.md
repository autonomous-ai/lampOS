# Credits

What a robot runs depends on its [profile](../robots/) and installed parts.
The [product manifest](../os/deploy/product/models.json) lists the models,
runtime and recorded notices the updater fetches and verifies.

## Models and data

| Part | Contributors and sources |
| --- | --- |
| Listening | Google's [YAMNet](../os/docs/sound-events.md), converted to ONNX (Apache-2.0). [AudioSet ontology](https://research.google.com/audioset/ontology/) by Google, CC BY-SA 4.0. |
| Name and stop words | The [name](../models/name/SOURCE.md) and [stop](../models/stop/SOURCE.md) records credit the training data, including Speech Commands, LibriSpeech and Piper speech generated from LibriTTS voices. The name detector uses openWakeWord features. |
| Conversation | Pipecat's [Smart Turn](../os/docs/endpoint-pilot.md) detects turn endings. [CAM++ from 3D-Speaker](../os/docs/same-voice.md) checks for the same speaker (Apache-2.0). |
| Faces | OpenCV Zoo's [YuNet (MIT) and SFace (Apache-2.0)](../models/training/npu-yunet/README.md), plus Google's MediaPipe [Face Mesh](../models/mouth/SOURCE.md) and [Blendshape](../models/blendshapes/SOURCE.md) models (both MediaPipe models Apache-2.0). |
| Active speaker | [Light-ASD](../models/training/npu-yunet/asd/README.md) and [Silero VAD](../models/speech/SOURCE.md) (MIT). Light-ASD credits the AMI Meeting Corpus ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). |
| Memory search | Sentence Transformers' all-MiniLM-L6-v2 (Apache-2.0 per the product manifest). |

We could not verify the licences for the exact openWakeWord and Smart Turn
weights from this tree.

## Runtime and drivers

- Microsoft's [ONNX Runtime](../os/docs/endpoint-pilot.md) runs models on the robot (MIT).
- [Sonora](../os/third_party/sonora/PATCH.md) carries WebRTC audio processing (BSD-3-Clause).
- The updater uses [tough](../os/vendor/tough/Cargo.toml) for The Update Framework (MIT or Apache-2.0).
- The Python skill helper bundles [websockets](../os/crates/tasks/script-helper/runtime/README.md) by Aymeric Augustin and contributors (BSD-3-Clause).
- The [Linux media headers](../os/vendor/linux-uapi-v6.12-adc218676eef/UPSTREAM.json) retain their kernel notices and BSD-3-Clause option.
- [Reachy Mini](../robots/reachy-mini/README.md) uses Pollen Robotics' local daemon. Its licence is unverified here.

## Agents

The [installers](../os/crates/update/src/) obtain Anthropic's [Claude Code](https://claude.com/claude-code),
OpenAI's [Codex](https://github.com/openai/codex), [OpenClaw](https://github.com/openclaw/openclaw)
and Nous Research's [Hermes](https://nousresearch.com) separately.
We could not verify the installed packages' licences from this tree.
