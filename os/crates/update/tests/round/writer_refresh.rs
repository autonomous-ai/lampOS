//! The settings writer refreshed from the running lamp-update before a
//! round looks at a build (#3689 item 1): asked under the round's lock, and
//! done by the writer's one-shot unit.
use super::*;
use pai_update::{fixed_copy, writer_swap, writer_unit};

const BACK: &str = "/usr/local/lib/lampos/lamp-update-back";
const PREV: &str = "/usr/local/lib/lampos/lamp-update-back.prev";

/// An installed lamp whose writer is an older copy than the lamp-update
/// that runs, a round of which refreshes it; its systemd runs the writer's
/// unit as the unit would, in this process.
fn lamp() -> Lamp {
    let mut lamp = Lamp::installed_switching_itself();
    fs::write(lamp.root.join(BACK.trim_start_matches('/')), "old writer").unwrap();
    lamp.config.writer_from = Some(writer_swap::Running::new(b"lamp-update 1".to_vec()));
    let (root, records) = (lamp.root.clone(), lamp.records());
    lamp.systemd.writer = Some(Box::new(move || {
        writer_swap::unit_run(
            &root,
            &records,
            b"lamp-update 1",
            &pai_update::records::unix_ms,
            &mut |path: &Path| Ok(fixed_copy::answer(&sha256_hex(&fs::read(path).unwrap()))),
        )
        .map(|_| ())
    }));
    lamp
}

fn started_writer(lamp: &Lamp) -> bool {
    lamp.calls()
        .contains(&format!("start {}", writer_unit::UNIT))
}

#[test]
fn a_round_refreshes_an_older_writer_from_the_lamp_update_that_runs_first() {
    let mut lamp = lamp();
    lamp.round();
    assert!(started_writer(&lamp), "{:?}", lamp.calls());
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert_eq!(lamp.read(PREV), "old writer");
    assert_eq!(
        lamp.read(&format!("/etc/systemd/system/{}", writer_unit::UNIT)),
        writer_unit::TEXT
    );
    assert!(!lamp.exists("/var/lib/lampos-update/writer-refresh.request"));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with("the settings writer is now build")),
        "{:?}",
        lamp.said
    );
    // Once it is this build, the next round asks nothing.
    lamp.systemd.calls.borrow_mut().clear();
    lamp.round();
    assert!(!started_writer(&lamp), "{:?}", lamp.calls());
}

#[test]
fn a_writer_unit_that_cannot_run_leaves_the_writer_and_takes_its_request_back() {
    let mut lamp = lamp();
    lamp.systemd.writer = None;
    lamp.round();
    assert_eq!(lamp.read(BACK), "old writer");
    assert!(!lamp.exists(PREV));
    assert!(!lamp.exists("/var/lib/lampos-update/writer-refresh.request"));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with("the settings writer is not refreshed")),
        "{:?}",
        lamp.said
    );
}

#[test]
fn a_dry_round_or_a_lamp_with_no_writer_or_no_bytes_given_refreshes_nothing() {
    // A dry round (`check`).
    let mut lamp = lamp();
    lamp.config.apply = false;
    lamp.round();
    assert!(!started_writer(&lamp));
    assert_eq!(lamp.read(BACK), "old writer");
    // A lamp installed before the writer: it is install's to put there.
    let mut lamp = super::writer_refresh::lamp();
    fs::remove_file(lamp.root.join(BACK.trim_start_matches('/'))).unwrap();
    lamp.round();
    assert!(!started_writer(&lamp));
    assert!(!lamp.exists(BACK));
    // A round given no bytes of its own (every other test's).
    let mut lamp = super::writer_refresh::lamp();
    lamp.config.writer_from = None;
    lamp.round();
    assert!(!started_writer(&lamp));
}

/// The lamp after a round that refreshed its writer.
fn refreshed() -> Lamp {
    let mut lamp = lamp();
    lamp.round();
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert!(writer_swap::unproven(&lamp.root, &lamp.records()));
    lamp.systemd.calls.borrow_mut().clear();
    lamp
}

