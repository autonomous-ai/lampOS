//! A reminder falls due while the Schedule writer is fenced. Reopen the
//! actual SQLite store on both sides of a switch and a subsequent return.
use super::{commit, pin_graph, prepare, reverse, tests::image, withdraw};
use pai_msgs::{ClockStamp, ScheduleDue};
use pai_schedule::{
    engine::Engine,
    protocol::{Guard, Request},
    store::Store,
    time::{ClockSample, When},
};
use std::{fs, os::unix::fs::MetadataExt, path::Path};

const ORIGINAL: &str = "0123456789abcdef0123456789abcdef";

fn clock(ms: u64) -> ClockSample {
    ClockSample {
        // 08:00 UTC on 14 October 2026.
        unix_ms: 1_791_964_800_000 + ms as i64,
        boot_ms: ms,
        boot_id: "same-boot".into(),
        wall_trusted: true,
    }
}

fn open(path: &Path, at: &ClockSample, seed: &str) -> Engine<Store> {
    let disk = Store::open(path).unwrap();
    let engine = Engine::open(disk, "Etc/UTC", at, seed).unwrap();
    assert_eq!(engine.store_id(), ORIGINAL);
    engine
}

fn guard(engine: &Engine<Store>, id: &str) -> Guard {
    Guard {
        store_id: engine.store_id().into(),
        revision: engine.revision(),
        request_id: id.into(),
    }
}

fn due(engine: &mut Engine<Store>, now: &ClockSample) -> ScheduleDue {
    engine.tick(now).unwrap();
    engine.due(
        now,
        ClockStamp {
            clock_id: now.boot_id.clone(),
            at_us: now.boot_ms * 1000,
            sequence: 1,
        },
        true,
    )
}

