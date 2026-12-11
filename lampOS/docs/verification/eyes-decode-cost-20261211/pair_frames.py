"""9 Dec's 25-a-second capture as `lamp-eyes-replay --asd` reads it.

    python3 -I pair_frames.py FRAMES25_BIN FACES_JSONL OUT_FRAMES_BIN

The capture's `frames25.bin` (each frame stamped on arrival) with each frame
stamped as its line in `asd-in/faces.jsonl` (which `asd_input.py` wrote, one
line a frame in the same order, its stamp the capture time): the
`frames.bin` that script wrote and the run's README says was deleted. The
JPEGs are copied byte for byte; prints the frame count.
"""
import json
import struct
import sys


def main(frames25, faces, out):
    count = 0
    with open(frames25, "rb") as source, open(faces) as lines, open(out, "wb") as sink:
        for line in lines:
            at = json.loads(line)["at_us"]
            _, length = struct.unpack("<QI", source.read(12))
            jpeg = source.read(length)
            assert len(jpeg) == length, "frames25.bin ends early"
            sink.write(struct.pack("<QI", at, length))
            sink.write(jpeg)
            count += 1
        assert len(source.read(12)) < 12, "frames25.bin has frames left over"
    print(count)


if __name__ == "__main__":
    main(*sys.argv[1:4])