#[test]
fn a_refreshed_writer_whose_back_failed_is_put_back_by_the_next_round() {
    let mut lamp = refreshed();
    lamp.systemd.units.insert(
        writer_swap::BACK_UNIT.into(),
        Running {
            active: "failed".into(),
            sub: "failed".into(),
            ..Running::default()
        },
    );
    lamp.round();
    assert_eq!(lamp.read(BACK), "old writer");
    assert!(!lamp.exists(PREV));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("is put back (its back failed)")),
        "{:?}",
        lamp.said
    );
    // This build is never asked to be the writer again.
    lamp.systemd.calls.borrow_mut().clear();
    lamp.round();
    assert!(!started_writer(&lamp), "{:?}", lamp.calls());
}

#[test]
fn a_back_that_began_before_the_refresh_and_failed_is_waited_past_never_put_back_for() {
    // The copy before's `back` was mid-run when the refresh landed, and
    // failed after the unit's `reset-failed` (El's P3 on #4178).
    let mut lamp = refreshed();
    let done = writer_swap::done(&lamp.records()).unwrap();
    lamp.systemd.units.insert(
        writer_swap::BACK_UNIT.into(),
        Running {
            active: "failed".into(),
            sub: "failed".into(),
            ..Running::default()
        },
    );
    // Began at the refresh's own time: it may be the copy before's.
    lamp.systemd.back_began = Some(done.at_unix_ms);
    lamp.round();
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert_eq!(lamp.read(PREV), "old writer");
    assert!(writer_swap::unproven(&lamp.root, &lamp.records()));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("began before it was refreshed")),
        "{:?}",
        lamp.said
    );
    // The new writer's own `back`, begun after, fails: it is put back.
    lamp.systemd.back_began = Some(done.at_unix_ms + 1);
    lamp.round();
    assert_eq!(lamp.read(BACK), "old writer");
    assert!(!lamp.exists(PREV));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("is put back (its back failed)")),
        "{:?}",
        lamp.said
    );
}

#[test]
fn a_refreshed_writer_whose_back_ended_well_since_is_proved_and_its_prev_removed() {
    let mut lamp = refreshed();
    let done = writer_swap::done(&lamp.records()).unwrap();
    writer_swap::note_back(&lamp.records(), b"lamp-update 1", done.at_unix_ms + 1).unwrap();
    lamp.round();
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert!(!lamp.exists(PREV));
    // A `back` that didn't fail: its start is never asked.
    assert!(!lamp.calls().contains(&"back began".to_owned()));
    assert!(!writer_swap::unproven(&lamp.root, &lamp.records()));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("has proved itself")),
        "{:?}",
        lamp.said
    );
}

#[test]
fn the_writers_unit_is_never_taken_for_a_part_so_update_current_moves_only_by_a_self_switch() {
    let mut lamp = refreshed();
    let before = lamp.own_build();
    product_build_with_updater(&mut lamp, 2, "lamp-update 2");
    lamp.round();
    // The parts switched; update/current did not move as a part's link.
    assert_eq!(lamp.own_build(), before);
    assert!(
        !lamp
            .calls()
            .contains(&format!("restart {}", writer_unit::UNIT))
    );
}

#[test]
fn no_switch_of_lamp_updates_own_leans_on_a_writer_not_proved_yet() {
    let mut lamp = refreshed();
    product_build_with_updater(&mut lamp, 2, "lamp-update 2");
    let outcome = lamp.round();
    assert!(
        !matches!(outcome, Outcome::SelfSwitched { .. }),
        "{outcome:?}"
    );
    assert!(lamp.pending().is_none());
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("own switch waits: the settings writer")),
        "{outcome:?} {:?}",
        lamp.said.iter().rev().take(3).collect::<Vec<_>>()
    );
}

