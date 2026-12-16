"""Offline tests. No updater, debugger or VM is launched here."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import MagicMock, Mock, patch

import guest_move_gdb as probe
import guest_move_matrix as host
import guest_move_ops as ops
from guest_move_review import review

PIN = "a" * 64
NONCE = "b" * 32
ID = PIN, dict(sequence=21233), dict(sequence=21642)
CASE = "21233-back-store-0-source-sync-after"


def sample():
    link = dict(path=list(b"bin/a"), original=list(b"/var/lib/lampos-hermes/pkg"),
                relative=list(b"../pkg"))
    items = [dict(old="var/lib/lampos-" + name, new="var/lib/pai-" + name)
             for name in ("memory", "eyes", "hermes")]
    return dict(phase="Moving", items=items, sequence=21642, version=2,
                moves=dict(links=dict(entries=[link])), graph=None)


class Tests(unittest.TestCase):
    def test_all_script_seeds_and_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            for direction in ops.DECISIONS:
                names = ops.rows(direction, sample())
                self.assertEqual(len(names), 2 * (13 + len(ops.DECISIONS[direction])))
                self.assertEqual(len(names), len(set(names)))
                for name in names:
                    host.parse("21233-" + name)
            for stage in ("cut", "recover"):
                folder = Path(tmp) / stage
                host.seed(folder, stage, dict(case=CASE, nonce=NONCE, envelope_sha256=PIN))
                subprocess.run(["sh", "-n", folder / "check.sh"], check=True)
        for name in (CASE + "'", CASE.replace("store", "link"), CASE.replace("back", "lost")):
            with self.assertRaises(ValueError):
                host.parse(name)

    def test_each_call_and_edge_in_both_directions(self):
        for back in (False, True):
            direction = "back" if back else "forward"
            data = sample()
            events = list(ops.operations(data, back))
            for target in events:
                for edge in ("before", "after"):
                    case = f"{direction}-{target.name}-{edge}"
                    with self.subTest(case=case), patch.object(ops, "locations") as loc:
                        obs = ops.Observer(direction, case, ID)
                        obs.queue = events.copy()
                        obs.items = data["items"]
                        hits = []
                        for event in events:
                            fds = {"renameat2": (8, 9), "renameat": (8, 8),
                                   "symlinkat": (8,), "fsync": (9,) if "destination" in event.name else (8,)}
                            if obs.begin(event.call, event.paths, fds[event.call]):
                                hits.append((event, "before"))
                            if obs.end(0):
                                hits.append((event, "after"))
                        self.assertEqual(hits, [(target, edge)])
                        loc.assert_called_once()

    def test_inode_and_sole_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            item = sample()["items"][0]
            old, new = root / item["old"], root / item["new"]
            old.mkdir(parents=True)
            item["original"] = [old.stat().st_dev, old.stat().st_ino]
            ops.locations(root, [item], set(), False)
            old.rename(new)
            ops.locations(root, [item], {0}, False)
            ops.locations(root, [item], set(), True)
            old.symlink_to("dangling")
            with self.assertRaises(ValueError):
                ops.locations(root, [item], set(), True)
            old.unlink()
            item["original"][1] += 1
            with self.assertRaises(ValueError):
                ops.locations(root, [item], set(), True)

    def test_reject_wrong_descriptor_order_or_failure(self):
        for mode in ("descriptor", "order", "failure"):
            obs = ops.Observer("forward", "forward-store-0-destination-sync-after", ID)
            obs.queue = list(ops.operations(sample(), False))
            with self.assertRaises(ValueError):
                op = obs.queue[3 if mode == "order" else 0]
                obs.begin(op.call, op.paths, (3, 4))
                obs.end(-1 if mode == "failure" else 0)
                obs.begin("fsync", obs.queue[0].paths, (3,))

    @patch.object(ops.catalog, "validate")
    def test_journal_prefix_and_three_verified_writes(self, validate):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            staged = root / ops.STAGED.relative_to("/")
            staged.parent.mkdir(parents=True)
            data = sample()
            obs = ops.Observer("forward", "forward-accounts-after", ID, root)
            for step in ("moving", "verified", "pinned", "accounts"):
                if step != "moving":
                    data["phase"] = "Verified"
                if step == "pinned":
                    data["graph"] = "1" * 64
                if step == "accounts":
                    data["accounts"] = "2" * 64
                staged.write_text(json.dumps(data))
                self.assertFalse(obs.begin("renameat", (ops.STAGED, ops.DATA), (1, 1)))
                staged.rename(root / ops.DATA.relative_to("/"))
                with patch.object(ops, "locations"):
                    self.assertEqual(obs.end(0), step == "accounts")
                if step == "moving":
                    self.assertTrue(obs.queue)
                    with self.assertRaises(ValueError):
                        obs.begin("renameat", (ops.STAGED, ops.DATA), (1, 1))
                    obs.queue.clear()

    def test_layout_pin_changes_on_reordering_not_inode_numbers(self):
        data = sample()
        digest = ops.shape(data)
        data["items"][0]["original"] = [1, 100]
        self.assertEqual(ops.shape(data), digest)
        data["items"].reverse()
        self.assertNotEqual(ops.shape(data), digest)
        data["items"].reverse()
        data["moves"]["links"]["entries"].clear()
        self.assertNotEqual(ops.shape(data), digest)

    def test_stopped_entry_and_exit_emit_once_without_continuing(self):
        for edge in ("before", "after"):
            gdb = Mock()
            gdb.selected_inferior.return_value.pid = 0
            def execute(command, **kwargs):
                if command.startswith("run "):
                    gdb.selected_inferior.return_value.pid = 42
                    return "Thread 1 hit Catchpoint 1 (call to syscall fsync)"
                if command == "continue":
                    return "Catchpoint 1 (returned from syscall fsync)"
            gdb.execute.side_effect = execute
            gdb.parse_and_eval.side_effect = lambda reg: 82 if reg == "$x8" else 0
            observer = ops.Observer("forward", f"forward-store-0-source-sync-{edge}", ID)
            observer.queue = [ops.Op("store-0-source-sync", "fsync", (Path("/var/lib"),))]
            observer.pair = (0, 1)
            with patch.dict("sys.modules", {"gdb": gdb}), patch.object(
                    probe, "PROOF", MagicMock()), patch.object(
                    probe.catalog, "expected_proof", return_value=PIN), patch.object(
                    probe, "request", return_value=(["migrate"], observer, {})), patch.object(
                    probe.os, "readlink", return_value="/var/lib"), patch.object(
                    probe.cuts, "event") as event, patch.object(probe.time, "sleep"):
                with self.assertRaisesRegex(ValueError, "host power cut missed"):
                    probe.run()
                event.assert_called_once_with("boundary", syscall="fsync", shape=None, stores=PIN, edge=edge)
                self.assertEqual(sum(c.args[0] == "continue" for c in gdb.execute.call_args_list),
                                 int(edge == "after"))

    def test_people_must_survive(self):
        with patch.object(probe, "snapshot", return_value={"synthetic": 1}), patch.object(
                host.entry, "read", return_value={"synthetic": 2}), patch.object(
                host.subprocess, "run") as run:
            with self.assertRaises(ValueError):
                host.verify_people(False)
            run.return_value.stdout = b"wrong"
            with self.assertRaises(ValueError):
                host.verify_people(True)
            run.return_value.stdout = b"PASS memories 0/2 faces 0/1\n"
            host.verify_people(True)
            self.assertEqual(len(run.call_args.kwargs["input"].splitlines()), 5)

    def test_retained_image_journal_requires_matching_independent_catalog(self):
        data = sample()
        old = ops.catalog.JOURNAL
        new = ops.catalog.NEW_JOURNAL
        retained = ops.catalog.fixed()
        retained.pop(old, None)
        self.assertEqual(len(retained), 62)
        moved = dict(retained, **{old: new})
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for item in data["items"]:
                (root / item["old"]).mkdir(parents=True)
            data["moves"]["absent"] = sorted(retained.keys() - {i["old"] for i in data["items"]})
            with patch.object(ops.catalog, "fixed", side_effect=moved.copy):
                prior = ops.shape(data)
                with self.assertRaisesRegex(ValueError, "incomplete move inventory"):
                    ops.catalog.validate(root, data)
                data["moves"]["absent"].append(old)
                ops.catalog.validate(root, data)
            with patch.object(ops.catalog, "fixed", side_effect=retained.copy):
                self.assertNotEqual(prior, ops.shape(data))
                with self.assertRaisesRegex(ValueError, "incomplete move inventory"):
                    ops.catalog.validate(root, data)
                data["moves"]["absent"].remove(old)
                ops.catalog.validate(root, data)
                (root / old).mkdir()
                ops.catalog.validate(root, data)
                self.assertNotIn(old, ops.catalog.candidates(root))
                (root / new).mkdir()
                with self.assertRaisesRegex(ValueError, "renamed image journal"):
                    ops.catalog.validate(root, data)
                with self.assertRaisesRegex(ValueError, "renamed image journal"):
                    ops.catalog.returned_proof(b"a" * 32, root)

    def test_inventory_and_missing_or_dangling_absences(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = sample()
            for item in data["items"]:
                (root / item["old"]).mkdir(parents=True)
            data["moves"]["absent"] = sorted(ops.catalog.fixed().keys()
                                               - {item["old"] for item in data["items"]})
            ops.catalog.validate(root, data)
            for mode in ("empty", "missing", "unlisted", "old", "new"):
                invalid = deepcopy(data)
                if mode == "empty":
                    invalid["items"] = []
                elif mode == "missing":
                    invalid["items"].pop()
                elif mode == "unlisted":
                    invalid["moves"]["absent"].pop()
                else:
                    name = "var/lib/lampos-cloud" if mode == "old" else "var/lib/pai-cloud"
                    (root / name).symlink_to("missing")
                with self.assertRaises(ValueError):
                    ops.catalog.validate(root, invalid)
                if mode in ("old", "new"):
                    (root / name).unlink()

    @patch.object(ops.catalog, "validate")
    def test_restoring_can_pin_and_publish_missing_parents(self, validate):
        data = sample()
        data.update(phase="Restoring", legacy_parents={"etc/lampOS/setup": [0, 0]})
        data["items"].append(dict(old="etc/lampOS/setup/display-name",
                                  new="etc/pai/setup/display-name"))
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "var/lib").mkdir(parents=True)
            (root / "etc/lampOS").mkdir(parents=True)
            staged = root / ops.STAGED.relative_to("/")
            staged.parent.mkdir()
            parents = ops.catalog.missing(root, data["items"])
            self.assertEqual(parents, ["etc/lampOS/setup"])
            cases = ops.rows("back", data, parents)
            self.assertIn("back-parents-pinned-before", cases)
            self.assertIn("back-parent-0-source-sync-after", cases)
            for case in cases:
                host.parse("21434-" + case)
            obs = ops.Observer("back", "none", ID, root)
            slot = next(ops.slots(21642, parents))
            folder = root / slot.paths[0].relative_to("/")
            folder.mkdir(parents=True)
            for pin in ([0, 0], [folder.stat().st_dev, folder.stat().st_ino]):
                if pin != [0, 0]:
                    obs.begin("fsync", slot.paths, (7,))
                    obs.end(0)
                    data["legacy_parents"][parents[0]] = [pin[0], pin[1] + 1]
                    staged.write_text(json.dumps(data))
                    with self.assertRaisesRegex(ValueError, "missing parent pins"):
                        obs.begin("renameat", (ops.STAGED, ops.DATA), (1, 1))
                data["legacy_parents"][parents[0]] = pin
                staged.write_text(json.dumps(data))
                obs.begin("renameat", (ops.STAGED, ops.DATA), (1, 1))
                staged.rename(root / ops.DATA.relative_to("/"))
                obs.end(0)
            self.assertEqual(obs.queue, list(ops.parent_ops(21642, parents)))
            self.assertEqual(obs.decisions[0], "withdrawing")

    def test_returned_proof_includes_roots_and_original_absolute_links(self):
        data = sample()
        key = b"t" * 32
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for item in data["items"]:
                folder = root / item["old"]
                folder.mkdir(parents=True)
                item["original"] = [folder.stat().st_dev, folder.stat().st_ino]
            link = root / "var/lib/lampos-hermes/bin/a"
            link.parent.mkdir()
            link.symlink_to("/var/lib/lampos-hermes/pkg")
            expected = ops.catalog.expected_proof(key, data)
            self.assertEqual(ops.catalog.returned_proof(key, root), expected)
            link.unlink()
            link.symlink_to("../pkg")
            self.assertNotEqual(ops.catalog.returned_proof(key, root), expected)
            link.with_name(".pai-link-temp").symlink_to("../pkg")
            with self.assertRaises(ValueError):
                ops.catalog.returned_proof(key, root)

    def test_deleted_app_and_public_aliases_on_both_sides(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = sample()
            for item in data["items"]:
                (root / item["new"]).mkdir(parents=True)
            data["phase"] = "Restoring"
            data["moves"]["absent"] = sorted(ops.catalog.fixed().keys()
                                              - {item["old"] for item in data["items"]})
            data["moves"]["absent"].append("var/lib/private/lampapp-demo")
            ops.catalog.validate(root, data)
            for name in ("lampapp-demo", "paiapp-demo", "lampapp-unlisted"):
                link = root / "var/lib" / name
                link.symlink_to("private/" + name)
                with self.assertRaises(ValueError):
                    ops.catalog.validate(root, data)
                with self.assertRaises(ValueError):
                    ops.catalog.public_apps(root, "Reversed")
                link.unlink()

    def test_transient_source_alias_only_during_the_corresponding_move(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            base = root / "var/lib"
            (base / "private/paiapp-demo").mkdir(parents=True)
            link = base / "lampapp-demo"
            link.symlink_to("private/lampapp-demo")
            ops.catalog.public_apps(root, "Moving")
            for phase in ("Withdrawing", "Verified", "Reversed"):
                with self.assertRaises(ValueError):
                    ops.catalog.public_apps(root, phase)
            (base / "private/paiapp-demo").rename(base / "private/lampapp-demo")
            restored = ops.catalog.public_apps(root, "Reversed")
            self.assertEqual(restored, {"var/lib/private/lampapp-demo": "private/lampapp-demo"})

    def test_alias_recreation_does_not_consume_a_hermes_operation(self):
        obs = ops.Observer("back", "back-link-0-create-before", ID)
        obs.plan = sample()
        old = "var/lib/private/lampapp-demo"
        obs.items = [{"old": old}]
        obs.plan["moves"]["aliases"] = {old: "private/lampapp-demo"}
        obs.queue = list(ops.links(obs.plan, True))
        paths = ("private/lampapp-demo", Path("/var/lib/lampapp-demo"))
        with self.assertRaises(ValueError):
            obs.begin("symlinkat", paths, (4,))
        obs.moved.add(0)
        self.assertFalse(obs.begin("symlinkat", paths, (4,)))
        self.assertFalse(obs.end(0))
        self.assertEqual(obs.queue[0].name, "link-0-create")
        with self.assertRaises(ValueError):
            obs.begin("symlinkat", ("wrong", paths[1]), (4,))

    def test_fd_paths(self):
        regs = {0: 5, 2: 6}
        words = {1: "old", 3: "new"}
        paths, fds = probe.decode("renameat2", regs.get, words.get, lambda n: Path("/tmp") / str(n))
        self.assertEqual((paths, fds), ((Path("/tmp/5/old"), Path("/tmp/6/new")), (5, 6)))

    @patch.object(host.subprocess, "run")
    def test_active_slice_observation(self, run):
        run.return_value.stdout = """-.slice loaded active active Root Slice
