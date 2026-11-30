"""Checks that build_blocks.py, run on hey-lamp-1.tar, makes lamp-dbda's 32 blocks to the byte, and writes blocks.tsv
(each block's level, SHA-256, length and clip count) for the 52e6 recording.

    python3 -I check_blocks.py TAR DBDA_DIR REBUILD_DIR OUT_DIR

DBDA_DIR holds dbda's index.tsv and blocks/; REBUILD_DIR is an empty folder (with blocks/ made here) the rebuild goes
into. Exit 1 when a block or the index differs.
"""

import hashlib
import subprocess
import sys
import wave
from pathlib import Path


def sha(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def main() -> None:
    tar, dbda, rebuild, out = (Path(a) for a in sys.argv[1:5])
    (rebuild / "blocks").mkdir(parents=True, exist_ok=True)
    subprocess.run([sys.executable, "-I", str(out / "build_blocks.py"), str(tar), str(rebuild)], check=True)
    same_index = (rebuild / "index.tsv").read_bytes() == (dbda / "index.tsv").read_bytes()
    counts = {}
    for line in (dbda / "index.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        b = int(line.split("\t")[0])
        counts[b] = counts.get(b, 0) + 1
    rows, bad = [], 0
    for p in sorted((dbda / "blocks").glob("block-*.wav")):
        b = int(p.stem.split("-")[1])
        s = sha(p)
        bad += s != sha(rebuild / "blocks" / p.name)
        with wave.open(str(p)) as w:
            secs = w.getnframes() / w.getframerate()
        rows.append(f"{b:03d}\t{'1.0' if b % 2 == 0 else '0.5'}\t{s}\t{secs:.3f}\t{counts.get(b, 0)}")
    (out / "blocks.tsv").write_text("block\tlevel\tsha256\tseconds\tclips\n" + "\n".join(rows) + "\n")
    print(f"index.tsv the same: {same_index}; blocks {len(rows)}, differing from the rebuild: {bad}; "
          f"{sum(float(r.split(chr(9))[3]) for r in rows) / 3600:.2f} h of blocks")
    sys.exit(0 if same_index and bad == 0 else 1)


if __name__ == "__main__":
    main()
