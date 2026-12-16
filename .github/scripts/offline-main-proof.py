"""Exercise the actual offline publisher against a pinned Linux ARM64 export."""
import base64
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys

os.umask(0o077)
repo = "autonomous-ai/physical-ai"
os.environ["GITHUB_REPOSITORY"] = repo
os.environ["GITHUB_REF"] = "refs/heads/main"
scripts = Path.cwd() / ".github/scripts"
export = Path(sys.argv[1]).resolve()
sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
if sha != "acef521befd30d30d7cd48b7165ad468eb0ecae7" or not __debug__:
    sys.exit("Run on the pinned source checkout with assertions enabled")
subprocess.run(["git", "diff", "--quiet", "HEAD", "--"], check=True)
proof = runpy.run_path(str(scripts / "lampos-publish-proof.py"))
files, retained = proof["check"](export, proof["metadata"]())
mirror = runpy.run_path(str(scripts / "lampos-mirror.py"))
cli = runpy.run_path(str(scripts / "lampos-publish-cli-test.py"))
T, P, Test = cli["T"], cli["P"], cli["CliTests"]
T.SHA, T.TREE = sha, (export / "TREE").read_text().strip()
Test.setUp.__globals__["UPDATER"] = export / "lamp-update"
case = Test()
try:
    Test.setUpClass()
    case.setUp()
    # Replace the tiny fixture with the complete, verified mode-stripped download.
    shutil.rmtree(case.artifact)
    shutil.copytree(export, case.artifact)
    for f in case.artifact.iterdir():
        f.chmod(0o600)
    case.env.update(GITHUB_REF="refs/heads/main", GITHUB_SHA=sha, GITHUB_RUN_NUMBER="21436")
    assert P.REPO == repo
    previous = case.signed_head({"sequence": 21434})
    case.install_head(previous)
    original = P.tree_info(case.artifact)
    result = case.publish()
    tag = "lampos-lamp-voice-21436"
    assert result["published"] == tag and result["commit"] == sha
    assets = case.fake.release_map[tag]["assets"]
    excluded = set(files) - set(retained) - {"TREE", "SHA256SUMS"}
    T.assert_release_subset(case, case.artifact, assets, set(retained), excluded)
    assert P.tree_info(case.artifact) == original
    assert case.fake.canonical() == assets[P.ENVELOPE]["data"]
    assert previous in [a["data"] for a in case.fake.release_map[P.HEAD]["assets"].values()]
    raw = assets["manifest.json"]["data"]
    assert base64.b64decode(json.loads(case.fake.canonical())["manifest"]) == raw
    m = json.loads(raw)
    assert m["files_url"] == f"https://github.com/{repo}/releases/download/{tag}/"
    assert m["min_updater"] == 17 and m["rollout_bps"] == 1000
    assert m["channel"] == "lamp-voice" and m["commit"] == sha
    rewritten, moved = mirror["rewrite_manifest"](raw, 21436)
    assert mirror["without_urls"](rewritten) == mirror["without_urls"](raw)
    assert set(mirror["expected_files"](m)) <= assets.keys()
    mirror["expected_models"](m, moved)
    print(json.dumps(dict(sha=sha, tree=T.TREE, tag=tag, head=P.HEAD, assets=len(assets),
                          retained=len(retained), excluded=len(excluded), units=len(m["units"]),
                          models=len(m["models"]), cdn=json.loads(rewritten)["files_url"],
                          commands=[call[1] for call in case.fake.updater_calls])))
finally:
    case.doCleanups()
    Test.doClassCleanups()