#[test]
fn a_new_writer_whose_first_apply_fails_is_put_back_after_that_apply() {
    let (mut lamp, _) = lamp_with_settings();
    // update/current names the lamp-update that runs; an older writer is at
    // the fixed path.
    let hash = sha("lamp-update 1");
    let folder = lamp.root.join(format!("opt/lampOS/update/{hash}"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("lamp-update"), "lamp-update 1").unwrap();
    std::os::unix::fs::symlink(&hash, lamp.root.join("opt/lampOS/update/current")).unwrap();
    let back = lamp.root.join(BACK.trim_start_matches('/'));
    fs::create_dir_all(back.parent().unwrap()).unwrap();
    fs::write(&back, "old writer").unwrap();
    lamp.config.writer_from = Some(writer_swap::Running::new(b"lamp-update 1".to_vec()));
    let (root, records) = (lamp.root.clone(), lamp.records());
    lamp.systemd.writer = Some(Box::new(move || {
        writer_swap::unit_run(
            &root,
            &records,
            b"lamp-update 1",
            &pai_update::records::unix_ms,
            &mut |path: &Path| Ok(fixed_copy::answer(&sha256_hex(&fs::read(path).unwrap()))),
        )
        .map(|_| ())
    }));
    // The new writer's first apply fails before it writes anything.
    lamp.systemd.applier = Some(Box::new(|| {
        Err("lamp-update-apply.service: exit status: 1".into())
    }));
    publish_settings(
        &mut lamp,
        2,
        vec![Setting::new(CONTROLS_JSON, "controls 2")],
    );
    let outcome = lamp.round();
    assert!(
        matches!(outcome, Outcome::RolledBack { sequence: 2, .. }),
        "{outcome:?}"
    );
    assert_eq!(lamp.read(BACK), "old writer");
    assert!(!lamp.exists(PREV));
    assert_eq!(lamp.read(CONTROLS_JSON), "controls 1");
    let said = |text: &str| lamp.said.iter().position(|line| line.contains(text));
    let (refreshed, put_back) = (
        said("the settings writer is now build"),
        said("is put back (its first apply failed)"),
    );
    assert!(refreshed.is_some() && put_back.is_some(), "{:?}", lamp.said);
    assert!(refreshed < put_back);
    // lamp-06c1's state (#5539): the copy before is the writer again, and
    // this lamp-update runs. The failure was the build's, not the writer's:
    // a later build with settings to write, `store.env` among them, has the
    // writer refreshed again and is taken.
    let done = writer_swap::done(&lamp.records()).unwrap();
    assert_eq!(done.build, sha("old writer"));
    assert_ne!(done.put_back, Some(sha("lamp-update 1")), "{done:?}");
    let (root, records, key) = (lamp.root.clone(), lamp.records(), lamp.config.key);
    lamp.systemd.applier = Some(Box::new(move || {
        apply::run(&root, &records, &key, &mut |_| Ok(()), &mut |_| {})
    }));
    // lamp_with_settings models a legacy installation and signs a
    // legacy manifest. Its Store path stays in that same generation.
    let store = "/etc/lampOS/skills/store.env";
    let on = "LAMP_SKILLS_STORE=on\n";
    publish_settings(
        &mut lamp,
        3,
        vec![
            Setting::new(CONTROLS_JSON, "controls 3"),
            Setting::new(store, on),
        ],
    );
    let outcome = lamp.round();
    assert_eq!(outcome, Outcome::Switched(3), "{:?}", lamp.said);
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert_eq!(lamp.read(PREV), "old writer");
    assert_eq!(lamp.read(CONTROLS_JSON), "controls 3");
    assert_eq!(lamp.read(store), on);
}

/// A writer put back after its own `back` failed stays put back: a build
/// with `store.env` to write waits for a newer lamp-update, and says why
/// (#5539).
#[test]
fn a_build_waiting_on_a_writer_put_back_for_good_says_it_waits_for_a_newer_lamp_update() {
    let mut lamp = refreshed();
    lamp.systemd.units.insert(
        writer_swap::BACK_UNIT.into(),
        Running {
            active: "failed".into(),
            sub: "failed".into(),
            ..Running::default()
        },
    );
    lamp.round();
    assert_eq!(lamp.read(BACK), "old writer");
    lamp.systemd.calls.borrow_mut().clear();
    lamp.config.settings = true;
    let mut build = product_build(&mut lamp, 2);
    build.settings = vec![Setting::new(manifest::STORE_ENV, "PAI_SKILLS_STORE=on\n")];
    needing(&mut lamp, build, pai_update::rollout::LEVEL);
    let outcome = lamp.round();
    assert!(
        matches!(&outcome, Outcome::Refused(why) if why.contains("put back as the settings writer for good")
            && why.contains("waiting for a newer lamp-update")),
        "{outcome:?}"
    );
    assert!(!started_writer(&lamp), "{:?}", lamp.calls());
}

/// A far jump (#3689's climb meeting the Store's switch file): a lamp on an
/// older updater, whose writer is that updater, meets first a build that
/// needs the rollout updater and changes the shipped `store.env` bytes.
/// The climbed updater confirms by its dry round, which writes nothing and
/// so is never held for the writer; the next round, which applies,
/// refreshes the writer to it and switches to the build. From the 7071
/// image's updater (5) and the 9497 image's (9).
#[test]
fn an_updater_climbed_to_a_build_writing_store_env_confirms_then_refreshes_the_writer_and_switches()
{
    for from in [5, manifest::STORE_ENV_UPDATER - 1] {
        far_jump_from(from);
    }
}

fn far_jump_from(updater: u64) {
    let mut lamp = Lamp::installed_switching_itself();
    lamp.config.updater = updater;
    lamp.config.settings = true;
    let first = lamp.own_build();
    let back = lamp.root.join(BACK.trim_start_matches('/'));
    fs::create_dir_all(back.parent().unwrap()).unwrap();
    fs::write(&back, "lamp-update 1").unwrap();
    let installed = lamp.read(manifest::STORE_ENV);
    let on = "PAI_SKILLS_STORE=on\n";
    assert_ne!(installed, on);
    let (root, records) = (lamp.root.clone(), lamp.records());
    let key = lamp.config.key;
    lamp.systemd.applier = Some(Box::new(move || {
        apply::run(&root, &records, &key, &mut |_| Ok(()), &mut |_| {})
    }));
    let mut build = product_build_with_updater(&mut lamp, 2, "lamp-update 17");
    build.settings = vec![Setting::new(manifest::STORE_ENV, on)];
    needing(&mut lamp, build, pai_update::rollout::LEVEL);
    let next = sha("lamp-update 17");
    assert_eq!(
        lamp.round(),
        Outcome::Climbs {
            sequence: 2,
            needed: pai_update::rollout::LEVEL,
            from: first,
            to: next.clone()
        },
        "from updater {updater}: {:?}",
        lamp.said
    );
    assert_eq!(lamp.read(BACK), "lamp-update 1");

    // The rollout updater runs: its writer is still the older updater.
    lamp.config.updater = pai_update::rollout::LEVEL;
    lamp.config.writer_from = Some(writer_swap::Running::new(b"lamp-update 17".to_vec()));
    let (root, records) = (lamp.root.clone(), lamp.records());
    lamp.systemd.writer = Some(Box::new(move || {
        writer_swap::unit_run(
            &root,
            &records,
            b"lamp-update 17",
            &pai_update::records::unix_ms,
            &mut |path: &Path| Ok(fixed_copy::answer(&sha256_hex(&fs::read(path).unwrap()))),
        )
        .map(|_| ())
    }));
    assert_eq!(
        lamp.confirm(&next),
        own::Confirm::Confirmed,
        "from updater {updater}: {:?}",
        lamp.said
    );
    assert_eq!(lamp.read(BACK), "lamp-update 1");

    assert_eq!(
        lamp.round(),
        Outcome::Switched(2),
        "from updater {updater}: {:?}",
        lamp.said
    );
    assert_eq!(lamp.read(BACK), "lamp-update 17");
    assert_eq!(lamp.read(manifest::STORE_ENV), on);
    assert_eq!(lamp.own_build(), next);
}

/// The build's lampos SDK, as the lamp names it (#7415).
const SDK_CLIENT: &str = "/usr/local/lib/pai/sdk-python/lampos/client.py";

fn started_sdk(lamp: &Lamp) -> bool {
    lamp.calls()
        .iter()
        .any(|call| call == "start pai-sdk-refresh.service")
}

/// A lamp whose writer is this lamp-update already and whose SDK is an older build's: every file there,
/// `client.py` with older bytes (lamp-0c89 on 14420, 19 Nov: its SDK of 18 Nov 07:13, no `connect_app`).
fn older_sdk() -> Lamp {
    let mut lamp = refreshed();
    // Its `back` ended well since: the next round proves it, and the writer is this build's for good.
    let done = writer_swap::done(&lamp.records()).unwrap();
    writer_swap::note_back(&lamp.records(), b"lamp-update 1", done.at_unix_ms + 1).unwrap();
    lamp.round();
    assert!(!writer_swap::unproven(&lamp.root, &lamp.records()));
    // Proving the recovery writer and staging the admitted product SDK
    // are separate requests under different systemd permissions.
    lamp.round();
    assert!(started_sdk(&lamp), "{:?}", lamp.calls());
    assert!(pai_update::sdk_tree::present(&lamp.root));
    fs::write(
        lamp.root.join(SDK_CLIENT.trim_start_matches('/')),
        "class Lamp: pass\n",
    )
    .unwrap();
    assert!(!pai_update::sdk_tree::present(&lamp.root));
    lamp.systemd.calls.borrow_mut().clear();
    lamp.said.clear();
    lamp
}

/// #7415: the SDK followed a build only when the Hermes one-shot ran, so a lamp without it (OpenClaw by
/// default) kept its first SDK. Now a round whose writer is this build already has the product SDK unit put
/// the build's SDK in place, exactly its files, and a second round asks nothing more.
#[test]
fn a_round_puts_this_builds_sdk_over_an_older_one_and_a_second_round_changes_nothing() {
    let mut lamp = older_sdk();
    let done_before = lamp.read("/var/lib/lampos-update/writer-refresh.done");
    lamp.round();
    assert!(started_sdk(&lamp), "{:?}", lamp.calls());
    assert!(pai_update::sdk_tree::present(&lamp.root));
    assert!(lamp.read(SDK_CLIENT).contains("def connect_app"));
    assert!(
        lamp.said.iter().any(|line| line
            .starts_with("the build's lampos SDK is written at /usr/local/lib/pai/sdk-python")),
        "{:?}",
        lamp.said
    );
    // The writer is left as it is, and its own record too.
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert!(!lamp.exists(PREV));
    assert_eq!(
        lamp.read("/var/lib/lampos-update/writer-refresh.done"),
        done_before
    );
    assert!(!lamp.exists("/var/lib/lampos-update/writer-refresh.request"));
    // A second round: the SDK is this build's, so nothing is asked.
    lamp.systemd.calls.borrow_mut().clear();
    lamp.round();
    assert!(!started_sdk(&lamp), "{:?}", lamp.calls());
    assert!(!started_writer(&lamp), "{:?}", lamp.calls());
}

/// No Hermes on this lamp, and no agent at all: the SDK still follows the build (an OpenClaw-default layout,
/// whose Hermes one-shot never runs).
#[test]
fn a_lamp_with_no_hermes_gets_the_builds_sdk_too() {
    let mut lamp = older_sdk();
    assert!(!lamp.exists("/usr/local/bin/hermes"));
    fs::remove_dir_all(lamp.root.join("usr/local/lib/pai/sdk-python")).unwrap();
    lamp.round();
    assert!(started_sdk(&lamp), "{:?}", lamp.calls());
    assert!(pai_update::sdk_tree::present(&lamp.root));
}

/// A standalone image has no product target and still gets its SDK
/// directly with the writer. A product requires its own sandbox.
#[test]
fn a_writer_refreshed_brings_the_builds_sdk_with_it() {
    let mut lamp = lamp();
    // A standalone image has neither a product target nor its slice.
    fs::remove_file(lamp.root.join("etc/systemd/system/pai.target")).unwrap();
    fs::remove_file(lamp.root.join("etc/systemd/system/lampos.slice")).unwrap();
    assert!(!pai_update::sdk_tree::present(&lamp.root));
    lamp.round();
    assert_eq!(lamp.read(BACK), "lamp-update 1");
    assert!(pai_update::sdk_tree::present(&lamp.root));
    assert!(!started_sdk(&lamp));
}

#[test]
fn refreshing_the_recovery_writer_does_not_stage_the_product_sdk() {
    let mut lamp = lamp();
    lamp.round();
    assert!(started_writer(&lamp));
    assert!(!started_sdk(&lamp));
    assert!(!pai_update::sdk_tree::present(&lamp.root));
}

/// A unit that cannot run leaves the older SDK and the writer as they are, says so, and takes its request
/// back.
#[test]
fn an_sdk_the_unit_cannot_write_is_said_and_its_request_taken_back() {
    let mut lamp = older_sdk();
    lamp.systemd.writer = None;
    lamp.round();
    assert!(!pai_update::sdk_tree::present(&lamp.root));
    assert!(!lamp.exists("/var/lib/lampos-update/writer-refresh.request"));
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with("the build's lampos SDK is not written")),
        "{:?}",
        lamp.said
    );
    assert_eq!(lamp.read(BACK), "lamp-update 1");
}

