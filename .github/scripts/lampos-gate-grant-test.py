"""Exercise the dispatcher without GitHub, persistent keys or a real release."""
import base64
import hashlib
import importlib.util
import json
import os
import runpy
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("publisher", Path(__file__).with_name("lampos-gate-grant.py"))
P = importlib.util.module_from_spec(spec)
spec.loader.exec_module(P)


def keypair():
    der = subprocess.check_output(["openssl", "genpkey", "-algorithm", "Ed25519", "-outform", "DER"])
    public = subprocess.check_output(["openssl", "pkey", "-inform", "DER", "-pubout",
                                      "-outform", "DER"], input=der)[-32:]
    return base64.b64encode(der).decode(), public


class Gate(unittest.TestCase):
    def setUp(self):
        self.key, self.public = keypair()
        self.tag = "lampos-lamp-voice-90001"
        self.commit = "a" * 40
        self.manifest = dict(channel="lamp-voice", sequence=90001, commit=self.commit,
                             files_url=f"https://github.com/{P.REPO}/releases/download/{self.tag}/",
                             min_updater=17, rollout_bps=1000, files=[{"name": "lamp-update"}],
                             units=[{}], settings=[{}])
        self.inputs = dict(sequence="90001", build_run="42", expires_at="1100",
                           gate_ids=P.R["gate_id"]("lamp-1234"))
        self.build = dict(path=".github/workflows/lampos-arm64.yml", head_branch="main",
                          event="push", run_number=90001, head_sha=self.commit, conclusion="success")
        self.release = dict(tag_name=self.tag, target_commitish=self.commit, draft=False,
                            prerelease=True, assets=[])
        self.routes = {"actions/runs/42": self.build, f"releases/tags/{self.tag}": self.release,
                       f"commits/{self.tag}": dict(sha=self.commit),
                       "actions/runs/7": dict(created_at="1970-01-01T00:15:00Z")}
        self.uploads = []
        self.seal()

    def seal(self):
        raw = json.dumps(self.manifest).encode()
        self.envelope = P.R["encoded"](dict(format="lampos-update/1",
            key=hashlib.sha256(self.public).hexdigest()[:16], manifest=base64.b64encode(raw).decode(),
            signature=base64.b64encode(P.sign(self.key, self.public, raw)).decode()))
        self.inputs["digest"] = hashlib.sha256(self.envelope).hexdigest()

    def github(self, *args):
        self.assertNotIn("LAMPOS_UPDATE_KEY", os.environ)
        if args[0] == "api":
            return json.dumps(self.routes[args[1].removeprefix(f"repos/{P.REPO}/")]).encode()
        self.assertEqual(args[0], "release")
        self.assertEqual(args[2], self.tag)
        if args[1] == "upload":
            self.assertEqual(args[4:], ("--repo", P.REPO))
            self.assertEqual(Path(args[3]).name, "lampos-rollout.json")
            self.uploads.append(Path(args[3]).read_bytes())
        else:
            self.assertEqual(args[1], "download")
            return self.envelope if args[6] == P.MANIFEST else self.uploads[0]

    def dispatch(self, mode="publish", **changes):
        env = dict(GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REPOSITORY=P.REPO,
                   GITHUB_REF="refs/heads/main", GITHUB_RUN_ATTEMPT="1", GITHUB_RUN_ID="7",
                   LAMPOS_UPDATE_PUBLISH="on", LAMPOS_UPDATE_KEY=self.key)
        env.update(changes)
        with tempfile.TemporaryDirectory() as tmp:
            event = Path(tmp, "event")
            event.write_text(json.dumps({"inputs": self.inputs}))
            env["GITHUB_EVENT_PATH"] = str(event)
            trust = Path(tmp, "key.pub")
            trust.write_bytes(base64.b64encode(self.public))
            with patch.dict(P.S, TRUST_FILE=trust), patch.dict(os.environ, env), \
                    patch.object(P, "gh", self.github), patch.object(P.time, "time", return_value=1000), \
                    patch("builtins.print"):
                P.main(mode)

    def bench(self, root):
        build = root / "build"
        build.mkdir()
        binary = b"synthetic updater"
        (build / "lamp-update").write_bytes(binary)
        info = dict(size=len(binary), sha256=hashlib.sha256(binary).hexdigest())
        self.manifest.update(schema=1, files_url="file:///opt/pai-bench/build/",
                             files=[dict(name="lamp-update", **info), dict(name="pai-voice", **info)],
                             units=[dict(lamp="product", unit="pai-voice.service", **info)],
                             settings=[dict(path="/etc/pai/records.json", text="{}", mode="0644",
                                            sha256=hashlib.sha256(b"{}").hexdigest())])
        self.seal()
        (build / P.MANIFEST).write_bytes(self.envelope)
        (root / "key.pub").write_bytes(base64.b64encode(self.public))
        (root / "key").write_text(self.key)
        return dict(build=build, public_file=root / "key.pub", key_file=root / "key",
                    sequence=90001, commit=self.commit, digest=self.inputs["digest"], lamp="lamp-1234")

    def test_offline_bench_grant(self):
        bench = runpy.run_path(str(P.HERE / "lampos-gate-grant-bench.py"))
        with tempfile.TemporaryDirectory() as tmp:
            args = self.bench(Path(tmp))
            with patch.dict(bench["P"]["signed_grant"].__globals__, gh=self.fail):
                receipt = bench["issue"](**args)
            signed = (args["build"] / P.ASSET).read_bytes()
            self.assertEqual(receipt["grant_sha256"], hashlib.sha256(signed).hexdigest())
            grant = json.loads(base64.b64decode(json.loads(signed)["authorization"]))
            self.assertEqual(grant["gate_ids"], [P.R["gate_id"]("lamp-1234")])
            self.assertEqual(grant["github_envelope_sha256"], args["digest"])
            self.assertEqual(grant["cdn_envelope_sha256"], args["digest"])
            self.assertEqual(grant["audience"], "gate")
            self.assertEqual(grant["share_bps"], 10000)
            self.assertEqual(grant["expires_at"] - grant["not_before"], 21600)
            with self.assertRaisesRegex(ValueError, "already present"):
                bench["issue"](**args)

    def test_bench_refuses_before_signing(self):
        bench = runpy.run_path(str(P.HERE / "lampos-gate-grant-bench.py"))
        with tempfile.TemporaryDirectory() as tmp, patch.dict(bench["P"], signed_grant=self.fail):
            args = self.bench(Path(tmp))
            for change in (dict(sequence=21525), dict(commit="c"*40), dict(digest="0"*64),
                           dict(lamp="m3-trusted-test"), dict(public_file=P.S["TRUST_FILE"]),
                           dict(key_file=args["build"] / "lamp-update")):
                with self.assertRaises(ValueError):
                    bench["issue"](**dict(args, **change))
            with patch.dict(os.environ, LAMPOS_UPDATE_KEY="forbidden"), self.assertRaises(ValueError):
                bench["issue"](**args)
            args["key_file"].write_text(keypair()[0])
            with self.assertRaisesRegex(ValueError, "wrong bench private key"):
                bench["issue"](**args)
            (args["build"] / "lamp-update").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "wrong staged updater"):
                bench["issue"](**args)
            self.assertFalse((args["build"] / P.ASSET).exists())

    def test_one_pinned_asset_only(self):
        self.dispatch("preview")
        self.assertFalse(self.uploads)
        self.dispatch()
        self.assertEqual(len(self.uploads), 1)
        grant = json.loads(self.uploads[0])
        fields = json.loads(base64.b64decode(grant["authorization"]))
        self.assertEqual(fields, dict(channel="lamp-voice", sequence=90001, share_bps=10000,
            audience="gate", revision=1, gate_ids=[self.inputs["gate_ids"]], not_before=900,
            expires_at=1100, github_envelope_sha256=self.inputs["digest"],
            cdn_envelope_sha256=self.inputs["digest"]))
        self.assertNotIn(P.R["gate_id"]("lamp-abcd"), fields["gate_ids"])
        self.assertEqual(self.uploads[0], P.R["grant"](self.public,
            lambda b: P.sign(self.key, self.public, b), **fields))

    def test_ring_v2_key_and_failed_readback(self):
        seed = base64.b64decode(self.key)[-32:]
        v2 = bytes.fromhex("3051020101300506032b657004220420") + seed + bytes.fromhex("812100") + self.public
        self.key = base64.b64encode(v2).decode()
        with patch.object(P, "download", side_effect=[self.envelope, b"different"]):
            with self.assertRaisesRegex(ValueError, "uploaded grant differs"):
                self.dispatch()
        self.assertEqual(len(self.uploads), 1)

    def test_only_manual_dispatch_can_use_the_existing_publish_environment(self):
        workflow = (P.HERE.parent / "workflows/lampos-gate-grant.yml").read_text()
        check, publish = workflow.split("\n  publish:\n")
        self.assertIn("needs: check", publish)
        self.assertEqual(workflow.count("environment:"), 1)
        self.assertIn("environment: lampos-update-publish", publish)
        self.assertNotIn("secrets.", check)
        self.assertNotIn("contents: write", check)
        self.assertEqual(publish.count("secrets.LAMPOS_UPDATE_KEY"), 1)
        for guard in ("github.event_name == 'workflow_dispatch'", "github.run_attempt == 1",
                      "github.ref == 'refs/heads/main'", "github.repository_id == '1259624583'",
                      "github.repository_owner_id == '98006261'", "github.event.repository.default_branch"):
            self.assertIn(guard, publish)

    def test_closed_build_bad_hash_expiry_and_invalid_lists(self):
        for change in (dict(sequence="21525"), dict(digest="0"*64), dict(expires_at="1000"),
                       dict(expires_at="22501"), dict(gate_ids=""), dict(gate_ids="lamp-1234"),
                       dict(gate_ids=",".join([self.inputs["gate_ids"]]*2))):
            with patch.dict(self.inputs, change), self.assertRaises(ValueError):
                self.dispatch()
        self.assertFalse(self.uploads)

    def test_bad_context_or_existing_grant(self):
        for change in (dict(GITHUB_RUN_ATTEMPT="2"), dict(GITHUB_REF="refs/heads/dev"),
                       dict(GITHUB_EVENT_NAME="pull_request"), dict(LAMPOS_UPDATE_PUBLISH="off")):
            with self.assertRaises(ValueError):
                self.dispatch(**change)
        for obj, change in ((self.build, dict(conclusion="failure")), (self.build, dict(event="pull_request")),
                            (self.release, dict(assets=[dict(name=P.ASSET)])),
                            (self.release, dict(target_commitish="e"*40))):
            with patch.dict(obj, change), self.assertRaises(ValueError):
                self.dispatch()
        self.assertFalse(self.uploads)

    def test_signed_wrong_policy_and_mismatched_key(self):
        for change in (dict(sequence=21525), dict(channel="stable"), dict(files=[]),
                       dict(files_url="https://example.org/"), dict(min_updater=16), dict(rollout_bps=10000)):
            with patch.dict(self.manifest, change), self.assertRaises(ValueError):
                self.seal()
                self.dispatch()
        self.seal()
        with self.assertRaises(subprocess.CalledProcessError):
            self.dispatch(LAMPOS_UPDATE_KEY=keypair()[0])
        self.assertFalse(self.uploads)


if __name__ == "__main__":
    unittest.main()
