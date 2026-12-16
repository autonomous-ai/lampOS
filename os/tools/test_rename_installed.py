"""Offline contract tests for the mechanical installed-name pass."""
from collections import Counter
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

tool = runpy.run_path(str(Path(__file__).with_name("rename-installed.py")))
data = json.loads(tool["MAP"].read_text())
replay = tool["Replay"](data)


class Rewrite(unittest.TestCase):
    def test_eyes_help_names_after_escaped_whitespace(self):
        path = "os/crates/eyes/src/main.rs"
        source = r"\nlamp-voice.service\nLAMP_BUS=on\r\nlamp-eyes\tLAMP_EYES_NPU"
        expected = r"\npai-voice.service\nPAI_BUS=on\r\npai-eyes\tPAI_EYES_NPU"
        self.assertEqual(replay.rewrite(path, source), expected)
        self.assertEqual(replay.rewrite(path, expected), expected)
        kept = r"\\nlamp-eyes \\nLAMP_BUS nlamp-eyes nLAMP_BUS \nlamp-update \nLAMP_UPDATE_NOW"
        self.assertEqual(replay.rewrite(path, kept), kept)
        self.assertEqual(replay.rewrite("os/docs/eyes.md", source), source)

    def test_speaker_hotplug_uses_the_unit_shipped_in_both_images(self):
        path = "robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules"
        self.assertTrue(tool["selected"](path))
        root = Path(__file__).resolve().parents[2]
        current = (root / path).read_text()
        unit = "pai-cmedia-speaker.service"
        self.assertIn('ENV{SYSTEMD_WANTS}+="' + unit + '"', current)
        old = current.replace(unit, "lamp-cmedia-speaker.service")
        self.assertEqual(replay.rewrite(path, old), current)
        self.assertEqual(replay.rewrite(path, current), current)
        for variant in ("", "overrides/pro/"):
            self.assertTrue((root / "robots/lamp" / variant / "rootfs/etc/systemd/system" / unit).is_file())

    def test_helper_aliases_survive_replay(self):
        for unit in ("pai-app@", "pai-app-net@"):
            path = f"os/deploy/product/{unit}.service"
            source = (tool["ROOT"] / path).read_text()
            self.assertIn("BindReadOnlyPaths=/run/pai-apps:/run/lampos-apps", source)
            self.assertNotIn("apps.sock", source)
            self.assertEqual(replay.rewrite(path, source), source)
        for launcher in ("gateway", "skill_run"):
            path = f"os/crates/tasks/src/{launcher}.rs"
            source = (tool["ROOT"] / path).read_text()
            for key in ("CONTROL_TOKEN", "CONTROL_SOCKET"):
                self.assertIn(f"LAMP_{key}=$PAI_{key}", source)
            self.assertEqual(replay.rewrite(path, source), source)

    def test_agent_generators_keep_old_bytes_and_updater_switches(self):
        for agent in ("codex", "claude"):
            path = f"os/crates/update/src/{agent}_install.rs"
            switch = f"LAMP_{agent.upper()}_ON_LAMP"
            legacy = 'pub const OLD_WRAPPER_TEXT: &str = r#"lamp-tasks LAMP_HERMES_TOKEN"#;'
            live = f"/usr/local/lib/lampos/{agent}-ns LAMP_CONTROL_TOKEN"
            source = f"{switch} {legacy} {live}"
            expected = f"{switch} {legacy} /usr/local/lib/pai/{agent}-ns PAI_CONTROL_TOKEN"
            self.assertEqual(replay.rewrite(path, source), expected)
            self.assertEqual(replay.rewrite(path, expected), expected)

    def test_task_guide_and_previous_forwarder_key(self):
        guide = "os/crates/tasks/src/skill_make_guide.md"
        self.assertTrue(tool["selected"](guide))
        self.assertEqual(replay.rewrite(guide, "/opt/lampOS/skills/current/lamp-skills pack"),
                         "/opt/pai/skills/current/pai-skills pack")
        path = "os/crates/tasks/src/hermes_config.rs"
        old = 'const PREVIOUS_TOKEN_ENV: &str = "LAMP_HERMES_TOKEN";'
        self.assertEqual(replay.rewrite(path, old + '\n"LAMP_HERMES_TOKEN"'),
                         old + '\n"PAI_HERMES_TOKEN"')

    def test_service_json_inputs(self):
        for path, field in (
            ("os/crates/records/records.example.json", None),
            ("os/deploy/product/settings/records.json", None),
            ("os/deploy/product/settings/second.json", "llm_credential_file"),
            ("os/deploy/product/settings/voice-provider.json", "credential_file"),
        ):
            with self.subTest(path=path):
                self.assertTrue(tool["selected"](path))
                old = subprocess.check_output(["git", "show", "64f4a6417b:" + path],
                                              cwd=tool["ROOT"], text=True)
                expected = json.loads(old)
                if field:
                    expected[field] = "/etc/pai/voice/credential"
                else:
                    expected["bus_root"] = "/run/pai-bus"
                    expected["roots"][0].update(path="/var/lib/pai/voice/sessions",
                                                unit="pai-voice.service")
                result = replay.rewrite(path, old)
                self.assertEqual(json.loads(result), expected)
                self.assertEqual(replay.rewrite(path, result), result)
                if (tool["ROOT"] / "os/deploy/product/pai-voice.service").exists():
                    live = json.loads((tool["ROOT"] / path).read_text())
                    if field:
                        self.assertEqual(live[field], expected[field])
                    else:
                        self.assertEqual(live["bus_root"], expected["bus_root"])
                        for key in ("unit", "path"):
                            self.assertEqual(live["roots"][0][key], expected["roots"][0][key])
        self.assertFalse(tool["selected"]("os/deploy/product/models.json"))

    def test_bridge_relative_socket_paths(self):
        old = 'run.join("lampos-tasks/think.sock") "lampos-eyes-image" "lampos-update"'
        new = 'run.join("pai-tasks/think.sock") "pai-eyes-image" "lampos-update"'
        for text in (old, new):
            self.assertEqual(replay.rewrite("sdk/bridge/src/services.rs", text), new)

    def test_release_pair_protocol(self):
        for path, protocol in (
            ("memory/tests/release_pair.rs", "LAMP_PAIR_CURRENT_MEMORY"),
            ("voice/tests/release_pair/fixture.rs", "LAMP_COMPAT_OUTPUT LAMP_BUS_ROOT lamp-voice"),
            ("cloud/tests/release_pair/support.rs", "/var/lib/lampOS /var/lib/lampos-skills-state"),
            ("records/tests/support/release_pair/artifacts.rs", "LAMP_PAIR_6408_VOICE lamp-voice"),
        ):
            self.assertEqual(replay.rewrite("os/crates/" + path, protocol), protocol)
        for name in ("controls", "settings", "surround"):
            path = f"os/crates/{name}/tests/release_pair/fixture.rs"
            old = f'LAMP_COMPAT_OUTPUT env!("CARGO_BIN_EXE_lamp-{name}")'
            expected = old.replace("EXE_lamp-", "EXE_pai-")
            self.assertEqual(replay.rewrite(path, old), expected)
            self.assertEqual(replay.rewrite(path, expected), expected)
        self.assertEqual(replay.rewrite("os/crates/voice/tests/live.rs", "LAMP_BUS_ROOT lamp-voice"),
                         "PAI_BUS_ROOT pai-voice")

    def test_peek_history_guard_after_replay(self):
        # Execute the actual guard with systemd's dollar escaping removed.
        # A double rewrite would discard an old monitor's retained history.
        for name in ("os/deploy/product/lamp-peek.service", "os/crates/peek/lamp-peek.service"):
            path = tool["ROOT"] / name
            if not path.exists():
                path = tool["ROOT"] / replay.destination(name)
            unit = replay.rewrite(name, path.read_text())
            self.assertEqual(replay.rewrite(replay.destination(name), unit), unit)
            prefix = "ExecStartPre=-/bin/sh -c '"
            guard, = [line for line in unit.splitlines() if line.startswith(prefix)]
            self.assertTrue(guard.endswith("'"))
            script = guard[len(prefix):-1].replace("$$", "$")
            with tempfile.TemporaryDirectory() as state:
                files = [Path(state) / leaf for leaf in ("turns.jsonl", "turns.jsonl.new")]
                for current in (None, "", "monitor", "off", "monitor "):
                    for legacy in (None, "", "monitor", "off"):
                        with self.subTest(unit=name, current=current, legacy=legacy):
                            for file in files:
                                file.write_text("sample")
                            env = {"STATE_DIRECTORY": state}
                            if current is not None:
                                env["PAI_PEEK"] = current
                            if legacy is not None:
                                env["LAMP_PEEK"] = legacy
                            subprocess.run(["/bin/sh", "-c", script], env=env, check=True)
                            keep = (legacy if current is None else current) == "monitor"
                            for file in files:
                                self.assertEqual(file.exists(), keep)
                                if keep:
                                    self.assertEqual(file.read_text(), "sample")

    def test_mixed_product_and_recovery(self):
        old = ("User=lampos-memory\nGroup=lampos\nSlice=lampos-parts.slice\n"
               "After=lamp-update.service lamp-body.service\n"
               "ExecStart=/opt/lampOS/body/current/lamp-body /etc/lampOS/body\n"
               "ReadOnlyPaths=/etc/lampOS/setup/auto-update-off /etc/lampOS/update.env /etc/lampOS/update/key.pub "
               "/opt/lampOS/update/current/lamp-update /usr/local/lib/lampos/lamp-update-back "
               "/var/lib/lampos-update /var/lib/lampOS/consent /run/lampos-body\n")
        expected = ("User=pai-memory\nGroup=pai\nSlice=pai-parts.slice\n"
                    "After=lamp-update.service pai-body.service\n"
                    "ExecStart=/opt/pai/body/current/pai-body /etc/pai/body\n"
                    "ReadOnlyPaths=/etc/lampOS/setup/auto-update-off /etc/lampOS/update.env /etc/lampOS/update/key.pub "
                    "/opt/lampOS/update/current/lamp-update /usr/local/lib/lampos/lamp-update-back "
                    "/var/lib/lampos-update /var/lib/pai/consent /run/pai-body\n")
        self.assertEqual(replay.rewrite("lamp-body.service", old), expected)
        self.assertEqual(replay.rewrite("pai-body.service", expected), expected)

    def test_cargo_and_contract_boundaries(self):
        old = ('CARGO_BIN_EXE_lamp-body-worker lamp-body-unknown --channel lamp-voice '
               'lamp-voice.service lamp-4ace lamp-v2 lamp.health lamp/health lamp/healthier '
               'lamp_msgs/Health lamp_body/UnplugState LAMP_BUS_ROOT LAMP_UPDATE_SELF')
        expected = ('CARGO_BIN_EXE_pai-body-worker lamp-body-unknown --channel lamp-voice '
                    'pai-voice.service lamp-4ace lamp-v2 lamp.health robot/health lamp/healthier '
                    'pai_msgs/Health pai_body/UnplugState PAI_BUS_ROOT LAMP_UPDATE_SELF')
        self.assertEqual(replay.rewrite("src/main.rs", old), expected)
        self.assertEqual(replay.destination("os/crates/body/src/bin/lamp-body/intake.rs"),
                         "os/crates/body/src/bin/pai-body/intake.rs")
        for path in ("os/crates/pai-env/src/lib.rs", "os/crates/update/src/migration/copy.rs",
                     "os/crates/msgs/src/harness_hold.rs", "os/deploy/product/settings/update.env",
                     "os/deploy/product/lamp-update.service", "os/docs/verification/example.rs"):
            self.assertFalse(tool["selected"](path))

    def test_historical_cloud_exit_and_live_service(self):
        path = "os/crates/cloud/src/reports.rs"
        source = (tool["ROOT"] / path).read_text()
        result = replay.rewrite(path, source)
        self.assertEqual(result.count("lamp-voice.service@5521000000.json"), 2)
        self.assertEqual(replay.rewrite(path, "lamp-voice.service"), "pai-voice.service")

    def test_census_uses_the_same_prefix_as_worker_settings(self):
        path = "os/crates/voice/src/process/switch_census_tests.rs"
        mapped = replay.rewrite(path, (tool["ROOT"] / path).read_text())
        self.assertIn('value.starts_with("PAI_")', mapped)
        self.assertIn(r'var(\"PAI_', mapped)
        self.assertIn(r'var_os(\"PAI_', mapped)
        self.assertIn('"PAI_MEMORY_REPLACES"', mapped)
        self.assertNotIn("LAMP_", mapped)
        secret = '["PAI_", "LAMP_"]'
        self.assertEqual(replay.rewrite("os/crates/services/src/skill_secrets.rs", secret), secret)

    def test_caller_follows_account_and_provider_stays(self):
        example = 'Writer::new("lamp-control.service", "lampos") uid_named("lampos")'
        expected = 'Writer::new("pai-control.service", "pai") uid_named("pai")'
        self.assertEqual(replay.rewrite("os/crates/actions/src/server.rs", example), expected)
        provider = 'pub const PROVIDER: &str = "lampos";'
        self.assertEqual(replay.rewrite("os/crates/tasks/src/openclaw_config.rs", provider), provider)

    def test_product_lifecycle_included_by_updater(self):
        for name in ("sdk/product/lifecycle.rs", "sdk/product/tests.rs"):
            self.assertTrue(tool["selected"](name))
            result = replay.rewrite(name, (tool["ROOT"] / name).read_text())
            self.assertIn("pai-bridge.service", result)
            self.assertNotIn("lamp-bridge.service", result)

    def test_one_layout_matches_cargo_inventory(self):
        path = "os/deploy/package-binaries.json"
        obj = json.loads(replay.rewrite(path, (tool["ROOT"] / path).read_text()))
        actual = [name for names in obj.values() if isinstance(names, list) for name in names]
        self.assertCountEqual(actual, [*replay.programs.values(), "lamp-update"])

    def test_unit_inventory(self):
        # Include generated unit text, machine overlays, account arguments,
        # dependencies and update exceptions from the independent unit checker.
        units = runpy.run_path(str(Path(__file__).with_name("rename-units.py")))
        for path, text in units["sources"]("64f4a6417b"):
            with self.subTest(path=path):
                change = tool["selected"](path)
                destination = replay.destination(path) if change else path
                self.assertEqual(destination, units["mapped"](path))
                expected = Counter((r["kind"], r["new"]) for r in units["inventory"](path, text))
                result = replay.rewrite(path, text) if change else text
                actual = Counter((k, v) for _, k, v in units["references"](destination, result))
                self.assertEqual(actual, expected)
                if change:
                    self.assertEqual(replay.rewrite(destination, result), result)

    def test_reapply_and_collision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            def git(*args):
                subprocess.run(["git", *args], cwd=root, check=True)
            git("init", "-q")
            product = root / tool["PRODUCT"]
            product.mkdir(parents=True)
            old = product / "lamp-body.service"
            new = product / "pai-body.service"
            old.write_text("User=lampos\n")
            retained = product / "lampos-parts.slice"
            retained.write_text("lampos.slice\n")
            git("add", ".")
            git("-c", "user.name=test", "-c", "user.email=test@example.invalid",
                "commit", "-qm", "base")
            new.write_text("untracked")
            with self.assertRaisesRegex(ValueError, "collision"):
                tool["plan"](root, replay)
            self.assertEqual(new.read_text(), "untracked")
            new.unlink()
            for _ in range(2):
                tool["apply"](root, tool["plan"](root, replay))
            self.assertEqual(tool["plan"](root, replay), [])
            self.assertEqual(new.read_text(), "User=pai\n")
            self.assertEqual(retained.read_text(), "lampos.slice\n")
            self.assertEqual((product / "pai-parts.slice").read_text(), "pai.slice\n")

    def test_voice_replay_keeps_signed_targets_and_moves_keeper_links(self):
        for path in ("src/release.rs", "tests/it/release.rs", "tests/it/selection.rs"):
            self.assertFalse(tool["selected"]("os/crates/surround/" + path))
        self.assertTrue(tool["selected"]("os/crates/surround/Cargo.toml"))
        keeper = "robots/lamp/rootfs/usr/local/libexec/lamp-journal-keep"
        new = replay.rewrite(keeper, "/var/lib/lamp-journal lamp-kept-$slot-")
        self.assertEqual(new, "/var/lib/pai-journal pai-kept-$slot-")
        self.assertEqual(replay.rewrite(replay.destination(keeper), new), new)
        path = "os/crates/voice/src/setup_journal.rs"
        self.assertEqual(replay.rewrite(path, '"/var/lib/lamp-journal" "lamp-journal" "lamp-kept-last-"'),
                         '"/var/lib/pai-journal" "lamp-journal" "lamp-kept-last-"')
        unit = "ConfigurationDirectory=lampOS/voice/own %t/lampos-eyes /lampos-voice/look.jpg"
        self.assertEqual(replay.rewrite("os/crates/voice/src/second_config.rs", unit),
                         "ConfigurationDirectory=pai/voice/own %t/pai-eyes /pai-voice/look.jpg")


if __name__ == "__main__":
    unittest.main()
