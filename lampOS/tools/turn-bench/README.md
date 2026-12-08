# Offline ARM64 turn-model benchmark for #9658

The holder runs `./turn-bench/run` after extracting the verified archive. The wrapper allows 240 seconds for both models on both core types, with a three-second kill grace. It selects an allowed Cortex-A76 first and a Cortex-A55 second using Linux CPU part IDs. It exits unsuccessfully if either is unavailable. It uses the bundled ONNX Runtime and generated mono PCM with the product running. It opens no audio device and changes no service or CPU settings.

Each successful run prints four whitespace-separated numeric rows. Columns are Linux CPU index, model (1 for turn-1-mini by p99lab FP32, 2 for Scicom Whisper-tiny int8), timed iterations, process CPU p50 and p90 in ms, wall p50 and p90 in ms, and last output probability. Each model warms up eight times per core. The streaming graph advances 160 ms and carries its state. Each Scicom query includes the eight-second Whisper feature extractor. A failure exits nonzero without printing a partial timing table.

The native extractor uses KissFFT and the pinned Whisper mel filters. The model weights and thread count match the held-out replay. The CPU implementation and deterministic generated input differ from the Python host replay. These rows measure serving cost under desk load. Model quality comes from the labelled replay on issue #9658.
