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
                          event="push", run_number=90001, head_sha=self.commit, status="completed",
                          conclusion="success")
        self.release = dict(tag_name=self.tag, target_commitish=self.commit, draft=False,
                            prerelease=True, assets=[])
        self.routes = {"actions/runs/42": self.build, f"releases/tags/{self.tag}": self.release,
                       f"commits/{self.tag}": dict(sha=self.commit),
                       "actions/runs/7": dict(created_at="1970-01-01T00:15:00Z"),
                       # Read only for a run that is not a plain success.
                       "actions/runs/42/jobs?per_page=100": dict(jobs=[dict(
                           name=P.PUBLISH, status="completed", conclusion="failure")])}
        self.uploads = []
        self.renames = []
        self.now = 1000
        self.seal()

    def seal(self):
        raw = json.dumps(self.manifest).encode()
        self.envelope = P.R["encoded"](dict(format="lampos-update/1",
            key=hashlib.sha256(self.public).hexdigest()[:16], manifest=base64.b64encode(raw).decode(),
            signature=base64.b64encode(P.sign(self.key, self.public, raw)).decode()))
        self.inputs["digest"] = hashlib.sha256(self.envelope).hexdigest()

    def github(self, *args):
        self.assertNotIn("LAMPOS_UPDATE_KEY", os.environ)
        assets = self.release["assets"]
        if args[:3] == ("api", "-X", "PATCH"):
            asset = int(args[3].rsplit("/", 1)[1])
            self.assertEqual(args[4], "-f")
            name = args[5].removeprefix("name=")
            self.assertNotIn(name, [a["name"] for a in assets])
            next(a for a in assets if a["id"] == asset)["name"] = name
            self.renames.append(name)
            return b"{}"
        if args[0] == "api":
            route = self.routes[args[1].removeprefix(f"repos/{P.REPO}/")]
            if route is self.release:
                route = dict(route, assets=[dict(name=a["name"], id=a["id"]) for a in assets])
            return json.dumps(route).encode()
        self.assertEqual(args[0], "release")
        self.assertEqual(args[2], self.tag)
        if args[1] == "upload":
            self.assertEqual(args[4:], ("--repo", P.REPO))
            name = Path(args[3]).name
            self.assertNotIn(name, [a["name"] for a in assets], "never --clobber")
            self.uploads.append(Path(args[3]).read_bytes())
            assets.append(dict(name=name, id=100 + len(assets), body=self.uploads[-1]))
        else:
            self.assertEqual(args[1], "download")
            if args[6] == P.MANIFEST:
                return self.envelope
            return next(a["body"] for a in assets if a["name"] == args[6])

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
                    patch.object(P, "gh", self.github), patch.object(P.time, "time", return_value=self.now), \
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
                            (self.release, dict(assets=[dict(name=P.ASSET, id=1, body=b"not a grant")])),
                            (self.release, dict(target_commitish="e"*40))):
            with patch.dict(obj, change), self.assertRaises(ValueError):
                self.dispatch()
        self.assertFalse(self.uploads)

    def test_a_later_grant_keeps_every_lamp_and_takes_the_next_revision(self):
        first = self.inputs["gate_ids"]
        self.dispatch()
        live = self.uploads[0]
        more = ",".join([first, P.R["gate_id"]("lamp-0c89"), P.R["gate_id"]("lamp-361f")])
        # Refused before signing: the same list, a list that drops the live lamp, another build.
        for gate_ids in (first, P.R["gate_id"]("lamp-0c89"),
                         ",".join([P.R["gate_id"]("lamp-0c89"), P.R["gate_id"]("lamp-361f")])):
            with patch.dict(self.inputs, gate_ids=gate_ids), self.assertRaisesRegex(ValueError, "keeps every lamp"):
                self.dispatch()
        self.assertEqual(len(self.uploads), 1)
        with patch.dict(self.inputs, gate_ids=more):
            self.dispatch("preview")
            self.assertEqual(len(self.uploads), 1)
            self.dispatch()
        self.assertEqual(len(self.uploads), 2)
        fields = json.loads(base64.b64decode(json.loads(self.uploads[1])["authorization"]))
        self.assertEqual(fields["revision"], 2)
        self.assertEqual(fields["gate_ids"], more.split(","))
        # The live grant is renamed aside, kept; the new one takes the name lamps read.
        names = {a["name"]: a["body"] for a in self.release["assets"]}
        self.assertEqual(names, {"lampos-rollout-r1.json": live, P.ASSET: self.uploads[1]})
        self.assertEqual(self.renames, ["lampos-rollout-r1.json", P.ASSET])
        # A third widens again, revision 3; the second goes aside as r2.
        third = more + "," + P.R["gate_id"]("lamp-52e6")
        with patch.dict(self.inputs, gate_ids=third):
            self.dispatch()
        self.assertEqual(json.loads(base64.b64decode(json.loads(self.uploads[2])["authorization"]))["revision"], 3)
        self.assertEqual(sorted(a["name"] for a in self.release["assets"]),
                         ["lampos-rollout-r1.json", "lampos-rollout-r2.json", P.ASSET])

    def test_an_expired_grant_is_renewed_for_the_same_lamps_only(self):
        self.dispatch()
        first = self.inputs["gate_ids"]
        # Still live at 1000 (expires 1100): the same list is refused.
        with self.assertRaisesRegex(ValueError, "renews an expired one"):
            self.dispatch()
        # Expired: a later dispatch renews the same list at revision 2.
        self.routes["actions/runs/7"] = dict(created_at="1970-01-01T00:18:20Z")
        self.now = 1150
        with patch.dict(self.inputs, expires_at="1300"):
            # A list that drops the expired grant's lamp is still refused.
            with patch.dict(self.inputs, gate_ids=P.R["gate_id"]("lamp-0c89")), self.assertRaises(ValueError):
                self.dispatch()
            self.dispatch()
        fields = json.loads(base64.b64decode(json.loads(self.uploads[1])["authorization"]))
        self.assertEqual((fields["revision"], fields["gate_ids"], fields["not_before"], fields["expires_at"]),
                         (2, [first], 1100, 1300))
        self.assertEqual(len(self.uploads), 2)
        self.assertEqual(sorted(a["name"] for a in self.release["assets"]), ["lampos-rollout-r1.json", P.ASSET])

    def test_a_live_grant_for_another_build_or_key_is_never_replaced(self):
        self.dispatch()
        live = json.loads(self.uploads[0])
        more = ",".join([self.inputs["gate_ids"], P.R["gate_id"]("lamp-0c89")])
        other, other_public = keypair()
        # Our key's id, another key's signature.
        forged = P.R["grant"](self.public, lambda b: P.sign(other, other_public, b),
                              **json.loads(base64.b64decode(live["authorization"])))
        fields = json.loads(base64.b64decode(live["authorization"]))
        elsewhere = P.R["grant"](self.public, lambda b: P.sign(self.key, self.public, b),
                                 **dict(fields, github_envelope_sha256="e" * 64, cdn_envelope_sha256="e" * 64))
        for body in (forged, b"{}", elsewhere):
            self.release["assets"][0]["body"] = body
            with patch.dict(self.inputs, gate_ids=more), self.assertRaises((ValueError, subprocess.CalledProcessError, KeyError)):
                self.dispatch()
        self.assertEqual(len(self.uploads), 1)
        self.assertFalse(self.renames)

    def test_a_push_still_renewing_its_cache_counts_once_signed_and_published(self):
        job = lambda name, status="completed", conclusion="success": dict(name=name, status=status, conclusion=conclusion)
        signed = [job("lampOS — reuse the train's tested ARM64 build"), job(P.PUBLISH),
                  job("lampOS — promote a tested release to the stable feed", conclusion="skipped")]
        renewing = job(P.CACHE, "in_progress", None)
        self.build.update(status="in_progress", conclusion=None)
        self.routes["actions/runs/42/jobs?per_page=100"] = dict(jobs=signed + [renewing])
        self.dispatch()
        self.assertEqual(len(self.uploads), 1)
        self.release["assets"].clear()
        self.uploads.clear()
        # The development lamps' feed grant still running, the cache renewal done or skipped.
        for cache in (job(P.CACHE), job(P.CACHE, conclusion="skipped")):
            self.routes["actions/runs/42/jobs?per_page=100"] = dict(jobs=signed + [cache, job(P.FEED, "in_progress", None)])
            self.dispatch()
            self.release["assets"].clear()
        self.uploads.clear()
        # Refused: publish not yet done or failed, another job still running or failed,
        # the renewal failed, no renewal job at all, or a run that completed unsuccessfully.
        for jobs in (signed[:1] + [job(P.PUBLISH, "in_progress", None), renewing],
                     [signed[0], job(P.PUBLISH, conclusion="failure"), renewing],
                     signed + [job("lampOS — build and test on Linux ARM64 (build)", "in_progress", None), renewing],
                     signed + [job("lampOS — mirror the promoted stable release to the CDN", conclusion="failure"), renewing],
                     signed + [job(P.CACHE, conclusion="failure")],
                     signed):
            self.routes["actions/runs/42/jobs?per_page=100"] = dict(jobs=jobs)
            with self.assertRaisesRegex(ValueError, "not a successful main ARM64 push"):
                self.dispatch()
        self.build.update(status="completed", conclusion="failure")
        with self.assertRaisesRegex(ValueError, "not a successful main ARM64 push"):
            self.dispatch()
        self.assertFalse(self.uploads)
        # A completed run whose only failed or cancelled job is the feed grant: published.
        for state in ("failure", "cancelled"):
            self.build.update(status="completed", conclusion=state)
            self.routes["actions/runs/42/jobs?per_page=100"] = dict(
                jobs=signed + [job(P.CACHE), job(P.FEED, conclusion=state)])
            self.dispatch()
            self.release["assets"].clear()
        # ... but not when the cache renewal failed too, or the feed job was all that ran after a failed build.
        for jobs in (signed + [job(P.CACHE, conclusion="failure"), job(P.FEED, conclusion="failure")],
                     [job("lampOS — build and test on Linux ARM64 (build)", conclusion="failure"),
                      job(P.PUBLISH, conclusion="skipped"), job(P.FEED, conclusion="skipped")]):
            self.routes["actions/runs/42/jobs?per_page=100"] = dict(jobs=jobs)
            with self.assertRaisesRegex(ValueError, "not a successful main ARM64 push"):
                self.dispatch()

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
