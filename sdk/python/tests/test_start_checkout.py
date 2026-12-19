"""Which kit `start.sh` installs: the checkout's when it is run as a file from one, the release when
it is piped from curl. With a stand-in `uv` and `pai`: nothing is downloaded or installed."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

DEV = Path(__file__).resolve().parents[2]
START = DEV / "start.sh"
RELEASE = "physical-ai-sdk=="
DONE = "Installing the PhysicalAI CLI... done\n\n"
PATH_HINT = "To use pai in this terminal, first run:\n  "
SIM = "Start a virtual one:\n  pai sim --background\n  pai mirror\n"
NEXT = "No robot on this network.\n\n" + SIM
pytestmark = pytest.mark.skipif(os.name == "nt", reason="start.sh is a Mac and Linux script")


@pytest.fixture
def run(tmp_path):
    tools = tmp_path / "bin"
    tools.mkdir()
    interpreter = tmp_path / "physical-ai-sdk/bin/python"
    interpreter.parent.mkdir(parents=True)
    interpreter.symlink_to(sys.executable)
    log = tmp_path / "log"
    calls = tmp_path / "calls"
    for name, text in (
        ("uv", """echo "$*" >> "$HOME/log"
echo chatter >&2
case "$2" in
    install) echo chatter; exit "${INSTALL_STATUS:-0}" ;;
    dir) if [ "$3" = --bin ]; then echo "$BIN"; else echo "$HOME"; fi ;;
esac
"""),
        ("pai", """echo "$*" >> "$HOME/calls"