#[test]
fn legacy_product_never_refreshes_writer_or_installs_parts_before_migration() {
    let mut lamp = lamp();
    let units = lamp.root.join("etc/systemd/system");
    fs::rename(units.join("pai.target"), units.join("lampos.target")).unwrap();
    let before = parts_files(&lamp);
    let state = lamp.state();
    product_build_with_updater(&mut lamp, 2, "lamp-update 1");
    for _ in 0..2 {
        assert!(matches!(lamp.round(), Outcome::Refused(_)));
        assert!(lamp.calls().is_empty(), "{:?}", lamp.calls());
        assert_eq!(lamp.read(BACK), "old writer");
        assert_eq!(lamp.state(), state);
        assert_eq!(parts_files(&lamp), before);
    }
}

/// Alex and Nova (#9961 c7847636256): a writer refreshed while the new OS
/// ran, then a return to the old OS, where every round is the updater's
/// only (no refresh). Its `back` ended well since: the round still takes
/// it as proved, so the updater's own switch no longer waits on it for
/// ever. One whose `back` failed is put back the same way. Never a refresh.
#[test]
fn a_writer_refreshed_before_a_return_is_judged_on_the_old_os_too() {
    for back_failed in [false, true] {
        let mut lamp = refreshed();
        let units = lamp.root.join("etc/systemd/system");
        fs::rename(units.join("pai.target"), units.join("lampos.target")).unwrap();
        if back_failed {
            lamp.systemd.units.insert(
                writer_swap::BACK_UNIT.into(),
                Running {
                    active: "failed".into(),
                    sub: "failed".into(),
                    ..Running::default()
                },
            );
        } else {
            let done = writer_swap::done(&lamp.records()).unwrap();
            writer_swap::note_back(&lamp.records(), b"lamp-update 1", done.at_unix_ms + 1).unwrap();
        }
        assert!(matches!(lamp.round(), Outcome::Refused(_)));
        assert!(!lamp.exists(PREV));
        assert!(!writer_swap::unproven(&lamp.root, &lamp.records()));
        let (writer, said) = if back_failed {
            ("old writer", "is put back (its back failed)")
        } else {
            ("lamp-update 1", "has proved itself")
        };
        assert_eq!(lamp.read(BACK), writer);
        assert!(
            lamp.said.iter().any(|line| line.contains(said)),
            "{:?}",
            lamp.said
        );
        // Judged, never refreshed: the next round asks the writer nothing.
        lamp.systemd.calls.borrow_mut().clear();
        lamp.round();
        assert!(!started_writer(&lamp), "{:?}", lamp.calls());
    }
}