#[test]
fn reminder_due_during_move_survives_restart_and_stays_acknowledged_on_return() {
    let (_temp, root) = image();
    let old = root.join("var/lib/lampos-schedule/store");
    let new = root.join("var/lib/pai-schedule/store");
    fs::create_dir(old.parent().unwrap()).unwrap();
    let mut schedule = open(&old, &clock(0), ORIGINAL);
    schedule.tick(&clock(0)).unwrap();
    let reply = schedule
        .answer(
            Request::Set {
                guard: guard(&schedule, "set"),
                person: None,
                text: "Water the plant".into(),
                when: When::At {
                    time: "08:10".into(),
                    day: None,
                    zone: None,
                    fold: None,
                },
            },
            &clock(0),
        )
        .unwrap();
    let id = reply["id"].as_u64().unwrap();
    assert_eq!(due(&mut schedule, &clock(590_000)).pending, 0);
    drop(schedule);
    let inode = |dir: &Path| fs::metadata(dir.join("schedule.sqlite3")).unwrap().ino();
    let original = inode(&old);

    prepare(&root, 17, 0).unwrap();
    pin_graph(&root, 17, "graph".into()).unwrap();
    commit(&root, 17).unwrap();
    // The old name is the move's link to the renamed store (#9961).
    let link = old.parent().unwrap().symlink_metadata().unwrap();
    assert!(link.is_symlink());
    assert_eq!(inode(&new), original);
    // A different seed must never turn a missing store into a passing test.
    let seed = "abcdef0123456789abcdef0123456789";
    for ms in [660_000, 670_000] {
        let now = clock(ms);
        let mut schedule = open(&new, &now, seed);
        let report = due(&mut schedule, &now);
        assert_eq!(report.pending, 1);
        let notice = report.oldest.unwrap();
        assert_eq!((notice.id, notice.delivery), (id, 1));
        assert!(notice.late);
        assert_eq!(notice.late_by_ms, Some(ms - 600_000));
        if ms == 670_000 {
            schedule
                .answer(
                    Request::Ack {
                        guard: guard(&schedule, "ack"),
                        id,
                        delivery: notice.delivery,
                    },
                    &now,
                )
                .unwrap();
            assert_eq!(due(&mut schedule, &now).pending, 0);
        }
    }
    reverse::run(&root, 17, false, |_| Ok(())).unwrap();
    withdraw(&root, 17, Some(|| Ok(()))).unwrap();
    assert!(!new.try_exists().unwrap());
    assert_eq!(inode(&old), original);
    let now = clock(680_000);
    let mut returned = open(&old, &now, seed);
    assert_eq!(due(&mut returned, &now).pending, 0);
    assert_eq!(returned.counts(&now), (0, 0, 0));
}
/// Case 8 B on the kept-move rule (#11546, #11555): a reminder due inside the
/// switch is heard once. The move is kept after the new OS starts, so the
/// store stays moved; a restart before the ack brings back the same notice,
/// never a second delivery, and after the ack nothing is due again, through
/// the new name or the old name's link.
#[test]
fn case_8b_reminder_due_inside_a_kept_switch_is_heard_once() {
    let (_temp, root) = image();
    let old = root.join("var/lib/lampos-schedule/store");
    let new = root.join("var/lib/pai-schedule/store");
    fs::create_dir(old.parent().unwrap()).unwrap();
    let mut schedule = open(&old, &clock(0), ORIGINAL);
    schedule.tick(&clock(0)).unwrap();
    let reply = schedule
        .answer(
            Request::Set {
                guard: guard(&schedule, "set"),
                person: None,
                text: "Water the plant".into(),
                when: When::At {
                    time: "08:10".into(),
                    day: None,
                    zone: None,
                    fold: None,
                },
            },
            &clock(0),
        )
        .unwrap();
    let id = reply["id"].as_u64().unwrap();
    // Not yet due when the fence closes the old Schedule.
    assert_eq!(due(&mut schedule, &clock(590_000)).pending, 0);
    drop(schedule);

    // The switch moves the store while the reminder falls due (08:10).
    prepare(&root, 17, 0).unwrap();
    pin_graph(&root, 17, "graph".into()).unwrap();
    commit(&root, 17).unwrap();
    assert!(old.parent().unwrap().symlink_metadata().unwrap().is_symlink());

    // The new OS starts (the move is kept from here): one notice, delivery 1,
    // late by the switch. A restart or cut before the ack (the kept-move
    // rule's case) shows the same notice again, never a second delivery.
    let seed = "abcdef0123456789abcdef0123456789";
    for ms in [660_000, 661_000, 700_000] {
        let now = clock(ms);
        let mut schedule = open(&new, &now, seed);
        let report = due(&mut schedule, &now);
        assert_eq!(report.pending, 1, "at {ms}");
        let notice = report.oldest.unwrap();
        assert_eq!((notice.id, notice.delivery), (id, 1), "at {ms}");
        assert!(notice.late);
        assert_eq!(notice.late_by_ms, Some(ms - 600_000));
    }
    // Heard: acknowledged once.
    let now = clock(705_000);
    let mut schedule = open(&new, &now, seed);
    let notice = due(&mut schedule, &now).oldest.unwrap();
    assert_eq!((notice.id, notice.delivery), (id, 1));
    schedule
        .answer(
            Request::Ack {
                guard: guard(&schedule, "ack"),
                id,
                delivery: notice.delivery,
            },
            &now,
        )
        .unwrap();
    drop(schedule);
    // Kept: no return runs. Later restarts, through the new name or the
    // old name's link, find nothing due.
    for (path, ms) in [(&new, 710_000), (&old, 720_000), (&new, 3_600_000)] {
        let now = clock(ms);
        let mut schedule = open(path, &now, seed);
        assert_eq!(due(&mut schedule, &now).pending, 0, "{} at {ms}", path.display());
        assert_eq!(schedule.counts(&now).0, 0, "{} at {ms}", path.display());
    }
    assert!(new.try_exists().unwrap());
}
