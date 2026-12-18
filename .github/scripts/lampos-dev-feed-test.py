"""Exercise the development lamps' feed grant without GitHub or persistent keys."""
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("feed", Path(__file__).with_name("lampos-dev-feed.py"))
F = importlib.util.module_from_spec(spec)
spec.loader.exec_module(F)
G = F.G


def keypair():
    der = subprocess.check_output(["openssl", "genpkey", "-algorithm", "Ed25519", "-outform", "DER"])
    public = subprocess.check_output(["openssl", "pkey", "-inform", "DER", "-pubout",
                                      "-outform", "DER"], input=der)[-32:]
    return base64.b64encode(der).decode(), public


class Feed(unittest.TestCase):
    def setUp(self):
        self.key, self.public = keypair()
        self.now = 100000
        self.lamps = "lamp-dbda,lamp-361f"
        self.releases = {F.HEAD: dict(tag_name=F.HEAD, assets=[])}
        self.next_id = 100
        self.runs = {}
        self.deleted = []
        self.build(90001)

    def build(self, seq, published=True):
        """A signed main build: its pinned release and the rolling head both serve its manifest."""
        tag, commit = f"lampos-lamp-voice-{seq}", f"{seq:040x}"
        raw = json.dumps(dict(channel="lamp-voice", sequence=seq, commit=commit,
                              files_url=f"https://github.com/{F.REPO}/releases/download/{tag}/",
                              min_updater=17, rollout_bps=1000, files=[{"name": "lamp-update"}],
                              units=[{}], settings=[{}])).encode()
        self.envelope = F.R["encoded"](dict(format="lampos-update/1",
            key=hashlib.sha256(self.public).hexdigest()[:16], manifest=base64.b64encode(raw).decode(),
            signature=base64.b64encode(G["sign"](self.key, self.public, raw)).decode()))
        self.seq, self.commit = seq, commit
        self.releases[tag] = dict(tag_name=tag, target_commitish=commit, draft=False, prerelease=True,
                                  assets=[dict(name=F.MANIFEST, id=self.ident(), body=self.envelope)])
        head = self.releases[F.HEAD]["assets"]
        head[:] = [a for a in head if a["name"] != F.MANIFEST]
        head.append(dict(name=F.MANIFEST, id=self.ident(), body=self.envelope))
        self.runs[commit] = dict(id=seq * 10, path=".github/workflows/lampos-arm64.yml", event="push",
                                 head_branch="main", head_sha=commit, run_number=seq,
                                 status="completed", conclusion="success" if published else "failure",
                                 jobs=[dict(name=G["PUBLISH"], status="completed",
                                            conclusion="success" if published else "failure")])

    def ident(self):
        self.next_id += 1
        return self.next_id

    def github(self, *args):
        self.assertNotIn("LAMPOS_UPDATE_KEY", os.environ)
        head = self.releases[F.HEAD]["assets"]
        if args[:3] == ("api", "-X", "PATCH"):
            if getattr(self, "cut", None) == 0:
                raise RuntimeError("cut")
            if getattr(self, "cut", None):
                self.cut -= 1
            asset = int(args[3].rsplit("/", 1)[1])
            name = args[5].removeprefix("name=")
            self.assertNotIn(name, [a["name"] for a in head])
            next(a for a in head if a["id"] == asset)["name"] = name
            return b"{}"
        if args[:3] == ("api", "-X", "DELETE"):
            asset = int(args[3].rsplit("/", 1)[1])
            gone = next(a for a in head if a["id"] == asset)
            self.assertNotIn(gone["name"], (F.ASSET, F.MANIFEST))
            head.remove(gone)
            self.deleted.append(gone["name"])
            return b""
        if args[0] == "api":
            path = args[1].removeprefix(f"repos/{F.REPO}/")
            if path.startswith("releases/tags/"):
                release = self.releases[path.removeprefix("releases/tags/")]
                value = dict(release, assets=[dict(name=a["name"], id=a["id"]) for a in release["assets"]])
            elif path.startswith("commits/"):
                value = dict(sha=self.releases[path.removeprefix("commits/")]["target_commitish"])
            elif path.startswith("actions/runs/") and path.endswith("/jobs?per_page=100"):
                run_id = int(path.split("/")[2])
                value = dict(jobs=next(r["jobs"] for r in self.runs.values() if r["id"] == run_id))
            elif path.startswith("actions/workflows/lampos-arm64.yml/runs?"):
                sha = path.split("head_sha=")[1].split("&")[0]
                value = dict(workflow_runs=[self.runs[sha]] if sha in self.runs else [])
            else:
                self.fail(path)
            return json.dumps(value).encode()
        if args[1] == "upload":
            self.assertEqual(args[4:], ("--repo", F.REPO))
        else:
            self.assertEqual(args[1], "download")
            self.assertEqual(args[3:6], ("--repo", F.REPO, "--pattern"))
        assets = self.releases[args[2]]["assets"]
        if args[1] == "upload":
            self.assertEqual(args[2], F.HEAD, "only the rolling release is written")
            name = Path(args[3]).name
            self.assertNotIn(name, [a["name"] for a in assets], "never --clobber")
            assets.append(dict(name=name, id=self.ident(), body=Path(args[3]).read_bytes()))
            return b""
        return next(a["body"] for a in assets if a["name"] == args[6])

    def run_feed(self, mode="publish", **changes):
        env = dict(GITHUB_EVENT_NAME="schedule", GITHUB_REPOSITORY=F.REPO, GITHUB_REF="refs/heads/main",
                   LAMPOS_UPDATE_PUBLISH="on", LAMPOS_UPDATE_KEY=self.key, LAMPOS_DEV_LAMPS=self.lamps)
        env.update(changes)
        with tempfile.TemporaryDirectory() as tmp:
            trust = Path(tmp, "key.pub")
            trust.write_bytes(base64.b64encode(self.public))
            with patch.dict(F.S, TRUST_FILE=trust), patch.dict(os.environ, env, clear=False), \
                    patch.dict(F.G["published"].__globals__, gh=self.github), \
                    patch.dict(F.G, gh=self.github), patch.object(F, "gh", self.github), \
                    patch.object(F.time, "time", return_value=self.now), patch("builtins.print"):
                F.main(mode)

    def live(self):
        body = next(a["body"] for a in self.releases[F.HEAD]["assets"] if a["name"] == F.ASSET)
        return G["verified_grant"](body, base64.b64encode(self.public))

    def names(self):
        return sorted(a["name"] for a in self.releases[F.HEAD]["assets"])

    def test_a_signed_build_is_granted_to_the_named_lamps_on_the_rolling_release_only(self):
        self.run_feed()
        grant = self.live()
        self.assertEqual(grant["sequence"], 90001)
        self.assertEqual(grant["github_envelope_sha256"], hashlib.sha256(self.envelope).hexdigest())
        self.assertEqual(grant["cdn_envelope_sha256"], grant["github_envelope_sha256"])
        self.assertEqual(sorted(grant["gate_ids"]), sorted(F.R["gate_id"](h) for h in ("lamp-dbda", "lamp-361f")))
        self.assertEqual((grant["audience"], grant["share_bps"], grant["revision"]), ("gate", 10000, 1))
        self.assertEqual((grant["not_before"], grant["expires_at"]), (self.now, self.now + F.WINDOW))
        self.assertEqual(self.names(), [F.MANIFEST, F.ASSET])
        self.assertEqual([a["name"] for a in self.releases["lampos-lamp-voice-90001"]["assets"]], [F.MANIFEST])

    def test_the_next_build_replaces_the_grant_and_keeps_the_last_few(self):
        for seq in range(90001, 90008):
            self.build(seq)
            self.run_feed()
            self.assertEqual(self.live()["sequence"], seq)
            self.assertEqual(self.live()["revision"], 1)
        kept = [n for n in self.names() if n.startswith("lampos-rollout-")]
        self.assertEqual(kept, [f"lampos-rollout-{s}-r1.json" for s in range(90003, 90007)])
        self.assertEqual(self.deleted, ["lampos-rollout-90001-r1.json", "lampos-rollout-90002-r1.json"])

    def test_renewed_only_when_little_is_left_and_only_widened(self):
        self.run_feed()
        self.now += F.WINDOW - F.RENEW - 1
        self.run_feed()
        self.assertEqual(self.live()["revision"], 1)
        self.now += 2
        self.run_feed()
        self.assertEqual((self.live()["revision"], self.live()["not_before"]), (2, self.now))
        self.lamps += ",lamp-52e6"
        self.run_feed()
        self.assertEqual((self.live()["revision"], len(self.live()["gate_ids"])), (3, 3))
        self.lamps = "lamp-dbda"
        with self.assertRaisesRegex(ValueError, "keeps every lamp"):
            self.run_feed()
        self.assertEqual(self.live()["revision"], 3)

    def test_a_run_cut_after_its_upload_or_between_its_renames_is_finished_by_the_next(self):
        self.run_feed()
        self.now += F.WINDOW - F.RENEW + 1
        for cut in (0, 1):
            self.cut = cut
            with self.assertRaisesRegex(RuntimeError, "cut"):
                self.run_feed()
            self.cut = None
            self.assertEqual(F.ASSET in self.names(), cut == 0)
            self.run_feed()
            self.assertIn(F.ASSET, self.names())
            self.now += F.WINDOW - F.RENEW + 1
        # Cut after the upload: revision 2 deleted and uploaded again. Cut between
        # the renames: the uploaded revision 3 never went live, so 4 does, and the
        # revision only goes up.
        self.assertEqual(self.live()["revision"], 4)
        self.assertEqual(self.deleted, ["lampos-rollout-90001-r2.json"])
        self.assertEqual([n for n in self.names() if n.startswith("lampos-rollout-")],
                         [f"lampos-rollout-90001-r{n}.json" for n in (1, 2, 3)])

    def test_refused_before_signing(self):
        self.build(90002, published=False)
        with self.assertRaisesRegex(ValueError, "not a successful main ARM64 push"):
            self.run_feed()
        self.build(90003)
        self.releases["lampos-lamp-voice-90003"]["assets"][0]["body"] = self.releases["lampos-lamp-voice-90002"]["assets"][0]["body"]
        with self.assertRaisesRegex(ValueError, "not its pinned build"):
            self.run_feed()
        self.build(21500)
        with self.assertRaisesRegex(ValueError, "21525 and earlier"):
            self.run_feed()
        self.build(90004)
        for changes, why in ((dict(GITHUB_REF="refs/heads/lamp-voice"), "wrong context"),
                             (dict(GITHUB_EVENT_NAME="pull_request"), "wrong context"),
                             (dict(LAMPOS_UPDATE_PUBLISH="off"), "signing disabled"),
                             (dict(LAMPOS_DEV_LAMPS="lamp-DBDA"), "invalid gate hostname")):
            with self.assertRaisesRegex(ValueError, why):
                self.run_feed(**changes)
        self.assertNotIn(F.ASSET, self.names())
        self.run_feed(LAMPOS_DEV_LAMPS=" ")
        self.run_feed(mode="preview")
        self.assertNotIn(F.ASSET, self.names())

    def test_a_grant_for_a_newer_build_is_never_replaced_by_an_older_head(self):
        self.build(90005)
        self.run_feed()
        self.build(90004)
        with self.assertRaisesRegex(ValueError, "newer build"):
            self.run_feed()
        self.assertEqual(self.live()["sequence"], 90005)

    def test_only_main_pushes_and_the_schedule_on_main_use_the_publish_environment(self):
        workflows = F.HERE.parent / "workflows"
        own = (workflows / "lampos-dev-feed.yml").read_text()
        check, publish = own.split("\n  publish:\n")
        self.assertNotIn("secrets.", check)
        self.assertNotIn("contents: write", check)
        self.assertEqual(own.count("environment:"), 1)
        arm64 = (workflows / "lampos-arm64.yml").read_text()
        job = arm64.split("\n  dev-feed:\n")[1].split("\n  promote-stable:\n")[0]
        self.assertIn("needs: publish", job)
        self.assertIn("needs.publish.result == 'success'", job)
        self.assertIn("github.event_name == 'push'", job)
        self.assertIn("lampos-dev-feed.py publish", job)
        for text in (publish, job):
            self.assertIn("environment: lampos-update-publish", text)
            self.assertEqual(text.count("secrets."), 1)
            self.assertEqual(text.count("secrets.LAMPOS_UPDATE_KEY"), 1)
            self.assertIn("group: lampos-dev-feed", text)
            self.assertIn("vars.LAMPOS_DEV_LAMPS != ''", text)
            for guard in ("github.event.repository.default_branch", "github.repository_id == '1259624583'",
                          "github.repository_owner_id == '98006261'", "vars.LAMPOS_UPDATE_PUBLISH == 'on'"):
                self.assertIn(guard, text)
        for guard in ("github.event_name != 'pull_request'", "github.run_attempt == 1",
                      "github.ref == 'refs/heads/main'"):
            self.assertIn(guard, publish)


if __name__ == "__main__":
    unittest.main()
