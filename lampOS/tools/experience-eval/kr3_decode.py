"""Private pipe for the optional installed offline decoder, no transcript file."""

import base64
import json
import re
import sys
from pathlib import Path

import numpy as np
from faster_whisper import WhisperModel

if __name__ == "__main__":
    model = WhisperModel(
        str(Path(sys.argv[1]).resolve(strict=True)),
        device="cpu",
        compute_type="int8",
        cpu_threads=2,
        num_workers=1,
        local_files_only=True,
    )
    print("ready", flush=True)
    for line in sys.stdin.buffer:
        pcm = (
            np.frombuffer(base64.b64decode(line, validate=False), dtype="<i2").astype(
                np.float32
            )
            / 32768
        )
        segments, _ = model.transcribe(
            pcm,
            language="en",
            word_timestamps=True,
            vad_filter=False,
            condition_on_previous_text=False,
            beam_size=3,
        )
        tokens = [
            (token, w.start, w.probability)
            for seg in segments
            for w in (seg.words or [])
            for token in re.findall(
                r"[a-z0-9]+(?:'[a-z]+)?", w.word.lower().replace("’", "'")
            )
        ]
        print(json.dumps(tokens), flush=True)
