"""S3 only. Build on the offline signer, run on a disposable kept S1 clone."""
import base64
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path("/opt/pai-bench")
OUT = ROOT / "s3"
URL = OUT.as_uri() + "/"
RECORDS = Path("/var/lib/lampos-update")
UNIT = "lamp-update.service"
UPDATER = Path("/opt/lampOS/update/current/lamp-update")
SKILLS = Path("/var/lib/pai/skills")
PIN = Path("/opt/pai/s3/stop.onnx")
ENV = "lampos-manifest.json"
BUNDLE = "lamp-product-skills"
GRANT = "lampos-rollout.json"
FIRST = 21436
SECOND = 21437
COMMIT = "41c43dc4b3efa72484ea5a9aef96b0a1371677b0"
NAMES = ["s3-east", "s3-west"]


def require(ok, why):
    if not ok:
        raise ValueError(why)


def read(path):
    return json.loads(path.read_bytes())


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(path):
    return sha(path.read_bytes())


def run(*argv):
    return subprocess.check_output(argv, timeout=120).strip()


def unpack(folder):
    envelope = read(folder / ENV)
    return json.loads(base64.b64decode(envelope["manifest"]))


def skills():
    # Disabled copies of the declarative trigger fixture from pai-skills.
    files = []
    for name in NAMES:
        text = f'''enabled = false
version = "1.0.0"
[permissions]
topics = ["air/state"]
speak = true
[ask]
policy = "moment"
[trigger]
topic = "air/state"
field = "pm2_5"
above = 1
[[do]]
say = {{ text = "{name}." }}
'''
        files.append(dict(path=name + "/skill.toml", text=text))
        brief = f"---\nname: {name}\ndescription: Disabled offline update fixture.\n---\n"
        files.append(dict(path=name + "/SKILL.md", text=brief))
    return dict(format="lampos-skills/1", skills=NAMES, files=files)


def build(first, key, lamp, output, signer):
    repo = Path(__file__).resolve().parents[2]
    rollout = runpy.run_path(str(repo / ".github/scripts/lampos-rollout.py"))
    encode = rollout["encoded"]
    gate = rollout["gate_id"](lamp)
    prior = unpack(first)
    require(prior["sequence"] == FIRST and prior["commit"] == COMMIT
            and prior["files_url"] == (ROOT / "build").as_uri() + "/", "wrong S1 release")
    output.mkdir()
    binaries = {f["name"]: f for f in prior["files"]}
    for name in ["lamp-update", "pai-skills"]:
        require(digest(first / name) == binaries[name]["sha256"], "wrong S1 binary " + name)
        shutil.copyfile(first / name, output / name)
    model = (repo / "models/stop/stop.onnx").read_bytes()
    require(sha(model) == "5fe07569e3d7c5adcdf496770deb306701b057ab8adce1d03ce901db3ce72d41",
            "wrong stop model")
    # A distinct ModelProto.metadata_props entry (field 14) forces a cold
    # store fetch without changing the model graph or an active model link.
    model += b"\x72\x0b\x0a\x02s3\x12\x0521437"
    (output / PIN.name).write_bytes(model)
    (output / BUNDLE).write_bytes(encode(skills()))
    files = [dict(name=p.name, size=p.stat().st_size, sha256=digest(p))
             for p in (output / n for n in ("lamp-update", "pai-skills", BUNDLE))]
    manifest = dict(schema=1, channel="lamp-voice", sequence=SECOND, commit=COMMIT,
                    files_url=URL, files=files, units=[], min_updater=17, rollout_bps=1000,
                    models=[dict(path=str(PIN), url=URL + PIN.name, bytes=len(model), sha256=sha(model))])
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        der = scratch / "guest.der"
        raw = key.read_bytes()
        der.write_bytes(base64.b64decode(raw))
        public = base64.b64decode(run(signer, "public-key", "--key-file", key))
        require(sha(public)[:16] == read(first / ENV)["key"], "wrong disposable key")
        msg = scratch / "message"
        msg.write_bytes(encode(manifest))
        run(signer, "sign", "--key-file", key, "--manifest", msg, "--out", output / ENV)

        def sign(data):
            msg.write_bytes(data)
            sig = scratch / "signature"
            run("openssl", "pkeyutl", "-sign", "-rawin", "-inkey", der, "-keyform", "DER",
                "-in", msg, "-out", sig)
            return sig.read_bytes()

        now = int(time.time())
        h = digest(output / ENV)
        grant = rollout["grant"](public, sign, channel="lamp-voice", sequence=SECOND,
                                 github_envelope_sha256=h, cdn_envelope_sha256=h,
                                 audience="gate", gate_ids=[gate], revision=1, share_bps=10000,
                                 not_before=now-300, expires_at=now+21600)
        (output / GRANT).write_bytes(grant)
    print(json.dumps(dict(first=digest(first / ENV), second=h, grant=sha(grant), model=sha(model))))


def props(name):
    return run("systemctl", "show", UNIT, "--property=" + name, "--value").decode()


def verify(state, prior, hashes, model, root=Path("/")):
    require(state["installed"] == dict(sequence=SECOND, commit=COMMIT)
            and state["previous"] == prior, "wrong release transition")
    for path, wanted in hashes.items():
        installed = root / path.relative_to("/")
        require(not installed.is_symlink() and digest(installed) == wanted
                and state["settings"][str(path)] == wanted, "skill mismatch " + str(path))
    store = root / "opt/pai/models" / model
    link = root / PIN.relative_to("/")
    require(link.is_symlink() and os.readlink(link) == "../models/" + model
            and not store.is_symlink() and digest(store) == digest(link) == model
            and state["models"][str(PIN)] == model, "model mismatch")


