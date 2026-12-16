"""Offline tests with a disposable signing identity."""
import base64
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import os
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

    def test_no_pr_or_environment_trust_source(self):
        self.assertEqual(S["TRUST_FILE"], Path(__file__).resolve().parents[2] / "os/crates/update/stable-update.pub")
        workflow = Path(__file__).parents[1] / "workflows/stable-install.yml"
        if workflow.exists():
            text = workflow.read_text()
            self.assertIn("ref: ${{ github.event.repository.default_branch }}", text)
            self.assertNotIn("LAMPOS_UPDATE_PUBLIC_KEY", text)
            self.assertNotIn("environment:", text)

    def test_pinned_provisioning_identity(self):
        key = base64.b64decode(S["TRUST_FILE"].read_bytes().strip(), validate=True)
        self.assertEqual(len(key), 32)
        self.assertEqual(hashlib.sha256(key).hexdigest()[:16], "54213f8d3aa2f241")

    @unittest.skipUnless(os.environ.get("CHECK_RELEASES") == "1", "explicit network check")
    def test_signed_releases(self):
        public = S["TRUST_FILE"].read_bytes()
        for sequence, commit in ((21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261"),
                                 (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d")):
            envelope = json.loads(S["run"]("gh", "release", "download", f"lampos-lamp-voice-{sequence}",
                                           "-R", "autonomous-ai/physical-ai", "-p", "lampos-manifest.json",
                                           "-O", "-"))
            manifest = S["verified"](envelope, public)
            self.assertEqual((manifest["sequence"], manifest["commit"]), (sequence, commit))
            envelope["manifest"] = base64.b64encode(base64.b64decode(envelope["manifest"]) + b" ")
            with self.assertRaises(subprocess.CalledProcessError):
                S["verified"](envelope, public)
            with self.assertRaises(ValueError):
                S["verified"](envelope, base64.b64encode(bytes(32)))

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

    def test_tmpfiles_source_follows_the_signed_tree(self):
        renamed = "deploy/product/pai.conf"
        for dest in ("/etc/tmpfiles.d/lampos.conf", "/etc/tmpfiles.d/pai.conf"):
            manifest = dict(M, settings=[dict(path=dest, sha256=HASH)])
            before = {UNIT: "unit", renamed: "source"}
            after = {UNIT: "unit", CONF: "other"}
            text = S["report"](manifest, before, after, {"unit": HASH, "source": HASH})
            self.assertIn("removed `os/" + renamed, text)
            with self.assertRaises(ValueError):
                S["report"](manifest, before, after, {"unit": HASH, "source": "wrong"})
        both = {CONF: "old", renamed: "new"}
        self.assertIn(CONF, dict(S["signed_files"](M, both)))

    def test_renamed_store_destination_uses_the_original_source(self):
        dest = "/var/lib/pai/skills/store-key.pub"
        source = "deploy/product/settings/var/lib/lampOS/skills/store-key.pub"
        manifest = dict(M, settings=[dict(path=dest, sha256=HASH)])
        before = {UNIT: "unit", source: "key"}
        after = {UNIT: "unit", "deploy/product/settings" + dest: "key"}
        self.assertEqual(dict(S["signed_files"](manifest, before)), {UNIT: HASH, source: HASH})
        digests = {"unit": HASH, "key": HASH}
        text = S["report"](manifest, before, after, digests)
        self.assertIn("removed `os/" + source, text)
        with self.assertRaisesRegex(ValueError, "store-key"):
            S["report"](manifest, before, before, dict(digests, key="wrong"))
        with self.assertRaisesRegex(ValueError, "store-key"):
            S["report"](manifest, after, before, digests)

    def test_store_file_and_reset_plan(self):
        store = "/var/lib/lampOS/skills/store-key.pub"
        manifest = dict(M, settings=[dict(path=store, sha256=HASH)], reset_plan=dict(sha256=HASH))
        self.assertEqual(set(dict(S["signed_files"](manifest))),
                         {UNIT, S["RESET"], "deploy/product/settings" + store})


if __name__ == "__main__":
    unittest.main()
