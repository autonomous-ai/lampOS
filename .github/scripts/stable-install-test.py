"""Offline tests with a disposable signing identity."""
import base64
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch

S = runpy.run_path(str(Path(__file__).with_name("stable-install.py")))
HASH = hashlib.sha256(b"original").hexdigest()
UNIT = "deploy/product/lamp-setup@.service"
CONF = "deploy/product/lampos.conf"
ENV = "deploy/product/settings/update.env"
M = dict(channel="lamp-voice", sequence=1, commit="a" * 40,
         units=[dict(lamp="product", unit="lamp-setup.template.service", sha256=HASH)],
         settings=[dict(path="/etc/tmpfiles.d/lampos.conf", sha256=HASH),
                   dict(path="/etc/lampOS/update.env", sha256=HASH)])


class StableInstall(unittest.TestCase):
    def test_only_matching_open_pr_and_fork_fallback(self):
        targets = S["targets"]
        head = dict(ref="work", repo=dict(id=7), sha="a" * 40)
        event = dict(event="pull_request", path=".github/workflows/workspace-paths.yml",
                     head_sha=head["sha"], head_repository=head["repo"], head_branch="work",
                     pull_requests=[dict(number=8)])
        live = json.dumps(dict(state="open", head=head))
        with patch.dict(targets.__globals__, run=lambda *args: live):
            self.assertEqual(list(targets("repo", event)), [8])
            for change in (dict(head_repository=dict(id=9)), dict(head_branch="other"),
                           dict(head_sha="b" * 40), dict(event="push"), dict(path="other")):
                self.assertEqual(list(targets("repo", dict(event, **change))), [])
        replies = iter([json.dumps(event["pull_requests"]), live])
        with patch.dict(targets.__globals__, run=lambda *args: next(replies)):
            self.assertEqual(list(targets("repo", dict(event, pull_requests=[]))), [8])

    def test_signature_over_exact_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            key, raw = Path(tmp, "key"), Path(tmp, "payload")
            raw.write_bytes(json.dumps(M).encode())
            run = S["run"]
            run("openssl", "genpkey", "-algorithm", "ED25519", "-out", key)
            public = run("openssl", "pkey", "-in", key, "-pubout", "-outform", "DER")[-32:]
            sig = run("openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", raw)
            encode = base64.b64encode
            envelope = dict(format="lampos-update/1", key=hashlib.sha256(public).hexdigest()[:16],
                            signature=encode(sig), manifest=encode(raw.read_bytes()))
            self.assertEqual(S["verified"](envelope, encode(public)), M)
            envelope["manifest"] = encode(raw.read_bytes() + b" ")
            with self.assertRaises(subprocess.CalledProcessError):
                S["verified"](envelope, encode(public))
            with self.assertRaises(ValueError):
                S["verified"](envelope, encode(bytes(32)))

    def test_comment_change_removal_addition_and_escaped_name(self):
        self.assertEqual(dict(S["signed_files"](M)), {UNIT: HASH, CONF: HASH, ENV: HASH})
        before = dict.fromkeys([UNIT, CONF, ENV], "old")
        after = {UNIT: "comment-only", ENV: "new", "deploy/product/`\n@x.socket": "added"}
        text = S["report"](M, before, after, {"old": HASH})
        self.assertIn("modified `os/" + UNIT, text)
        self.assertIn("removed `os/" + CONF, text)
        self.assertIn("modified `os/" + ENV, text)
        self.assertIn("added `os/deploy/product/%60%0A@x.socket", text)
        self.assertNotIn("modified", S["report"](M, before, before, {"old": HASH}))
        with self.assertRaises(ValueError):
            S["report"](M, before, after, {"old": "different"})

    def test_store_file_and_reset_plan(self):
        store = "/var/lib/lampOS/skills/store-key.pub"
        manifest = dict(M, settings=[dict(path=store, sha256=HASH)], reset_plan=dict(sha256=HASH))
        self.assertEqual(set(dict(S["signed_files"](manifest))),
                         {UNIT, S["RESET"], "deploy/product/settings" + store})


if __name__ == "__main__":
    unittest.main()