def guest(first, second):
    require(sys.platform == "linux" and os.uname().machine == "aarch64"
            and os.uname().nodename == "m3-trusted-test" and os.getuid() == 0
            and Path("/run/pai-guest-rollback").read_text().strip() == "synthetic stores only",
            "requires a disposable synthetic ARM64 guest")
    run("systemd-detect-virt", "--quiet")
    require(digest(ROOT / "build" / ENV) == first and digest(OUT / ENV) == second,
            "release pin mismatch")
    migration = read(RECORDS / "rename-data.json")
    require(migration["phase"] == "Committed" and migration["sequence"] == FIRST
            and not os.path.lexists("/etc/systemd/system/.lampos-rename-fence")
            and Path("/etc/systemd/system/pai.target").is_file(), "S1 not committed")
    require(props("ProtectSystem") == "strict" and props("User") == "root", "wrong sandbox")
    control = Path("/etc/systemd/system/lamp-update.service.d/90-pai-product.conf")
    base = Path(props("FragmentPath"))
    original = (digest(base), digest(control), digest(UPDATER), props("ReadWritePaths"))
    require(original[2] == digest(OUT / "lamp-update")
            and digest(Path("/opt/pai/skills/current/pai-skills")) == digest(OUT / "pai-skills"),
            "wrong S1 programs")
    prior = read(RECORDS / "state.json")["installed"]
    require(prior == dict(sequence=FIRST, commit=COMMIT), "not the S1 clone")
    host = Path("/etc/hostname").read_text().strip()
    authorization = json.loads(base64.b64decode(read(OUT / GRANT)["authorization"]))
    require(authorization["gate_ids"] == [sha(b"lampos-rollout/1\0" + host.encode())],
            "synthetic gate identity mismatch")
    if (RECORDS / "rollout.json").exists():
        require(read(RECORDS / "rollout.json")["id"] == sha(host.encode()),
                "existing rollout belongs to another identity")
    data = unpack(OUT)
    require(data["sequence"] == SECOND and data["files_url"] == URL, "wrong S3 release")
    model = data["models"][0]["sha256"]
    hashes = {SKILLS / f["path"]: sha(f["text"].encode()) for f in skills()["files"]}
    for path in [*hashes, PIN, Path("/opt/pai/models") / model, RECORDS / "journal.json"]:
        require(not os.path.lexists(path), "not a cold start " + str(path))
    # Only the offline feed changes. Keep every service sandbox directive.
    override = Path("/run/systemd/system/lamp-update.service.d/zzzz-s3.conf")
    override.parent.mkdir(exist_ok=True)
    with override.open("x") as f:
        f.write(f"[Service]\nExecStart=\nExecStart={UPDATER} serve --channel-url {URL} "
                f"--channel lamp-voice --key-file {ROOT}/key.pub --apply on\n")
    try:
        run("systemctl", "daemon-reload")
        run("systemctl", "restart", UNIT)
        pid = int(props("MainPID"))
        proc = Path("/proc") / str(pid)
        require(pid > 1, "missing service PID")
        # Type=simple may report its PID before execve has completed.
        deadline = time.monotonic() + 10
        while not ((proc / "exe").samefile(UPDATER)
                   and URL.encode() in (proc / "cmdline").read_bytes().split(b"\0")):
            require(time.monotonic() < deadline, "wrong process")
            time.sleep(0.1)
        mounts = {row.split()[4]: row.split()[5].split(",")
                  for row in (proc / "mountinfo").read_text().splitlines()}
        for root in ("/opt/pai", str(SKILLS), "/var/lib/pai-skills-state"):
            require("rw" in mounts[root], "read-only " + root)
        parent = next(p for p in ("/var/lib/pai", "/var/lib", "/var", "/") if p in mounts)
        require("ro" in mounts[parent], "writable parent")
        end = time.monotonic() + 240
        delay = 0.25
        while time.monotonic() < end:
            require(int(props("MainPID")) == pid, "service restarted during S3")
            state = read(RECORDS / "state.json")
            if (state.get("installed") or {}).get("sequence") == SECOND and not (RECORDS / "journal.json").exists():
                break
            time.sleep(delay)
            delay = min(5, delay * 2)
        else:
            raise RuntimeError("no kept second update within 240s, inspect the updater journal")
        verify(state, prior, hashes, model)
        receipt = read(RECORDS / "rollout.json")["receipt"]
        require(receipt["sequence"] == SECOND and receipt["github_envelope_sha256"] == second,
                "wrong grant receipt")
        require(int(props("MainPID")) == pid and props("ProtectSystem") == "strict"
                and original == (digest(base), digest(control), digest(UPDATER), props("ReadWritePaths")),
                "updater or sandbox changed")
        report = dict(first=first, second=second, prior=prior, installed=state["installed"],
                      pid=pid, model=model, skills={str(p): h for p, h in hashes.items()},
                      readonly_parent=parent, grant_payload=receipt["grant_sha256"], writable=original[3])
    finally:
        override.unlink()
        run("systemctl", "daemon-reload")
        run("systemctl", "restart", UNIT)
    print(json.dumps(report))


if __name__ == "__main__":
    if len(sys.argv) == 7 and sys.argv[1] == "build":
        _, _, folder, key, host, out, signer = sys.argv
        build(Path(folder), Path(key), host, Path(out), signer)
    elif len(sys.argv) == 4 and sys.argv[1] == "guest":
        guest(*sys.argv[2:])
    else:
        sys.exit("build S1_DIR GUEST_KEY LAMP_ID NEW_DIR LAMP_UPDATE | guest S1_SHA S3_SHA")