echo "$ROBOTS"
exit "${ROBOTS_STATUS:-0}"
"""),
    ):
        (tools / name).write_text("#!/bin/sh\n" + text)
        (tools / name).chmod(0o755)

    def run(*command, cwd=tmp_path, stdin=None, expected=0, folder=None, tty=False, **extra):
        bin_dir = tools
        if folder:
            bin_dir = tmp_path / folder
            bin_dir.mkdir(parents=True)
            (tools / "pai").rename(bin_dir / "pai")
        env = {"PATH": f"{tools}:/usr/bin:/bin", "HOME": str(tmp_path), "BIN": str(bin_dir),
               "ROBOTS": "[]", **extra}
        if tty:
            import pty
            master, slave = pty.openpty()
        try:
            done = subprocess.run(
                ["sh", *command], cwd=cwd, env=env, input=stdin, text=True, timeout=30,
                stdout=slave if tty else subprocess.PIPE, stderr=subprocess.PIPE,
            )
            out = os.read(master, 4096).decode().replace("\r\n", "\n") if tty else done.stdout
        finally:
            if tty:
                os.close(slave)
                os.close(master)
        assert done.returncode == expected, done.stderr
        if expected:
            assert not calls.exists()
            assert "✗ Installation failed." in done.stderr and "Try:" in done.stderr
        else:
            assert calls.read_text().splitlines() == ["robots --json"]
            assert done.stderr == ""
        install = next(line for line in log.read_text().splitlines() if line.startswith("tool install"))
        return out, install

    return run


@pytest.mark.parametrize(
    "command, cwd",
    [([str(START)], None), (["start.sh"], DEV), (["./start.sh"], DEV), (["sdk/start.sh"], DEV.parent)],
)
def test_run_from_a_checkout_it_installs_the_checkouts_kit_built_again(run, command, cwd):
    out, install = run(*command, **({"cwd": cwd} if cwd else {}))
    assert install.endswith(f" {DEV / 'python'}")
    assert "--reinstall-package physical-ai-sdk" in install
    assert out == DONE + NEXT


@pytest.mark.parametrize("command", [[], ["-s", "--", "lamp-1a2b"]])
def test_piped_it_installs_the_release_even_from_inside_a_checkout(run, command):
    out, install = run(*command, cwd=DEV, stdin=START.read_text())
    assert RELEASE in install and "--reinstall-package" not in install
    assert out == DONE + NEXT


def test_a_copy_with_no_kit_beside_it_installs_the_release(run, tmp_path):
    shutil.copy(START, tmp_path / "start.sh")
    out, install = run(str(tmp_path / "start.sh"))
    assert RELEASE in install
    assert out == DONE + NEXT


def test_a_named_wheel_wins_over_the_checkout(run):
    out, install = run(str(START), PAI_SDK="other.whl")
    assert install.endswith(" other.whl")
    assert out == DONE + NEXT


def test_the_older_name_of_that_setting_still_names_the_wheel(run):
    out, install = run(str(START), LAMPOS_KIT="other.whl")
    assert install.endswith(" other.whl")
    assert out == DONE + NEXT


def test_the_new_name_of_that_setting_wins_over_the_older_one(run):
    out, install = run(str(START), PAI_SDK="new.whl", LAMPOS_KIT="old.whl")
    assert install.endswith(" new.whl")


@pytest.mark.parametrize(
    "node, flags, line",
    [
        ("v22.1.0", [], None),
        ("v18.19.1", [], None),
        (None, [], None),
        ("v22.1.0", ["--js"], "JavaScript: Node v22.1.0 is here."),
        ("v18.19.1", ["--js"], "JavaScript? It needs Node 22 or newer (v18.19.1 here)."),
        (None, ["--js"], "JavaScript? It needs Node 22 or newer (no node here)."),
    ],
)
def test_node_only_when_js_asks(run, tmp_path, node, flags, line):
    # A node of the test's own first on PATH; "none" is one that fails, whatever the machine has.
    (tmp_path / "bin" / "node").write_text(f"#!/bin/sh\necho {node}\n" if node else "#!/bin/sh\nexit 127\n")
    (tmp_path / "bin" / "node").chmod(0o755)
    out, _ = run(str(START), *flags, "lamp-1a2b")
    said = [l for l in out.splitlines() if l.startswith("JavaScript")]
    assert [l[: len(line)] for l in said] == [line] if line else said == []
    assert ("&& . ~/.nvm/nvm.sh && nvm install 22" in out) == bool(line and "needs Node" in line)  # the line to paste


def test_saved_robot_and_legacy_argument_only_trigger_discovery(run):
    out, _ = run("-s", "--", "lamp-1a2b", stdin=START.read_text(), ROBOT="lamp-3c4d.local")
    assert out == DONE + NEXT


def test_failed_install_has_no_success_or_discovery(run):
    out, _ = run(str(START), INSTALL_STATUS="1", expected=1)
    assert "done" not in out and NEXT not in out


@pytest.mark.parametrize("folder", [".local/bin", "custom folder/it's here"])
def test_path_hint_works_when_only_uv_is_on_path(run, tmp_path, folder):
    out, _ = run(str(START), folder=folder)
    hint = out.removeprefix(DONE + PATH_HINT).removesuffix("\n\n" + NEXT)
    assert hint.startswith("export PATH=") and "\n" not in hint
    env = dict(HOME=str(tmp_path), PATH="/usr/bin:/bin")
    located = subprocess.check_output(["sh", "-ec", hint + "\ncommand -v pai"], env=env, text=True)
    assert located.strip() == str(tmp_path / folder / "pai")


@pytest.mark.parametrize("labels", [["lamp-1a2b"], ["lamp-1a2b", "lamp-3c4d", "lamp-5e6f", "lamp-7a8b"]])
def test_only_names_then_connect_and_virtual_commands(run, labels):
    rows = [{"name": label + ".local", "address": "192.0.2.1", "kind": "lamp"} for label in labels]
    out, _ = run(str(START), ROBOTS=json.dumps(rows))
    if len(labels) == 1:
        found = "Found lamp-1a2b on your network.\n"
        target = "lamp-1a2b"
    else:
        found = "Found 4 robots on your network:\n\n" + "".join(f"  {label}\n" for label in labels)
        target = "lamp-xxxx"
    assert out == (DONE + found +
                   f"\nConnect to yours (its name is on the label):\n  pai use {target}\n\nNo robot? " + SIM)


@pytest.mark.parametrize("extra", [{}, {"NO_COLOR": ""}])
def test_only_bold_names_and_commands_on_a_terminal_unless_disabled(run, extra):
    out, _ = run(str(START), ROBOTS='[{"name":"lamp-1a2b.local"}]', tty=True, **extra)
    if extra:
        assert "\033" not in out
    else:
        for word in ("lamp-1a2b", "pai use lamp-1a2b", "pai sim --background", "pai mirror"):
            assert f"\033[1m{word}\033[0m" in out


def test_address_fallback_and_terminal_controls_are_never_printed(run):
    out, _ = run(str(START), ROBOTS=json.dumps([{"name": "192.0.2.1"}, {"name": "\033[2J"}]))
    assert "192.0.2.1" not in out and "\033" not in out and "Unnamed robot" in out


@pytest.mark.parametrize("extra", [{"ROBOTS": "broken"}, {"ROBOTS_STATUS": "3"}])
def test_discovery_failure_does_not_claim_an_empty_network(run, extra):
    out, _ = run(str(START), **extra)
    assert out == DONE + "✗ Could not list robots.\n  Try: pai robots\n\n" + SIM


@pytest.mark.parametrize("same", [False, True])
def test_hint_only_when_the_first_pai_is_a_different_executable(run, tmp_path, same):
    installed = tmp_path / ".local/bin/pai"
    previous = tmp_path / "venv/bin/pai"
    previous.parent.mkdir(parents=True)
    if same:
        previous.symlink_to(installed)
    else:
        previous.write_text("#!/bin/sh\nexit 99\n")
        previous.chmod(0o755)
    path = f"{previous.parent}:{tmp_path / 'bin'}:/usr/bin:/bin"
    out, _ = run(str(START), folder=".local/bin", PATH=path)
    if same:
        assert out == DONE + NEXT
    else:
        hint = out.removeprefix(DONE + PATH_HINT).removesuffix("\n\n" + NEXT)
        assert hint == 'export PATH="$HOME/.local/bin:$PATH"'
        located = subprocess.check_output(["sh", "-ec", hint + "\ncommand -v pai"],
                                          env=dict(HOME=str(tmp_path), PATH=path), text=True)
        assert located.strip() == str(installed)
