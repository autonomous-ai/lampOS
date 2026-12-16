"""Independent OpenSSL verification of the synthetic reader interoperability cases."""
import base64
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
R = runpy.run_path(str(HERE / "lampos-rollout.py"))
CASES = json.loads((HERE / "lampos-rollout-fixture.json").read_bytes())


class Grant(unittest.TestCase):
    def test_interop(self):
        public = base64.b64decode(CASES["test_public"], validate=True)
        with tempfile.TemporaryDirectory() as tmp:
            msg, sig = Path(tmp, "message"), Path(tmp, "signature")
            for name in ("gate", "stable", "pause", "widen"):
                obj = CASES[name]
                raw = base64.b64decode(obj["authorization"], validate=True)
                fields = json.loads(raw)
                msg.write_bytes(b"lampos-rollout/1\0" + raw)
                sig.write_bytes(base64.b64decode(obj["signature"], validate=True))
                subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
                                "-inkey", "/dev/stdin", "-in", msg, "-sigfile", sig], check=True,
                               input=bytes.fromhex("302a300506032b6570032100") + public)
                self.assertEqual(R["grant"](public, lambda data: sig.read_bytes() if data == msg.read_bytes()
                                            else b"", **fields), R["encoded"](obj))
                self.assertEqual(fields["gate_ids"], [hashlib.sha256(b"lampos-rollout/1\0lamp-7071").hexdigest()]
                                 if name == "gate" else [])

    def test_reject_invalid(self):
        fields = json.loads(base64.b64decode(CASES["stable"]["authorization"]))
        for change in (dict(channel="main"), dict(share_bps=1001), dict(share_bps=False), dict(revision=0),
                       dict(expires_at=fields["not_before"]), dict(cdn_envelope_sha256="short"),
                       dict(gate_ids=["a"*64]), dict(audience="gate"), dict(audience="unknown"),
                       dict(audience="gate", gate_ids=["b"*64]*2),
                       dict(audience="gate", gate_ids=[f"{i:064x}" for i in range(33)])):
            with self.assertRaises(ValueError):
                R["payload"](**dict(fields, **change))


if __name__ == "__main__":
    unittest.main()
