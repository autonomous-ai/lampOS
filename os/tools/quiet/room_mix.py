"""Rebuild the two AMI cuts locally from pinned public IHM shards. No text output."""

import hashlib
import io
import re
from pathlib import Path

import numpy as np
import pyarrow.parquet as pq
import soundfile as sf

# AMI Meeting Corpus, AMI Consortium, CC BY 4.0. See room-leg.md for credit and edits.
CUTS = (
    (
        "p",
        "ES2010b",
        90,
        1.9747292489047246,
        "9c246d2f1896812a0283e4717949c627f70798784b2043d1bd4a5bdf9f59b071",
    ),
    (
        "d",
        "ES2002b",
        260,
        1.6063999024003537,
        "fdbcc52c7a7b061f751c966458325c146287e8d57330dc02481f55552ac4dd4a",
    ),
)


def mix(key, meeting, start, gain, pin):
    source = Path(key + ".parquet")
    with source.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != pin:
            raise ValueError("unexpected AMI shard")
    rows = pq.read_table(
        source,
        filters=[
            ("meeting_id", "=", meeting),
            ("begin_time", "<", start + 600),
            ("end_time", ">", start),
        ],
    ).to_pylist()
    if len({r["speaker_id"] for r in rows}) != 4:
        raise ValueError("need all speakers")
    samples = np.zeros(600 * 16000)
    for row in rows:
        if re.search(r"\blamps?\b", row["text"], re.IGNORECASE):
            raise ValueError("name in annotation")
        audio, rate = sf.read(io.BytesIO(row["audio"]["bytes"]))
        if rate != 16000:
            raise ValueError("wrong sample rate")
        i = round((row["begin_time"] - start) * rate)
        samples[max(i, 0) : i + len(audio)] += audio[max(0, -i) : len(samples) - i]
    if np.max(abs(samples)) * gain >= 1:
        raise ValueError("clipping")
    sf.write(key + "mix.wav", samples * gain, 16000, subtype="PCM_16")


if __name__ == "__main__":
    for cut in CUTS:
        mix(*cut)