lampos-parts.slice loaded active active Fixed updater
pai.slice loaded active active Product
pai-voice.slice loaded active active Voice
pai-parts.slice loaded active active Parts
pai-unrelated.slice loaded active active Other
"""
        self.assertEqual(host.active_slices(), ["pai-parts.slice", "pai-voice.slice", "pai.slice"])
        self.assertEqual(run.call_args.args[0][:2], ["systemctl", "list-units"])
        run.return_value.stdout = "-.slice loaded active active Root Slice"
        self.assertEqual(host.active_slices(), [])
        for invalid in ("", "pai.slice loaded active active", "-.slice loaded active active\npai.slice"):
            run.return_value.stdout = invalid
            with self.assertRaises(ValueError):
                host.active_slices()
            self.assertIsNone(host.sample_slices())

    @patch.object(host, "active_slices", return_value=["pai.slice", "pai-parts.slice"])
    def test_nested_slice_members_and_absent_vs_empty(self, active):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "cgroup.controllers").touch()
            tree = root / "pai.slice"
            parts = tree / "pai-parts.slice"
            unit = parts / "pai-actions.service"
            unit.mkdir(parents=True)
            voice = tree / "pai-voice.slice"
            voice.mkdir()
            for path in (tree, parts, unit, voice):
                (path / "cgroup.events").write_text("populated " + ("0" if path == voice else "1"))
                (path / "cgroup.procs").write_text("31\n17\n" if path == unit else "")
            rows = host.slice_snapshot(root)
            self.assertEqual(rows["pai.slice"]["members"], [17, 31])
            self.assertEqual(rows["pai-parts.slice"]["members"], [17, 31])
            self.assertEqual(rows["pai-voice.slice"]["members"], [])
            self.assertIsNone(rows["pai-apps.slice"]["members"])
            (unit / "cgroup.events").write_text("populated 0")
            with self.assertRaises(ValueError):
                host.slice_snapshot(root)

    def test_slice_comparison_requires_same_boot(self):
        before = dict(boot=NONCE, baseline=21434,
                      slices={name: dict(active=False, members=None) for name in host.PRODUCT_SLICES})
        after = deepcopy(before)
        after["slices"]["pai.slice"] = dict(active=True, members=[])
        self.assertEqual(list(host.compare_slices(before, after)), ["pai.slice"])
        after["boot"] = "c" * 32
        with self.assertRaises(ValueError):
            host.compare_slices(before, after)

    @patch.object(host.entry, "synthetic", return_value="lamp-f3a7")
    @patch.object(host.time, "sleep")
    @patch.object(host.subprocess, "run")
    @patch.object(host, "slice_snapshot")
    def test_unsettled_slices_are_not_evidence(self, snapshot, run, sleep, synthetic):
        run.return_value.stdout = "42 pai-actions.service start running"
        with self.assertRaisesRegex(ValueError, "jobs still pending"):
            host.settled_slices()
        snapshot.assert_not_called()
        run.return_value.stdout = ""
        snapshot.side_effect = [{}, {"pai.slice": [12]}]
        with self.assertRaisesRegex(ValueError, "membership changing"):
            host.settled_slices()

    @staticmethod
    def evidence():
        evidence = [[dict(boot=NONCE, stores=PIN, both_agents=True, sequence=21642, syscall="fsync", edge="after"),
                     dict(stage="cut", disk=PIN, offline=True, fresh=True, power_cut=True)],
                    [dict(boot="c"*32, stores=PIN, ok=True, people=True, baseline=21233, slices=[[], []],
                          product=dict(legacy="active", candidate="inactive", pending=False)),
                     dict(stage="recover", disk=PIN, offline=True)]]
        return evidence

    def test_review_disjoint_batches_against_full_plan(self):
        other = CASE.replace("store-0", "store-1")
        plan = dict(rows=[CASE, other], shape=PIN, sequence=21642, envelope_sha256=PIN)
        with tempfile.TemporaryDirectory() as tmp:
            folders = [Path(tmp) / str(i) for i in range(2)]
            for i, (folder, case) in enumerate(zip(folders, plan["rows"])):
                path = folder / case
                path.mkdir(parents=True)
                (folder / "requested.json").write_text(json.dumps(dict(plan, rows=[case])))
                cut, recovery = self.evidence()
                cut[0]["shape"] = PIN
                for record, name in zip(cut + recovery, ("boundary", "host", "recover", "host")):
                    record.update(event=name, case=case, nonce=str(i) * 32, envelope_sha256=PIN)
                cut[1]["disk"] = recovery[1]["disk"] = str(i) * 64
                (path / "cut.json").write_text(json.dumps(cut))
                (path / "recover.json").write_text(json.dumps(recovery))
            self.assertEqual(review(plan, PIN, folders[:1]), [other])
            self.assertEqual(review(plan, PIN, folders), [])
            with self.assertRaises(ValueError):
                review(plan, PIN, folders * 2)
            for field, value in (("shape", "0"*64), ("sequence", 21643), ("event", "host"),
                                 ("nonce", "0"*32), ("case", CASE), ("envelope_sha256", "0"*64)):
                altered = deepcopy(cut)
                altered[0][field] = value
                (path / "cut.json").write_text(json.dumps(altered))
                with self.subTest(field=field), self.assertRaises(ValueError):
                    review(plan, PIN, folders)
            cut[1]["disk"] = recovery[1]["disk"] = "0"*64
            (path / "cut.json").write_text(json.dumps(cut))
            (path / "recover.json").write_text(json.dumps(recovery))
            with self.assertRaisesRegex(ValueError, "wrong clone"):
                review(plan, PIN, folders)

    def test_require_real_reboot_same_disk_and_fixture(self):
        evidence = self.evidence()
        # An active slice alone does not prove a running product service.
        observed = deepcopy(evidence)
        observed[1][0]["slices"] = [["pai.slice"], ["pai.slice"]]
        host.check(CASE, observed, set())
        observed[1][0]["slices"] = [None, []]
        host.check(CASE, observed, set())
        seen = set()
        host.check(CASE, evidence, seen)
        with self.assertRaises(ValueError):
            host.check(CASE, evidence, seen)
        for row, index, key, value in ((0, 0, "edge", "before"), (0, 0, "syscall", "renameat"),
                                       (0, 1, "power_cut", False), (1, 0, "boot", NONCE),
                                       (1, 1, "disk", "d"*64), (1, 0, "people", False),
                                       (1, 0, "stores", "d"*64), (1, 0, "slices", None),
                                       (1, 0, "slices", [[]]), (1, 0, "slices", [[], ["other.slice"]])):
            altered = deepcopy(evidence)
            altered[row][index][key] = value
            with self.assertRaises(ValueError):
                host.check(CASE, altered, set())


if __name__ == "__main__":
    unittest.main()
