import io
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import extract


def image():
    data = bytearray(9 * 512)
    data[510:512] = b"\x55\xaa"
    data[450] = 0x83
    struct.pack_into("<II", data, 454, 1, 8)
    data[1592:1594] = b"\x53\xef"
    return data


class Extraction(unittest.TestCase):
    def test_partition_offset_and_sparse_tail(self):
        with tempfile.TemporaryFile() as disk:
            extract.partition(io.BytesIO(image()), disk)
            self.assertEqual(disk.seek(0, 2), 32 << 30)
            disk.seek(0)
            self.assertEqual(disk.read(4096), image()[512:])

    def test_malformed_image(self):
        for offset in (450, 454, 458, 462, 510, 1592):
            data = image()
            data[offset] ^= 1
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                extract.partition(io.BytesIO(data), io.BytesIO())

    def test_truncated_partition(self):
        with self.assertRaises(ValueError):
            extract.partition(io.BytesIO(image()[:-1]), io.BytesIO())

    def test_digest_before_decompression(self):
        with tempfile.TemporaryDirectory() as work, patch("extract.subprocess.Popen") as xz:
            source = Path(work) / "wrong.xz"
            source.write_bytes(b"not a release")
            with self.assertRaisesRegex(ValueError, "digest"):
                extract.extract(source, source)
            xz.assert_not_called()
            self.assertEqual(source.read_bytes(), b"not a release")


if __name__ == "__main__":
    unittest.main()
