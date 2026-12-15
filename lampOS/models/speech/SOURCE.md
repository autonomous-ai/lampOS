# silero_vad_16k_op15.onnx

Silero VAD v6, a small neural voice activity detector, as its own package
ships it: the 16 kHz-only ONNX at opset 15 from the `silero-vad` 6.3 wheel
on PyPI (`silero_vad/data/silero_vad_16k_op15.onnx`). Not ours, not
retrained. `lamp-eyes` reads it with `LAMP_EYES_SPEECH_OWN=on`
(`crates/eyes/src/own_speech.rs`, docs/eyes.md): whether someone near the
lamp is making speech sound, for the speaking read's line gate (#9157).

| | |
|---|---|
| File | `silero_vad_16k_op15.onnx`, 1,250,932 bytes. Not in git: a part's models come from a release. Until one carries it, a lamp run places it at `/opt/lampOS/eyes/models/silero_vad_16k_op15.onnx`, or names it in `LAMP_EYES_SPEECH_OWN_MODEL`. For the host test that runs it, put it at `lampOS/.cache/speech/` |
| SHA-256 | `59892301a48e373121ff29ef512598b4e5ff7ebba1a461e05d490fb3c21b354b` (`own_speech::MODEL_SHA256`; another file is refused before the ONNX parser sees it) |
| Inputs | `input`, float32 `[1, 576]`: a 512-sample window (32 ms at 16 kHz, -1 to 1) with the 64 samples before it as context; `state`, float32 `[2, 1, 128]`, the last window's; `sr`, int64 scalar, 16000 |
| Outputs | `output`, float32 `[1, 1]`: the probability the window is speech; `stateN`, float32 `[2, 1, 128]`, for the next window |
| Graph | ONNX opset 15, 84 nodes (Conv, Gemm, the LSTM cell written out in Sigmoid and Tanh): no `If`, so tract runs it |
| Matches ONNX Runtime | under tract 0.23.8, to within 1e-4 in every window of a made-up 3 s signal with its state carried (`own_speech::tests::tract_reads_the_made_up_signal_as_onnx_runtime_does`, `crates/eyes/tests/fixtures/own_speech/make_reference.py`) |

## Where it comes from, and under which licence

`pip download silero-vad==6.3 --no-deps`, then the file from the wheel's
`silero_vad/data/`. The silero-vad project (snakers4/silero-vad) is under
the MIT licence, which lets it be used and passed on with its notice.
