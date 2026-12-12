#!/usr/bin/env python3
"""Run the real wrapper with local stand-ins; no lamp or network access."""
import os, pathlib, subprocess, tempfile, time
source=pathlib.Path(__file__).with_name("core10141.zsh")
with tempfile.TemporaryDirectory(prefix="core-runner-") as t:
    root=pathlib.Path(t); home=root/"home"; tools=root/"bin"; tools.mkdir(); home.mkdir()
    w=home/"code/lampos-core10141"; kit=w/"lampOS/tools/experience-eval/kit-9199"; kit.mkdir(parents=True)
    kh=home/"lamp-voice-data/heylamp-9697/baseline/core10141-1212"; kh.mkdir(parents=True)
    envdir=home/"lamp-voice-data/row-9711-20261208"; envdir.mkdir(parents=True)
    (envdir/"env.sh").write_text("LAMP_SSH=synthetic-host\n")
    def executable(path, text):
        path.write_text(text); path.chmod(0o755)
    executable(tools/"git", "#!/bin/sh\necho b9f6e28dc7\n")
    executable(tools/"shasum", "#!/bin/sh\necho a55b878c0665\n")
    executable(tools/"ssh", "#!/bin/sh\n[ \"$1\" = -G ] || exit 91\nprintf 'user synthetic\\nhostname synthetic-host\\nport 22\\n'\n")
    executable(kit/"row-9784.sh", "#!/bin/sh\nif [ \"${1:-}\" = sha ]; then echo 4d8ac0c086fc; exit 0; fi\npython3 -c 'import os; print(\"RUN\", os.getsid(0), os.environ.get(\"AB_DRILL\", \"live\"))'\n")
    launch=root/"launch"; launch.mkdir(); (launch/"runner.zsh").write_text(source.read_text())
    env=dict(os.environ, HOME=str(home), PATH=str(tools)+os.pathsep+os.environ["PATH"])
    for mode in ("detach", "detach-drill", "live", "drill"):
        (kh/"KIT9784-YES-dbda").write_text("old-sha\n")
        run=subprocess.run(["zsh", "./runner.zsh", mode], cwd=launch, env=env, text=True, capture_output=True, timeout=10)
        assert run.returncode == 0, (mode, run.stdout, run.stderr)
        log=pathlib.Path(run.stdout.strip().split("log ",1)[1])
        deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            content=log.read_text() if log.exists() else ""
            if "RUN " in content: break
            time.sleep(.05)
        else: raise AssertionError((mode, content))
        bits=next(x for x in content.splitlines() if x.startswith("RUN ")).split()
        assert int(bits[1]) != os.getsid(0), (mode, bits)
        assert bits[2] == ("1" if "drill" in mode else "live"), (mode,bits)
        assert (kh/"KIT9784-YES-dbda").read_text().splitlines()[0] == "4d8ac0c086fc"
        log.unlink()
        print("PASS",mode,"relative path, separate session, current kit approval")
