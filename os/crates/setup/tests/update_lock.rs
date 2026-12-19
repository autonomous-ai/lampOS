//! Setup's helpers under lamp-update's lock (#4490, #4485, the app's restart
//! and shutdown, pai-control's developer setting), in a binary of their
//! own. Each test lets go of the lock and has it taken again at once, by
//! itself or by the helper. In the `it`
//! binary, that second take failed now and then with "another lamp-update is
//! at work" (the `change::` set failed 3 of 4 runs on this Mac for
//! Reviewer-two and 4 of 4 for Tests, #3997, 30 Oct). Third measured why
//! (13:57): macOS's `flock(LOCK_EX|LOCK_NB)` turned down a lock nobody held,
//! with no holder in `lsof`, while the binary's other tests were busy with
//! files, and never alone; with no test starting a process it still failed 8
//! of 10. Cargo runs
//! test binaries one at a time, so here they run with nothing beside them.
//! Lamps and CI are Linux, and ARM64 hasn't shown it.
#[path = "it/change_rig.rs"]
mod change_rig;

use change_rig::{NEXT, Root, S, Script};
use pai_msgs::Voice;
use pai_setup::change::{self, answer};
use pai_update::quiet::Heard;
use serde_json::json;
use std::{fs, path::PathBuf, sync::atomic::Ordering, time::Duration};

/// A zone's `pai-schedule` restart waits for the quiet and then for no
/// update at work, holding lamp-update's lock through the restart: a round
/// puts its build back when a unit it restarted changes process in its
/// watch (`updates.md` step 9). Free, the lock comes after the quiet; held
/// all along, given up at the bound with why; let go meanwhile, taken after
/// the quiet again.
#[test]
fn a_zone_restart_waits_for_no_update_and_holds_its_lock() {
    use std::{cell::RefCell, rc::Rc};
    let folder = std::env::temp_dir().join(format!(
        "lsc-unlocked-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let records = pai_update::records::Records::new(folder.clone());
    let resting =
        || -> Box<dyn Fn(u64) -> Vec<Heard>> { Box::new(|_| vec![Heard::State(Voice::Resting)]) };
    // No update: the lock after 45 s of quiet, held while the caller acts.
    let mut ears = Script {
        now: 0,
        at: resting(),
    };
    let held = change::quiet_and_unlocked(
        &mut ears,
        &records,
        pai_update::quiet::QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 45 * S);
    assert!(records.lock().is_err());
    drop(held);
    // An update holding it all along: given up at the bound, with why.
    let update = records.lock().unwrap();
    let mut ears = Script {
        now: 0,
        at: resting(),
    };
    let Err(why) = change::quiet_and_unlocked(
        &mut ears,
        &records,
        pai_update::quiet::QUIET,
        Duration::from_secs(120),
    ) else {
        panic!("taken while an update held it");
    };
    assert!(why.contains("update"), "{why}");
    assert!(ears.now >= 120 * S, "{}", ears.now);
    // Let go at 70 s: quiet at 45 s, the lock held, looked at again 10 s
    // later after another 45 s of quiet, at 100 s.
    let update = Rc::new(RefCell::new(Some(update)));
    let letting = Rc::clone(&update);
    let mut ears = Script {
        now: 0,
        at: Box::new(move |now| {
            if now >= 70 * S {
                letting.borrow_mut().take();
            }
            vec![Heard::State(Voice::Resting)]
        }),
    };
    let held = change::quiet_and_unlocked(
        &mut ears,
        &records,
        pai_update::quiet::QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 100 * S);
    assert!(update.borrow().is_none());
    drop(held);
    let _ = fs::remove_dir_all(folder);
}

/// The app's restart and shutdown (#2193, #3697): off, refused as every
/// change is; on, answered first, holding lamp-update's lock to act on;
/// refused with why while an update holds it, and nothing to act on. A
/// line that asks neither is a change, not a power request.
#[test]
fn a_restart_or_shutdown_is_answered_first_and_refused_under_an_update() {
    use pai_keeper::restart::{INSTALLING, REQUEST, SHUTDOWN_REQUEST};
    let folder = std::env::temp_dir().join(format!(
        "lsc-power-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let records = pai_update::records::Records::new(folder.clone());
    assert!(change::power(r#"{"person_name":"Lan"}"#, true, &records).is_none());
    assert!(change::power(r#"{"shutdown":"machine"}"#, true, &records).is_none());
    for (line, power, done) in [
        (REQUEST, change::Power::Restart, json!({"restarting": true})),
        (
            SHUTDOWN_REQUEST,
            change::Power::Shutdown,
            json!({"shutting_down": true}),
        ),
    ] {
        let (asked, reply, lock) = change::power(line, false, &records).unwrap();
        assert_eq!(asked, power);
        assert_eq!(reply, json!({"refused": change::OFF}));
        assert!(lock.is_none());
        let held = records.lock().unwrap();
        let (_, reply, lock) = change::power(line, true, &records).unwrap();
        assert_eq!(reply, json!({ "refused": INSTALLING }), "{line}");
        assert!(lock.is_none());
        drop(held);
        let (_, reply, lock) = change::power(line, true, &records).unwrap();
        assert_eq!(reply, json!({ "done": done }), "{line}");
        // Held while it acts: an update that starts meanwhile can't have it.
        assert!(lock.is_some());
        assert!(records.lock().is_err());
    }
    let _ = fs::remove_dir_all(folder);
}

/// A clock for `answer_holding` under which nothing lets go of the lock.
fn idle() -> Script {
    Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    }
}

/// Fourth's P2 on #4485: a language takes lamp-update's lock before it is
/// written. Held past the wait, it is refused with words that fit an update
/// and a change before it alike (#5394), and the file is untouched;
/// otherwise the lock is held for the voice's restart and let go after it,
/// and the same language again holds none.
#[test]
fn a_language_takes_the_update_lock_before_it_is_written() {
    let root = Root::new();
    let config = root.config();
    let records = pai_update::records::Records::new(root.0.join("update"));
    let held = records.lock().unwrap();
    let mut ears = idle();
    let (reply, done, lock) =
        change::answer_holding(r#"{"language": "ja"}"#, &config, true, &records, &mut ears);
    assert_eq!(reply, json!({ "refused": change::STILL_APPLYING }));
    assert_eq!(
        ears.now,
        change::CLOSE_LOCK_MOST.as_millis() as u64,
        "waited first"
    );
    assert!(done.is_none() && lock.is_none());
    assert!(!config.language.exists(), "nothing written");
    // Other changes don't wait on it.
    let mut ears = idle();
    let (reply, _, lock) = change::answer_holding(
        r#"{"person_name": "Lan"}"#,
        &config,
        true,
        &records,
        &mut ears,
    );
    assert_eq!(reply, json!({"done": {"name": "Lan"}}));
    assert!(lock.is_none());
    assert_eq!(ears.now, 0);
    drop(held);
    let (reply, done, lock) = change::answer_holding(
        r#"{"language": "ja"}"#,
        &config,
        true,
        &records,
        &mut idle(),
    );
    assert_eq!(reply, json!({"done": {"language": "ja"}}));
    assert!(done.unwrap().restart_voice);
    assert!(lock.is_some(), "held through the restart");
    assert!(records.lock().is_err(), "no update starts meanwhile");
    drop(lock);
    assert!(records.lock().is_ok(), "let go after the restart");
    let (_, done, lock) = change::answer_holding(
        r#"{"language": "ja"}"#,
        &config,
        true,
        &records,
        &mut idle(),
    );
    assert!(!done.unwrap().restart_voice);
    assert!(lock.is_none());
    assert!(records.lock().is_ok(), "the same language holds nothing");
    // A bad language under no update: refused, nothing held.
    let (reply, _, lock) = change::answer_holding(
        r#"{"language": "de"}"#,
        &config,
        true,
        &records,
        &mut idle(),
    );
    assert_eq!(
        reply,
        json!({"refused": "language must be one of en, vi, ja, zh, ko, fr, da, es"})
    );
    assert!(lock.is_none());
    assert_eq!(fs::read_to_string(&config.language).unwrap(), "ja\n");
}

/// #5394, seen on a lamp: a voice change held the lock 38 s while the voice
/// came to rest, and the changes made meanwhile were refused as if an update
/// were installing. One made while the last one holds it waits for it and
/// then applies, so the app hears `success`.
#[test]
fn a_change_made_while_the_last_one_holds_the_lock_waits_and_applies() {
    use std::{cell::RefCell, rc::Rc};
    let root = Root::new();
    let config = root.config();
    let records = pai_update::records::Records::new(root.0.join("update"));
    let (_, done, first) = change::answer_holding(
        r#"{"voice": "Kanna"}"#,
        &config,
        true,
        &records,
        &mut idle(),
    );
    assert!(done.unwrap().restart_voice);
    assert!(first.is_some());
    // The first change's voice rests and restarts 3 s into the second's wait.
    let first = Rc::new(RefCell::new(first));
    let letting = Rc::clone(&first);
    let mut ears = Script {
        now: 0,
        at: Box::new(move |now| {
            if now >= 3 * S {
                letting.borrow_mut().take();
            }
            Vec::new()
        }),
    };
    let (reply, done, second) = change::answer_holding(
        r#"{"character": "calm"}"#,
        &config,
        true,
        &records,
        &mut ears,
    );
    assert_eq!(ears.now, 3 * S);
    assert!(first.borrow().is_none());
    assert!(reply.get("done").is_some(), "{reply}");
    assert!(done.unwrap().restart_voice);
    assert!(second.is_some(), "held through its own restart");
    assert_eq!(
        fs::read_to_string(change::beside_language(&config, "character")).unwrap(),
        "calm\n"
    );
}

fn records_folder(name: &str) -> (PathBuf, pai_update::records::Records) {
    let folder = std::env::temp_dir().join(format!(
        "lsc-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    (folder.clone(), pai_update::records::Records::new(folder))
}

/// systemd as the test sees it: each call, and whether lamp-update's lock
/// was held when it came; `stop` fails when told to.
struct Units<'a> {
    records: &'a pai_update::records::Records,
    calls: Vec<(String, bool)>,
    stop_fails: bool,
}

impl change::Systemd for Units<'_> {
    fn active(&mut self, _unit: &str) -> Result<bool, String> {
        Ok(true)
    }

    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        let held = self.records.lock().is_err();
        self.calls.push((args.join(" "), held));
        if self.stop_fails && (args[0] == "stop" || args[0] == "restart") {
            return Err("exit status: 1".into());
        }
        Ok(())
    }
}

/// lamp-update's lock alone, no quiet: a voice that never rests does not
/// hold it back; looked for every `every`, given up at the bound.
#[test]
fn control_waits_only_for_the_update_lock() {
    let (folder, records) = records_folder("ctl-unlocked");
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Speaking), Heard::Speech]),
    };
    let held = change::unlocked(
        &mut ears,
        &records,
        change::UPDATE_LOOK_EVERY,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 0);
    drop(held);
    let update = records.lock().unwrap();
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let Err(why) = change::unlocked(&mut ears, &records, S_1, Duration::from_secs(8)) else {
        panic!("taken while an update held it");
    };
    assert!(why.contains("update"), "{why}");
    assert_eq!(ears.now, 8 * S);
    drop(update);
    let _ = fs::remove_dir_all(folder);
}

const S_1: Duration = Duration::from_secs(1);

/// Off with the drop-in there: lamp-update's lock taken, the drop-in
/// removed, reload and restart under it (a restart, not a stop: pai-control
/// comes back with the door shut and goes on serving the voice's yes records,
/// skill runs and apps), and only then the reply (returned once they ran); a
/// restart that fails is said, never claimed closed. Off
/// with none there is answered as any change, with no systemctl.
#[test]
fn off_holds_the_update_lock_and_restarts_before_the_reply() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("ctl-off");
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let off = r#"{"control": false}"#;
    // None there: still selected under the lock, but no service work.
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(reply, json!({"done": {"on": false}}));
    assert!(!done.unwrap().restart_control);
    assert!(units.calls.is_empty());
    answer(r#"{"control": true}"#, &config, true);
    // Without --enable, not this path either.
    assert!(
        change::close_before_answer(off, &config, false, &records, &mut ears, &mut units).is_none()
    );
    // An unchanged On is handled here too, without restarting.
    assert!(
        change::close_before_answer(
            r#"{"control": true}"#,
            &config,
            true,
            &records,
            &mut ears,
            &mut units
        )
        .is_some()
    );
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    // The reply exists only now, after both calls, each under the lock.
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart pai-control.service".to_owned(), true)
        ]
    );
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    let done = done.unwrap();
    assert!(!done.restart_control && !done.restart_schedule);
    assert!(!config.control_dropin.exists());
    // Let go once answered.
    drop(records.lock().unwrap());
    // A restart that fails: still answered, saying the door may stay open.
    answer(r#"{"control": true}"#, &config, true);
    let mut failing = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: true,
    };
    let (reply, _) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut failing).unwrap();
    assert_eq!(
        reply,
        json!({"done": {"on": false, "closed": false, "note": change::CLOSE_MAY_STAY_OPEN}})
    );
    assert!(!config.control_dropin.exists());
    let _ = fs::remove_dir_all(folder);
}

/// Off while an update holds the lock past about 8 s: refused, the drop-in
/// left in place, systemd not asked.
#[test]
fn off_while_an_update_holds_the_lock_refuses_and_keeps_the_drop_in() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("ctl-busy");
    answer(r#"{"control": true}"#, &config, true);
    let update = records.lock().unwrap();
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, done) = change::close_before_answer(
        r#"{"control": false}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert_eq!(reply, json!({"refused": change::CLOSE_INSTALLING}));
    assert_eq!(
        change::CLOSE_INSTALLING,
        "an update is installing: try again in a few minutes"
    );
    assert!(done.is_none());
    assert!(units.calls.is_empty());
    assert_eq!(ears.now, 8 * S);
    assert_eq!(
        fs::read_to_string(&config.control_dropin).unwrap(),
        change::CONTROL_DROPIN_TEXT
    );
    drop(update);
    let _ = fs::remove_dir_all(folder);
}

/// The local agent off: closed before the answer too, as developer access
/// is. The lock first, then the agent's drop-in removed, reload and a
/// restart (the developer door stays, so the unit runs on) under it, and
/// only then the reply; a restart that fails is said, never claimed closed;
/// an update holding the lock refuses it and keeps the drop-in; with
/// developer access off as well the unit is restarted too. Developer access off
/// takes the agent's drop-in with it.
#[test]
fn the_agent_off_is_closed_before_the_reply_and_developer_off_takes_it_too() {
    let root = Root::new();
    root.agent_ready();
    let config = root.config();
    let (folder, records) = records_folder("agent-off");
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let off = r#"{"local_agent": false}"#;
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    // Even an absent Off must wait for a return in progress.
    let update = records.lock().unwrap();
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(reply, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(done.is_none() && units.calls.is_empty());
    assert!(!config.agent_dropin.exists());
    drop(update);
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(reply, json!({"done": {"on": false}}));
    assert!(!done.unwrap().restart_control && units.calls.is_empty());

    // An enabling helper wins first. Off must observe its new file and
    // restart Control under the lock instead of replying with a stale no-op.
    let enabling = std::cell::RefCell::new(Some(records.lock().unwrap()));
    let path = config.agent_dropin.clone();
    let mut waiting = Script {
        now: 0,
        at: Box::new(move |_| {
            if enabling.borrow().is_some() {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, pai_msgs::local_agent::DROPIN_TEXT).unwrap();
                enabling.borrow_mut().take();
            }
            Vec::new()
        }),
    };
    let (reply, _) =
        change::close_before_answer(off, &config, true, &records, &mut waiting, &mut units)
            .unwrap();
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert!(!config.agent_dropin.exists());
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart pai-control.service".to_owned(), true)
        ]
    );
    units.calls.clear();
    answer(r#"{"control": true}"#, &config, true);
    answer(r#"{"local_agent": true}"#, &config, true);
    assert!(config.agent_dropin.exists());
    assert!(
        change::close_before_answer(
            r#"{"local_agent": true}"#,
            &config,
            true,
            &records,
            &mut ears,
            &mut units
        )
        .is_none()
    );
    // Held by an update: refused, kept, systemd not asked.
    let update = records.lock().unwrap();
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(reply, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(done.is_none() && units.calls.is_empty());
    assert!(config.agent_dropin.exists());
    drop(update);
    // Taken: the file gone, reload and restart under the lock, then the reply.
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart pai-control.service".to_owned(), true)
        ]
    );
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    let done = done.unwrap();
    assert!(!done.restart_control && !done.restart_schedule);
    assert!(!config.agent_dropin.exists());
    assert!(config.control_dropin.exists(), "the developer door stays");
    drop(records.lock().unwrap());
    // A restart that fails is not claimed closed.
    answer(r#"{"local_agent": true}"#, &config, true);
    let mut failing = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: true,
    };
    let (reply, _) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut failing).unwrap();
    assert_eq!(
        reply["done"]["closed"],
        json!(false),
        "a failed restart is said"
    );
    assert!(!config.agent_dropin.exists());
    // Developer access off takes the agent's drop-in with it, and restarts.
    answer(r#"{"local_agent": true}"#, &config, true);
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, _) = change::close_before_answer(
        r#"{"control": false}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert!(!config.control_dropin.exists() && !config.agent_dropin.exists());
    assert_eq!(units.calls[1].0, "restart pai-control.service");
    // A leftover agent drop-in with developer access off: off restarts too.
    fs::write(&config.agent_dropin, "x").unwrap();
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    drop(records.lock().ok());
    change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(units.calls[1].0, "restart pai-control.service");
    assert!(!config.agent_dropin.exists());
    // Developer off with only the agent's drop-in left (no developer one):
    // cleared, and the unit restarted.
    fs::write(&config.agent_dropin, "x").unwrap();
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    drop(records.lock().ok());
    let (reply, _) = change::close_before_answer(
        r#"{"control": false}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert!(!config.agent_dropin.exists());
    assert_eq!(units.calls[1].0, "restart pai-control.service");
    // A removal that fails (the agent's drop-in is a folder here) does not
    // leave the door open: the developer drop-in is still removed, the unit
    // stopped (never restarted), and the failure answered in words; the retry is on this path.
    answer(r#"{"control": true}"#, &config, true);
    fs::create_dir_all(config.agent_dropin.join("inside")).unwrap();
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    drop(records.lock().ok());
    let (reply, done) = change::close_before_answer(
        r#"{"control": false}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert!(
        reply["refused"]
            .as_str()
            .is_some_and(|why| why.starts_with("the change could not be saved")),
        "{reply}"
    );
    assert!(done.is_none());
    assert!(
        !config.control_dropin.exists(),
        "the developer drop-in went"
    );
    // A drop-in that could not be removed: the unit is STOPPED, never
    // restarted, or it would start with the door open again at once.
    assert_eq!(units.calls[1].0, "stop pai-control.service");
    // The words say the unit was stopped but comes back while a drop-in is there.
    assert!(
        reply["refused"]
            .as_str()
            .unwrap()
            .contains("pai-control was stopped for now"),
        "{reply}"
    );
    // The same removal failing and the stop failing too: both are said, the
    // stop failure is not swallowed.
    answer(r#"{"control": true}"#, &config, true);
    drop(records.lock().ok());
    let mut failing = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: true,
    };
    let (reply, _) = change::close_before_answer(
        r#"{"control": false}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut failing,
    )
    .unwrap();
    let why = reply["refused"].as_str().unwrap();
    assert!(
        why.starts_with("the change could not be saved") && why.contains("did not stop either"),
        "{reply}"
    );
    let _ = fs::remove_dir_all(&config.agent_dropin);
    let _ = fs::remove_dir_all(folder);
}

/// The accounts of a lamp, as a test has them: the group file is the rig's and
/// the user is a flag; every make is recorded and a
/// chosen one fails.
struct Accts {
    group_file: std::path::PathBuf,
    user: bool,
    calls: Vec<String>,
    fail: Option<&'static str>,
}

impl change::Accounts for Accts {
    fn has_group(&self, group: &str) -> bool {
        fs::read_to_string(&self.group_file).is_ok_and(|text| {
            text.lines()
                .any(|line| line.split(':').next() == Some(group))
        })
    }
    fn has_user(&self, _: &str) -> bool {
        self.user
    }
    fn make_group(&mut self, group: &str) -> Result<(), String> {
        self.calls.push(format!("group {group}"));
        if self.fail == Some("group") {
            return Err("groupadd: exit status: 9".into());
        }
        let mut text = fs::read_to_string(&self.group_file).unwrap_or_default();
        text.push_str(&format!("{group}:x:995:\n"));
        fs::write(&self.group_file, text).unwrap();
        Ok(())
    }
    fn make_user(&mut self, user: &str, group: &str) -> Result<(), String> {
        self.calls.push(format!("user {user} {group}"));
        if self.fail == Some("user") {
            return Err("useradd: exit status: 1".into());
        }
        self.user = true;
        Ok(())
    }
    fn make_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.calls.push(format!("folder {}", path.display()));
        fs::create_dir_all(path).unwrap();
        Ok(())
    }
}

#[test]
fn ready_agent_cannot_publish_during_return_and_rechecks_access_after_waiting() {
    let root = Root::new();
    root.agent_ready();
    let config = root.config();
    let records = pai_update::records::Records::new(root.0.join("update"));
    answer(r#"{"control": true}"#, &config, true);
    let on = r#"{"local_agent": true}"#;
    let mut accounts = Accts {
        group_file: config.agent_group_file.clone(),
        user: true,
        calls: Vec::new(),
        fail: None,
    };
    let held = records.lock().unwrap();
    let mut ears = idle();
    let (reply, done, lock) = change::answer_holding(on, &config, true, &records, &mut ears);
    assert_eq!(reply, json!({"refused": change::CLOSE_INSTALLING}));
    assert_eq!(ears.now, change::CLOSE_LOCK_MOST.as_millis() as u64);
    assert!(done.is_none() && lock.is_none() && !config.agent_dropin.exists());
    let waiting = std::cell::RefCell::new(Some(held));
    let developer = config.control_dropin.clone();
    let agent = config.agent_dropin.clone();
    let mut ears = Script {
        now: 0,
        at: Box::new(move |_| {
            if waiting.borrow().is_some() {
                assert!(!agent.exists());
                fs::remove_file(&developer).unwrap();
                waiting.borrow_mut().take();
            }
            Vec::new()
        }),
    };
    let (reply, done) =
        change::answer_agent_on(on, &config, true, &records, &mut ears, &mut accounts).unwrap();
    assert!(
        reply["refused"]
            .as_str()
            .unwrap()
            .contains("developer access")
    );
    assert!(done.is_none() && !config.agent_dropin.exists());
    answer(r#"{"control": true}"#, &config, true);
    let mut ears = idle();
    let (reply, done) =
        change::answer_agent_on(on, &config, true, &records, &mut ears, &mut accounts).unwrap();
    assert_eq!(ears.now, 0);
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(done.unwrap().restart_control && accounts.calls.is_empty());
    assert_eq!(
        fs::read_to_string(&config.agent_dropin).unwrap(),
        pai_msgs::local_agent::DROPIN_TEXT
    );
    assert!(records.lock().is_ok());
}

/// The owner's tap on a lamp the installer never reached (a channel update):
/// the root helper makes the agent's group, user and folder from the fixed
/// names, under lamp-update's lock, and the drop-in is then written as on any
/// lamp. Nothing is made for another request, with developer access off, or
/// where it is all there; a failure is said and no drop-in is written.
#[test]
fn the_agents_tap_makes_its_group_user_and_folder_from_the_fixed_names() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("make-agent");
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let mut accts = Accts {
        group_file: config.agent_group_file.clone(),
        user: false,
        calls: Vec::new(),
        fail: None,
    };
    let on = r#"{"local_agent": true}"#;
    let make = |accts: &mut Accts, ears: &mut Script, line: &str| {
        change::answer_agent_on(line, &config, true, &records, ears, accts)
    };
    // Developer access off: nothing made (the refusal in words is parse's).
    let (reply, done) = make(&mut accts, &mut ears, on).unwrap();
    assert!(reply.get("refused").is_some() && done.is_none() && accts.calls.is_empty());
    answer(r#"{"control": true}"#, &config, true);
    // Another request, or an extra key, or off: nothing made.
    for line in [
        r#"{"local_agent": false}"#,
        r#"{"local_agent": true, "user": "root"}"#,
        r#"{"control": true}"#,
        r#"{"local_agent": "yes"}"#,
    ] {
        assert!(make(&mut accts, &mut ears, line).is_none(), "{line}");
    }
    assert!(accts.calls.is_empty());
    // Held by an update: refused, nothing made.
    let update = records.lock().unwrap();
    let (refused, done) = make(&mut accts, &mut ears, on).unwrap();
    assert!(done.is_none());
    assert_eq!(refused, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(accts.calls.is_empty());
    drop(update);
    // A user that cannot be made: said, and the drop-in is not written.
    accts.fail = Some("user");
    let (refused, done) = make(&mut accts, &mut ears, on).unwrap();
    assert!(done.is_none());
    assert!(
        refused["refused"]
            .as_str()
            .unwrap()
            .contains("the agent's user could not be set up: useradd"),
        "{refused}"
    );
    assert!(!config.agent_dropin.exists());
    // Made: the group, the user (in that group) and the folder, from the
    // constants alone, in that order; then the helper's answer writes the drop-in.
    accts.fail = None;
    accts.calls.clear();
    let (reply, done) = make(&mut accts, &mut ears, on).unwrap();
    assert_eq!(
        accts.calls,
        vec![
            "user lampagent lamp-agents".to_owned(),
            format!("folder {}", config.agent_folder.display()),
        ],
        "the group the failed try made is there already"
    );
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(done.unwrap().restart_control);
    assert!(config.agent_dropin.exists());
    // All there: nothing more is made.
    accts.calls.clear();
    let (reply, done) = make(&mut accts, &mut ears, on).unwrap();
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(!done.unwrap().restart_control && accts.calls.is_empty());
    // A lamp with nothing: the group too.
    let (second, _) = (Root::new(), ());
    let config2 = second.config();
    let mut none = Accts {
        group_file: config2.agent_group_file.clone(),
        user: false,
        calls: Vec::new(),
        fail: None,
    };
    answer(r#"{"control": true}"#, &config2, true);
    assert!(
        change::answer_agent_on(on, &config2, true, &records, &mut ears, &mut none)
            .unwrap()
            .1
            .unwrap()
            .restart_control
    );
    assert_eq!(none.calls[0], "group lamp-agents");
    assert_eq!(none.calls.len(), 3);
    let _ = fs::remove_dir_all(folder);
}

/// On: answered first (the drop-in written), then lamp-update's lock, with
/// no quiet, and reload and restart under it once an update lets it go.
#[test]
fn on_replies_then_restarts_once_unlocked() {
    use std::{cell::RefCell, rc::Rc};
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("ctl-on");
    let (reply, done) = answer(r#"{"control": true}"#, &config, true);
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(done.unwrap().restart_control);
    assert!(config.control_dropin.exists());
    // An update holds the lock until 25 s; the voice never rests.
    let update = Rc::new(RefCell::new(Some(records.lock().unwrap())));
    let letting = Rc::clone(&update);
    let mut ears = Script {
        now: 0,
        at: Box::new(move |now| {
            if now >= 25 * S {
                letting.borrow_mut().take();
            }
            vec![Heard::State(Voice::Speaking)]
        }),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let said = change::restart_control_when_unlocked(&mut ears, &records, &mut units);
    assert_eq!(said, "pai-control restarted on the developer setting");
    // Looked at every 10 s: free at 30 s.
    assert_eq!(ears.now, 30 * S);
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart pai-control.service".to_owned(), true)
        ]
    );
    let _ = fs::remove_dir_all(folder);
}

/// #5500: a new room sounds yes from the app restarts pai-ears under
/// lamp-update's lock alone, as pai-control: no quiet, never in a round.
#[test]
fn a_room_sounds_yes_restarts_ears_once_unlocked() {
    use std::{cell::RefCell, rc::Rc};
    let (folder, records) = records_folder("ears-on");
    // An update holds the lock until 20 s; the voice never rests.
    let update = Rc::new(RefCell::new(Some(records.lock().unwrap())));
    let letting = Rc::clone(&update);
    let mut ears = Script {
        now: 0,
        at: Box::new(move |now| {
            if now >= 20 * S {
                letting.borrow_mut().take();
            }
            vec![Heard::State(Voice::Speaking)]
        }),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let said = change::restart_ears_when_unlocked(&mut ears, &records, &mut units);
    assert_eq!(said, "pai-ears restarted on the room sounds yes");
    assert_eq!(ears.now, 20 * S);
    assert_eq!(
        units.calls,
        vec![("try-restart pai-ears.service".to_owned(), true)]
    );
    let _ = fs::remove_dir_all(folder);
}

/// The Loudness boost: answered with the drop-in written, then, under
/// lamp-update's lock, `daemon-reload` and a `start` of the speaker's unit,
/// so its pins run again with the boost's.
#[test]
fn the_loudness_boost_runs_the_speakers_pins_once_unlocked() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("speaker-boost");
    let (reply, done) = answer(r#"{"speaker_boost": true}"#, &config, true);
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(done.unwrap().restart_speaker);
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let said = change::follow_speaker_boost_when_unlocked(&mut ears, &records, &mut units);
    assert_eq!(said, "the speaker's level follows the Loudness boost");
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("start pai-cmedia-speaker.service".to_owned(), true)
        ]
    );
    let _ = fs::remove_dir_all(folder);
}

/// #5883: the dev monitor goes the way developer access does, for
/// pai-peek. On is answered with the drop-in written, then pai-peek is
/// restarted under lamp-update's lock; off with the drop-in there stops
/// pai-peek under the lock before the reply exists.
#[test]
fn the_dev_monitor_starts_once_unlocked_and_stops_before_the_reply() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("peek");
    let (reply, done) = answer(r#"{"monitor": true}"#, &config, true);
    assert_eq!(reply, json!({"done": {"on": true}}));
    let done = done.unwrap();
    assert!(done.restart_peek && !done.restart_control);
    assert_eq!(
        fs::read_to_string(&config.monitor_dropin).unwrap(),
        "[Service]\nEnvironment=PAI_PEEK=monitor\n"
    );
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let said = change::restart_peek_when_unlocked(&mut ears, &records, &mut units);
    assert_eq!(said, "pai-peek restarted on the dev monitor");
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart pai-peek.service".to_owned(), true)
        ]
    );
    // Off: stopped under the lock, and only then the reply.
    units.calls.clear();
    let off = r#"{"monitor": false}"#;
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("stop pai-peek.service".to_owned(), true)
        ]
    );
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert_eq!(
        done.unwrap().said,
        "the dev monitor is off; pai-peek stopped"
    );
    assert!(!config.monitor_dropin.exists());
    // Off again with nothing there: answered as any change, systemd not asked.
    units.calls.clear();
    assert!(
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).is_none()
    );
    assert!(units.calls.is_empty());
    // A stop that fails is said, never claimed closed.
    answer(r#"{"monitor": true}"#, &config, true);
    let mut failing = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: true,
    };
    let (reply, _) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut failing).unwrap();
    assert_eq!(
        reply,
        json!({"done": {"on": false, "closed": false, "note": change::MONITOR_MAY_STAY_OPEN}})
    );
    assert!(!config.monitor_dropin.exists());
    let _ = fs::remove_dir_all(folder);
}

/// systemd as the dev monitor's Off drives it, noting at each call
/// whether pai-peek's kept turns were still there.
struct Watching<'a> {
    kept: &'a std::path::Path,
    calls: Vec<(String, bool)>,
    stop_fails: bool,
}

impl change::Systemd for Watching<'_> {
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        self.calls.push((args.join(" "), self.kept.exists()));
        if self.stop_fails && args[0] == "stop" {
            return Err("exit status: 1".into());
        }
        Ok(())
    }
}

/// #9211, the first builder's condition: the owner's Off removes
/// pai-peek's kept turns, and the `.new` beside them, at once, but only
/// once pai-peek stopped (its stop writes the turns over since its last
/// look). A stop that fails leaves them to pai-peek's next start; a
/// removal that fails is said, never claimed. Root's unit may write the
/// folder, and the product's path is pai-peek's.
#[test]
fn the_dev_monitor_off_removes_the_kept_turns_after_lamp_peek_stopped() {
    let root = Root::new();
    let config = root.config();
    let (folder, records) = records_folder("peek-kept");
    let kept = config.monitor_kept.clone();
    let kept_new = kept.with_extension("jsonl.new");
    let keep = || {
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::write(&kept, "{}\n").unwrap();
        fs::write(&kept_new, "{}\n").unwrap();
    };
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| Vec::new()),
    };
    let off = r#"{"monitor": false}"#;
    answer(r#"{"monitor": true}"#, &config, true);
    keep();
    let mut units = Watching {
        kept: &kept,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    // Still there at the stop, gone after it.
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("stop pai-peek.service".to_owned(), true)
        ]
    );
    assert!(!kept.exists() && !kept_new.exists());
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert_eq!(
        done.unwrap().said,
        "the dev monitor is off; pai-peek stopped"
    );
    // A stop that fails: pai-peek may still write them, so they stay.
    answer(r#"{"monitor": true}"#, &config, true);
    keep();
    let mut failing = Watching {
        kept: &kept,
        calls: Vec::new(),
        stop_fails: true,
    };
    let (reply, _) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut failing).unwrap();
    assert_eq!(
        reply,
        json!({"done": {"on": false, "closed": false, "note": change::MONITOR_MAY_STAY_OPEN}})
    );
    assert!(kept.exists());
    // A removal that fails (a folder where the file is) is said.
    fs::remove_file(&kept).unwrap();
    fs::create_dir_all(kept.join("in-the-way")).unwrap();
    answer(r#"{"monitor": true}"#, &config, true);
    let mut units = Watching {
        kept: &kept,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, done) =
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(
        reply,
        json!({"done": {"on": false, "closed": true, "note": change::MONITOR_KEPT_STAYS}})
    );
    assert!(done.unwrap().said.starts_with(
        "the dev monitor is off; pai-peek stopped; its kept turns could not be removed"
    ));
    assert!(!kept_new.exists());
    // The product's: pai-peek's file, in a folder root's unit may write
    // and the reset wipes.
    let own: pai_setup::serve::Config =
        serde_json::from_str(include_str!("../fixtures/serve-own-page.json")).unwrap();
    assert_eq!(own.monitor_kept, std::path::Path::new(change::MONITOR_KEPT));
    let unit = include_str!("../../../deploy/product/pai-setup-change@.service");
    assert!(
        unit.lines()
            .any(|line| line.starts_with("ReadWritePaths=")
                && line.contains(" -/var/lib/pai-peek"))
    );
    let plan: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/reset-plan-product.json")).unwrap();
    assert!(
        plan["wipe"]
            .as_array()
            .unwrap()
            .iter()
            .any(|wiped| wiped == "/var/lib/pai-peek")
    );
    let _ = fs::remove_dir_all(folder);
}

/// A person's key saved or removed (#8710, the lead's call, 26 Nov): the
/// voice restarts to take it after 1 s of quiet, not an update's 45 s, so
/// the next words already go the new way; never in a turn. At rest: the
/// lock after 1 s. A turn in flight until 20 s: waited out, then 1 s. A
/// zone's `pai-schedule` restart still waits the update's 45 s.
#[test]
fn a_key_change_restarts_the_voice_after_one_second_of_quiet() {
    let folder = std::env::temp_dir().join(format!(
        "lsc-keyquiet-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let records = pai_update::records::Records::new(folder.clone());
    assert_eq!(change::KEY_CHANGE_QUIET, Duration::from_secs(1));
    // At rest: the lock after 1 s of quiet.
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    };
    let held = change::quiet_and_unlocked(
        &mut ears,
        &records,
        change::KEY_CHANGE_QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, S);
    drop(held);
    // A turn in flight (heard, thought, spoken) until 20 s: never cut, and
    // 1 s of rest after it.
    let mut ears = Script {
        now: 0,
        at: Box::new(|now| match now {
            ..=5_000 => vec![Heard::State(Voice::Listening), Heard::Speech],
            5_001..=9_000 => vec![Heard::State(Voice::Thinking)],
            9_001..=20_000 => vec![Heard::State(Voice::Speaking), Heard::Speech],
            _ => vec![Heard::State(Voice::Resting)],
        }),
    };
    let held = change::quiet_and_unlocked(
        &mut ears,
        &records,
        change::KEY_CHANGE_QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 21 * S);
    drop(held);
    // The zone's restart, the same voice at rest: still 45 s.
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    };
    let held = change::quiet_and_unlocked(
        &mut ears,
        &records,
        pai_update::quiet::QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 45 * S);
    drop(held);
    let _ = fs::remove_dir_all(folder);
}

/// #8735: a key change is answered first, then the voice restarts once the
/// lamp is quiet and no update is at work, under lamp-update's lock; a model
/// key's change restarts pai-cloud 5 s after it, which #8742's forwarder needs
/// to load the key, and the journal says why. Never for ElevenLabs or
/// Deepgram.
#[test]
fn a_model_key_change_restarts_the_voice_then_lamp_cloud_once_quiet() {
    use pai_setup::keys::{self, Check, Given, Store, Verdict};
    struct Works;
    impl Check for Works {
        fn check(&mut self, _: &Given) -> Verdict {
            Verdict::Works
        }
    }
    let (folder, records) = records_folder("keys-restart");
    let store = Store(folder.join("own"));
    let key = "sk-planted-8735-aaaaaaaaaaaaaaaa";
    for (line, cloud) in [
        (format!(r#"{{"set":"deepseek","key":"{key}"}}"#), true),
        (r#"{"remove":"deepseek"}"#.to_owned(), true),
        (format!(r#"{{"set":"deepgram","key":"{key}"}}"#), false),
        (
            format!(r#"{{"set":"elevenlabs","key":"{key}","voice_id":"Voice8735"}}"#),
            false,
        ),
        (r#"{"remove":"elevenlabs"}"#.to_owned(), false),
    ] {
        let (reply, done) = keys::answer(&line, &store, &mut Works, true);
        assert!(reply.get("done").is_some(), "{reply}");
        let done = done.unwrap();
        assert!(done.restart_voice, "{line}");
        assert_eq!(done.restart_cloud, cloud, "{line}");
        let mut ears = Script {
            now: 0,
            at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
        };
        let mut units = Units {
            records: &records,
            calls: Vec::new(),
            stop_fails: false,
        };
        let said = keys::restart_after(&done, &mut ears, &records, &mut units);
        // The voice after 1 s of quiet (#8710); pai-cloud 5 s after it, its
        // reply relayed by then (#8741, option b).
        assert_eq!(ears.now, if cloud { 6 * S } else { S }, "{line}");
        let mut want = vec![("try-restart pai-voice.service".to_owned(), true)];
        if cloud {
            want.push(("try-restart pai-cloud.service".to_owned(), true));
        }
        assert_eq!(units.calls, want, "{line}");
        assert_eq!(said.len(), want.len(), "{said:?}");
        if cloud {
            assert!(
                said[1].starts_with("pai-cloud restarted to load the person's model key"),
                "{said:?}"
            );
        }
        assert!(!said.concat().contains(key));
    }
    // An update holding the lock all along: nothing restarted, said why.
    let (_, done) = keys::answer(
        &format!(r#"{{"set":"deepseek","key":"{key}"}}"#),
        &store,
        &mut Works,
        true,
    );
    let update = records.lock().unwrap();
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let said = keys::restart_after(&done.unwrap(), &mut ears, &records, &mut units);
    assert!(units.calls.is_empty());
    assert!(
        said[0].contains("the voice and pai-cloud take them at its next start"),
        "{said:?}"
    );
    // A cloud-only change (`agents.model.set` or `remove`, #10758) names
    // pai-cloud alone.
    let cloud_only = keys::Done {
        restart_voice: false,
        restart_cloud: true,
        restart_phonon: false,
        said: "the agents' model was set".to_owned(),
    };
    let said = keys::restart_after(&cloud_only, &mut ears, &records, &mut units);
    assert!(units.calls.is_empty());
    assert!(
        said[0].contains("; pai-cloud takes them at its next start"),
        "{said:?}"
    );
    drop(update);
    let _ = fs::remove_dir_all(folder);
}

/// Option (b) on #8741: pai-cloud restarts a fixed `CLOUD_AFTER_REPLY`
/// (5 s) after the voice's restart returns, under the same lock, with no
/// rest waited for: a room with sound (a 0-word line every ~40 s, kit-8735
/// runs 2 and 3) never gives 45 s of rest, and pai-cloud must still load
/// the person's model key. The voice still restarts after 1 s of rest.
#[test]
fn lamp_cloud_restarts_5_s_after_the_voice_even_while_the_room_keeps_sounding() {
    use pai_setup::keys::{self, Check, Given, Store, Verdict};
    use std::{cell::Cell, rc::Rc};
    struct Works;
    impl Check for Works {
        fn check(&mut self, _: &Given) -> Verdict {
            Verdict::Works
        }
    }
    struct Timed<'a> {
        clock: Rc<Cell<u64>>,
        records: &'a pai_update::records::Records,
        calls: Vec<(String, u64, bool)>,
    }
    impl change::Systemd for Timed<'_> {
        fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
            let held = self.records.lock().is_err();
            self.calls.push((args.join(" "), self.clock.get(), held));
            Ok(())
        }
    }
    for busy in [true, false] {
        let (folder, records) = records_folder("keys-cloud-after-reply");
        let store = Store(folder.join("own"));
        let (_, done) = keys::answer(
            r#"{"set":"deepseek","key":"sk-planted-8741-aaaaaaaaaaaaaaaa"}"#,
            &store,
            &mut Works,
            true,
        );
        let clock = Rc::new(Cell::new(0));
        let seen = clock.clone();
        let mut ears = Script {
            now: 0,
            at: Box::new(move |now| {
                seen.set(now);
                // A 0-word line every 40 s from 2 s on, as the office's faint
                // sound gave on 52e6.
                if busy && now >= 2 * S && (now - 2 * S).is_multiple_of(40 * S) {
                    vec![Heard::Speech]
                } else {
                    vec![Heard::State(Voice::Resting)]
                }
            }),
        };
        let mut units = Timed {
            clock,
            records: &records,
            calls: Vec::new(),
        };
        let said = keys::restart_after(&done.unwrap(), &mut ears, &records, &mut units);
        assert_eq!(
            units.calls,
            vec![
                ("try-restart pai-voice.service".to_owned(), S, true),
                ("try-restart pai-cloud.service".to_owned(), 6 * S, true),
            ],
            "busy {busy}: {said:?}"
        );
        assert!(
            said[1].starts_with("pai-cloud restarted to load the person's model key"),
            "{said:?}"
        );
        let _ = fs::remove_dir_all(folder);
    }
}

/// #8754: Phonon chosen or removed restarts pai-phonon before the voice,
/// both under lamp-update's lock once the lamp is quiet, so pai-phonon
/// starts on the choice (or stops without it) and the voice, after it, says
/// what Phonon can't until it is ready; never pai-cloud. A lamp without the
/// unit says so and the voice still restarts.
#[test]
fn a_phonon_choice_restarts_lamp_phonon_then_the_voice_once_quiet() {
    use pai_setup::keys::{self, Done};
    let (folder, records) = records_folder("keys-phonon");
    for missing in [false, true] {
        let done = Done {
            restart_voice: true,
            restart_cloud: false,
            restart_phonon: true,
            said: "Phonon on the lamp was chosen, voice Toby".to_owned(),
        };
        let mut ears = Script {
            now: 0,
            at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
        };
        let mut units = Units {
            records: &records,
            calls: Vec::new(),
            stop_fails: missing,
        };
        let said = keys::restart_after(&done, &mut ears, &records, &mut units);
        assert_eq!(ears.now, S, "missing {missing}");
        assert_eq!(
            units.calls,
            vec![
                ("restart pai-phonon.service".to_owned(), true),
                ("try-restart pai-voice.service".to_owned(), true),
            ],
            "missing {missing}"
        );
        assert_eq!(
            said[0].starts_with("Phonon could not be restarted"),
            missing,
            "{said:?}"
        );
        assert_eq!(
            said[1], "the voice restarted to take them, at a quiet moment",
            "{said:?}"
        );
    }
    // A key's change leaves pai-phonon alone.
    let done = Done {
        restart_voice: true,
        restart_cloud: false,
        restart_phonon: false,
        said: "the person's ElevenLabs key: it works, kept".to_owned(),
    };
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    };
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    keys::restart_after(&done, &mut ears, &records, &mut units);
    assert_eq!(
        units.calls,
        vec![("try-restart pai-voice.service".to_owned(), true)]
    );
    let _ = fs::remove_dir_all(folder);
}

/// A lamp's two readers of the person's Phonon choice, as systemd runs them:
/// each loads `phonon.voice` only as it starts (`LoadCredential=`), so what
/// it holds is what the file said then, whatever the file says since.
struct Readers {
    choice: PathBuf,
    /// The choice the running `pai-phonon` and `pai-voice` hold.
    phonon_holds: Option<String>,
    voice_holds: Option<String>,
    calls: Vec<String>,
}

impl Readers {
    fn started_on(choice: PathBuf) -> Self {
        let held = fs::read_to_string(&choice).ok();
        Self {
            choice,
            phonon_holds: held.clone(),
            voice_holds: held,
            calls: Vec::new(),
        }
    }
}

impl change::Systemd for Readers {
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        self.calls.push(args.join(" "));
        let now = fs::read_to_string(&self.choice).ok();
        match args {
            ["restart" | "try-restart", "pai-phonon.service"] => self.phonon_holds = now,
            ["restart" | "try-restart", "pai-voice.service"] => self.voice_holds = now,
            _ => {}
        }
        Ok(())
    }
}

/// A removal of the person's Phonon voice is answered at once, and the two
/// units that read the choice only as they start must still be restarted
/// when the first try is blocked: the update lock's state unreadable, or the
/// lamp never quiet. Nothing restarts while it is blocked and the old choice
/// stays held (the debt is kept); once the obstruction clears the restart
/// happens, with no new change asked, and neither unit holds the old choice.
#[test]
fn a_removed_phonon_choice_is_still_taken_once_a_blocked_restart_clears() {
    use pai_setup::keys::{self, Check, Given, Owed, Store, Verdict};
    struct Never;
    impl Check for Never {
        fn check(&mut self, _: &Given) -> Verdict {
            Verdict::Refused
        }
    }
    let (folder, records) = records_folder("keys-owed");
    fs::create_dir_all(&folder).unwrap();
    let store = Store(folder.join("own"));
    let owed_file = folder.join("restart-owed");
    let choice = folder.join("own/phonon.voice");
    for blocked_by in ["the lock's state", "the room"] {
        // The lamp with Phonon chosen, both readers started on it.
        let _ = fs::remove_file(&owed_file);
        store
            .keep_phonon(pai_msgs::phonon::voice("Toby").expect("a voice"))
            .unwrap();
        let mut readers = Readers::started_on(choice.clone());
        assert!(readers.phonon_holds.is_some() && readers.voice_holds.is_some());
        // The removal is answered `done`, and the choice is gone from the folder.
        let (reply, done) = keys::answer_speaking(
            r#"{"remove":"phonon"}"#,
            &store,
            &mut Never,
            true,
            keys::PhononHere::Offered,
        );
        assert_eq!(reply["done"]["uses"], "lamp", "{reply}");
        assert!(!choice.exists());
        let done = done.expect("a removal owes restarts");
        assert!(done.restart_phonon && done.restart_voice);
        // The obstruction: the records' folder is a file (the lock cannot be
        // made), or the voice never rests. It clears at 20 s, or never in the
        // first helper's half hour.
        let blocker = folder.join("blocked-records");
        let lock_records;
        let mut ears;
        if blocked_by == "the lock's state" {
            fs::write(&blocker, b"in the way").unwrap();
            lock_records = pai_update::records::Records::new(blocker.clone());
            let cleared = blocker.clone();
            ears = Script {
                now: 0,
                at: Box::new(move |now| {
                    if now >= 20 * S {
                        let _ = fs::remove_file(&cleared);
                    }
                    vec![Heard::State(Voice::Resting)]
                }),
            };
        } else {
            lock_records = pai_update::records::Records::new(folder.clone());
            ears = Script {
                now: 0,
                at: Box::new(|_| vec![Heard::State(Voice::Speaking), Heard::Speech]),
            };
        }
        let said = keys::settle_restarts(
            keys::publish(Some(&done), &owed_file),
            &owed_file,
            &mut ears,
            &lock_records,
            &mut readers,
        );
        if blocked_by == "the lock's state" {
            // Tried again on its own, at 5 s, 15 s, then 35 s, and paid.
            assert_eq!(
                readers.calls,
                [
                    "restart pai-phonon.service",
                    "try-restart pai-voice.service"
                ],
                "{said:?}"
            );
            assert!(
                said.iter().any(|line| line.contains("trying again in 5 s")),
                "{said:?}"
            );
            assert!(
                said.iter()
                    .any(|line| line.contains("trying again in 10 s")),
                "{said:?}"
            );
            assert!(Owed::read(&owed_file).is_empty());
            assert_eq!(
                (&readers.phonon_holds, &readers.voice_holds),
                (&None, &None)
            );
            continue;
        }
        // A room that never rests: the helper gives up at the half hour,
        // nothing restarted, the old choice still held, and the debt kept.
        assert!(
            readers.calls.is_empty(),
            "{readers:?}",
            readers = readers.calls
        );
        assert!(readers.phonon_holds.is_some() && readers.voice_holds.is_some());
        assert_eq!(
            Owed::read(&owed_file),
            Owed {
                voice: true,
                cloud: false,
                phonon: true
            }
        );
        assert!(
            said.last().unwrap().contains("the restart stays owed"),
            "{said:?}"
        );
        assert!(ears.now <= (change::QUIET_MOST + Duration::from_secs(1)).as_millis() as u64);
        // The obstruction clears. The next request changes nothing (`keys.get`),
        // and still pays the debt: the old choice is no longer held.
        let (reply, none) = keys::answer_speaking(
            r#"{"which":true}"#,
            &store,
            &mut Never,
            true,
            keys::PhononHere::Offered,
        );
        assert!(reply.get("done").is_some() && none.is_none());
        let mut ears = Script {
            now: 0,
            at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
        };
        let said = keys::settle_restarts(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut readers,
        );
        assert_eq!(
            readers.calls,
            [
                "restart pai-phonon.service",
                "try-restart pai-voice.service"
            ],
            "{said:?}"
        );
        assert_eq!(
            (&readers.phonon_holds, &readers.voice_holds),
            (&None, &None)
        );
        assert!(Owed::read(&owed_file).is_empty());
        // Paid once: a request after that restarts nothing and waits for nothing.
        let calls = readers.calls.len();
        let mut ears = Script {
            now: 0,
            at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
        };
        let said = keys::settle_restarts(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut readers,
        );
        assert!(said.is_empty() && ears.now == 0 && readers.calls.len() == calls);
    }
    let _ = fs::remove_dir_all(folder);
}

/// What is owed is read again under the lock, so two helpers waiting for the
/// same quiet restart once between them; a change that is not blocked leaves
/// nothing owed; and the file's lines round-trip.
#[test]
fn an_owed_restart_is_paid_once_and_leaves_nothing_owed() {
    use pai_setup::keys::{self, Debt, Done, Owed};
    let (folder, records) = records_folder("keys-owed-once");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let choice = folder.join("phonon.voice");
    let done = Done {
        restart_voice: true,
        restart_cloud: true,
        restart_phonon: false,
        said: "the person's DeepSeek key: it works, kept".to_owned(),
    };
    // Not blocked: restarted, the file written and struck out again.
    let mut readers = Readers::started_on(choice.clone());
    let mut ears = Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    };
    keys::settle_restarts(
        keys::publish(Some(&done), &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut readers,
    );
    assert_eq!(
        readers.calls,
        [
            "try-restart pai-voice.service",
            "try-restart pai-cloud.service"
        ]
    );
    assert_eq!(
        Debt::read(&owed_file),
        Debt {
            generation: 1,
            ..Debt::default()
        }
    );
    // Another helper paid it while this one waited: nothing restarts twice.
    keys::owe(&done, &owed_file).unwrap();
    let paid = owed_file.clone();
    let mut ears = Script {
        now: 0,
        at: Box::new(move |_| {
            let _ = fs::remove_file(&paid);
            vec![Heard::State(Voice::Resting)]
        }),
    };
    let mut readers = Readers::started_on(choice);
    let said = keys::settle_restarts(
        keys::publish(Some(&done), &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut readers,
    );
    assert!(readers.calls.is_empty(), "{said:?}");
    assert_eq!(
        said.last().map(String::as_str),
        Some("another helper already made the restart owed")
    );
    // The file: its words only, passed over when unknown, gone when empty.
    fs::write(&owed_file, "phonon\nsomething else\nvoice\n").unwrap();
    assert_eq!(
        Owed::read(&owed_file),
        Owed {
            voice: true,
            cloud: false,
            phonon: true
        }
    );
    let debt = Debt::parse("generation 4\nvoice 3\ncloud 4\nphonon x\nwhat 9\n");
    assert_eq!(
        debt,
        Debt {
            generation: 4,
            phonon: Some(0),
            voice: Some(3),
            cloud: Some(4)
        }
    );
    assert_eq!(Debt::parse(&debt.text()), debt);
    // Never behind a generation it holds; nothing owed when missing.
    assert_eq!(Debt::parse("voice 7\n").generation, 7);
    fs::remove_file(&owed_file).unwrap();
    assert!(Owed::read(&owed_file).is_empty());
    let _ = fs::remove_dir_all(folder);
}

/// The lamp's units as systemd runs them for the restart owed: each reads
/// what is kept only as it starts, so what it holds is what `kept` said at
/// its last restart made. Every call, in order; a unit's restart fails as
/// many more times as `fails` says (`u32::MAX`: for ever), and asked after a
/// failure whether that unit is on this lamp, systemd answers `here`.
struct Lamp {
    kept: PathBuf,
    holds: std::collections::BTreeMap<&'static str, Option<String>>,
    calls: Vec<String>,
    fails: std::collections::BTreeMap<String, u32>,
    here: Result<bool, String>,
}

const UNITS: [&str; 3] = [
    "pai-phonon.service",
    "pai-voice.service",
    "pai-cloud.service",
];

impl Lamp {
    fn started_on(kept: PathBuf) -> Self {
        let now = fs::read_to_string(&kept).ok();
        Self {
            kept,
            holds: UNITS.into_iter().map(|unit| (unit, now.clone())).collect(),
            calls: Vec::new(),
            fails: Default::default(),
            here: Ok(true),
        }
    }

    fn failing(mut self, unit: &str, times: u32, here: Result<bool, String>) -> Self {
        self.fails.insert(unit.to_owned(), times);
        self.here = here;
        self
    }

    fn holds(&self, unit: &str) -> Option<&str> {
        self.holds.get(unit).and_then(|held| held.as_deref())
    }

    fn count(&self, call: &str) -> usize {
        self.calls.iter().filter(|made| *made == call).count()
    }
}

impl change::Systemd for Lamp {
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        self.calls.push(args.join(" "));
        if let Some(left) = self.fails.get_mut(args[1])
            && *left > 0
        {
            if *left != u32::MAX {
                *left -= 1;
            }
            return Err("exit status: 1".into());
        }
        if let Some(unit) = UNITS.into_iter().find(|unit| *unit == args[1]) {
            self.holds.insert(unit, fs::read_to_string(&self.kept).ok());
        }
        Ok(())
    }
    fn here(&mut self, _unit: &str) -> Result<bool, String> {
        self.here.clone()
    }
}

/// A [`Lamp`] shared between helpers, with `then` done right after the
/// restart of `midway` read what was kept: another request landing while
/// the restart is made.
struct Shared {
    lamp: std::sync::Arc<std::sync::Mutex<Lamp>>,
    midway: &'static str,
    then: Option<Box<dyn FnOnce()>>,
}

impl change::Systemd for Shared {
    fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
        let made = self.lamp.lock().unwrap().systemctl(args);
        if args[1] == self.midway
            && let Some(then) = self.then.take()
        {
            then();
        }
        made
    }
    fn here(&mut self, unit: &str) -> Result<bool, String> {
        self.lamp.lock().unwrap().here(unit)
    }
}

/// A Phonon choice removed: the voice and Phonon owe a restart.
fn phonon_removed() -> pai_setup::keys::Done {
    pai_setup::keys::Done {
        restart_voice: true,
        restart_cloud: false,
        restart_phonon: true,
        said: "Phonon on the lamp was removed".to_owned(),
    }
}

/// A model key kept: the voice and pai-cloud owe a restart.
fn model_key_kept() -> pai_setup::keys::Done {
    pai_setup::keys::Done {
        restart_voice: true,
        restart_cloud: true,
        restart_phonon: false,
        said: "the person's DeepSeek key: it works, kept".to_owned(),
    }
}

fn resting() -> Script {
    Script {
        now: 0,
        at: Box::new(|_| vec![Heard::State(Voice::Resting)]),
    }
}

/// P2 1 on #9846: a unit's restart that fails is not settled as paid. It
/// stays owed, alone (the voice, restarted, is struck out and not restarted
/// again), and is tried again after 5 s, then 10 s, until it works. One that
/// never works in the half hour stays owed in the file, and the next
/// request pays it once it works.
#[test]
fn a_failed_restart_stays_owed_and_is_tried_again_until_it_works() {
    use pai_setup::keys::{self, Owed};
    let (folder, records) = records_folder("keys-owed-fails");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let kept = folder.join("kept");
    fs::write(&kept, "removed").unwrap();
    // Fails twice, then recovers.
    let mut lamp = Lamp::started_on(kept.clone()).failing("pai-phonon.service", 2, Ok(true));
    let mut ears = resting();
    let said = keys::settle_restarts(
        keys::publish(Some(&phonon_removed()), &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut lamp,
    );
    assert_eq!(
        lamp.calls,
        [
            "restart pai-phonon.service",
            "try-restart pai-voice.service",
            "restart pai-phonon.service",
            "restart pai-phonon.service",
        ],
        "{said:?}"
    );
    assert!(
        said[0].starts_with("Phonon could not be restarted"),
        "{said:?}"
    );
    for retry in ["trying again in 5 s", "trying again in 10 s"] {
        assert!(said.iter().any(|line| line.contains(retry)), "{said:?}");
    }
    assert_eq!(
        said.last().map(String::as_str),
        Some("Phonon restarted to take the person's choice")
    );
    // 1 s of quiet, 5 s, 1 s, 10 s, 1 s.
    assert_eq!(ears.now, 18 * S);
    assert!(Owed::read(&owed_file).is_empty());
    assert_eq!(lamp.holds("pai-phonon.service"), Some("removed"));
    // Never recovers in the half hour: the voice paid and struck out once,
    // Phonon alone still owed, the tries bounded.
    fs::write(&kept, "removed again").unwrap();
    let mut lamp = Lamp::started_on(kept.clone()).failing("pai-phonon.service", u32::MAX, Ok(true));
    let mut ears = resting();
    let said = keys::settle_restarts(
        keys::publish(Some(&phonon_removed()), &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut lamp,
    );
    assert!(
        said.last().unwrap().contains("the restart stays owed"),
        "{said:?}"
    );
    assert_eq!(
        Owed::read(&owed_file),
        Owed {
            voice: false,
            cloud: false,
            phonon: true
        }
    );
    assert_eq!(lamp.count("try-restart pai-voice.service"), 1);
    let tries = lamp.count("restart pai-phonon.service");
    assert!((5..=12).contains(&tries), "{tries}");
    assert!(ears.now <= (change::QUIET_MOST + Duration::from_secs(1)).as_millis() as u64);
    // It recovers: the next request, which changes nothing, pays it.
    lamp.fails.clear();
    let mut ears = resting();
    let calls = lamp.calls.len();
    keys::settle_restarts(
        keys::publish(None, &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut lamp,
    );
    assert_eq!(lamp.calls[calls..], ["restart pai-phonon.service"]);
    assert!(Owed::read(&owed_file).is_empty());
    assert_eq!(lamp.holds("pai-phonon.service"), Some("removed again"));
    let _ = fs::remove_dir_all(folder);
}

/// P2 1 on #9846: a unit systemd says is not on this lamp (no such unit, or
/// masked) is struck out as nothing to do, said so, and not tried again; a
/// unit that is there and failed, or whose presence can't be told, stays
/// owed. The voice is paid either way.
#[test]
fn a_unit_not_on_the_lamp_is_nothing_to_do_but_a_failed_one_stays_owed() {
    use pai_setup::keys::{self, Owed};
    for (here, stays) in [
        (Ok(false), false),
        (Ok(true), true),
        (Err("systemd did not answer".to_owned()), true),
    ] {
        let (folder, records) = records_folder("keys-owed-here");
        fs::create_dir_all(&folder).unwrap();
        let owed_file = folder.join("restart-owed");
        let kept = folder.join("kept");
        fs::write(&kept, "removed").unwrap();
        let mut lamp = Lamp::started_on(kept).failing("pai-phonon.service", u32::MAX, here.clone());
        let mut ears = resting();
        let said = keys::settle_restarts(
            keys::publish(Some(&phonon_removed()), &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut lamp,
        );
        assert_eq!(lamp.count("try-restart pai-voice.service"), 1, "{here:?}");
        if !stays {
            assert_eq!(
                lamp.calls,
                [
                    "restart pai-phonon.service",
                    "try-restart pai-voice.service"
                ]
            );
            assert_eq!(
                said[0],
                "pai-phonon.service is not on this lamp: nothing to restart, nothing owed"
            );
            assert!(Owed::read(&owed_file).is_empty(), "{said:?}");
            assert_eq!(ears.now, S, "not tried again: {said:?}");
        } else {
            assert!(
                said[0].starts_with("Phonon could not be restarted"),
                "{said:?}"
            );
            assert!(!said.iter().any(|line| line.contains("not on this lamp")));
            assert_eq!(
                Owed::read(&owed_file),
                Owed {
                    voice: false,
                    cloud: false,
                    phonon: true
                },
                "{here:?}"
            );
            assert!(lamp.count("restart pai-phonon.service") > 1);
        }
        let _ = fs::remove_dir_all(folder);
    }
    // What the real systemd's LoadState says.
    assert_eq!(change::here_by_load_state("loaded"), Ok(true));
    assert_eq!(change::here_by_load_state("not-found"), Ok(false));
    assert_eq!(change::here_by_load_state("masked"), Ok(false));
    assert!(change::here_by_load_state("bad-setting").is_err());
    assert!(change::here_by_load_state("error").is_err());
}

/// P2 2 on #9846: a second request lands while the first request's helper
/// restarts the voice, after the voice read what was kept. The older
/// restart does not strike out the newer change's debt: the voice stays
/// owed for it (pai-cloud, which the second change also owes and which
/// restarts after it was kept, is paid in the same pass). With quiet after,
/// the helper tries again and the voice takes the second change; with no
/// quiet in the half hour, the file still owes the voice at the second
/// generation, exactly the unit that holds the older change.
#[test]
fn an_older_restart_never_strikes_out_a_newer_change_for_the_same_unit() {
    use pai_setup::keys::{self, Debt};
    use std::{
        cell::Cell,
        rc::Rc,
        sync::{Arc, Mutex},
    };
    for quiet_after in [true, false] {
        let (folder, records) = records_folder("keys-owed-newer");
        fs::create_dir_all(&folder).unwrap();
        let owed_file = folder.join("restart-owed");
        let kept = folder.join("kept");
        fs::write(&kept, "first").unwrap();
        let lamp = Arc::new(Mutex::new(Lamp::started_on(kept.clone())));
        let first = keys::publish(Some(&phonon_removed()), &owed_file);
        assert_eq!(first.generation, Some(1));
        let second = Rc::new(Cell::new(None));
        let landed = Rc::clone(&second);
        let (landing_file, landing_kept) = (owed_file.clone(), kept.clone());
        let mut units = Shared {
            lamp: Arc::clone(&lamp),
            midway: "pai-voice.service",
            then: Some(Box::new(move || {
                // The second request: its change kept, then published.
                fs::write(&landing_kept, "second").unwrap();
                landed.set(keys::publish(Some(&model_key_kept()), &landing_file).generation);
            })),
        };
        let noisy = Rc::clone(&second);
        let mut ears = Script {
            now: 0,
            at: Box::new(move |_| {
                if !quiet_after && noisy.get().is_some() {
                    vec![Heard::State(Voice::Speaking), Heard::Speech]
                } else {
                    vec![Heard::State(Voice::Resting)]
                }
            }),
        };
        let said = keys::settle_restarts(first, &owed_file, &mut ears, &records, &mut units);
        assert_eq!(second.get(), Some(2));
        assert!(
            said.iter().any(|line| line
                == "pai-voice.service took the change it was owed for, but a newer one came meanwhile: it stays owed for that one"),
            "{said:?}"
        );
        let lamp = lamp.lock().unwrap();
        assert_eq!(lamp.holds("pai-phonon.service"), Some("first"));
        assert_eq!(lamp.holds("pai-cloud.service"), Some("second"));
        if quiet_after {
            assert_eq!(lamp.count("try-restart pai-voice.service"), 2, "{said:?}");
            assert_eq!(lamp.holds("pai-voice.service"), Some("second"));
            assert_eq!(
                Debt::read(&owed_file),
                Debt {
                    generation: 2,
                    ..Debt::default()
                }
            );
        } else {
            assert_eq!(lamp.count("try-restart pai-voice.service"), 1, "{said:?}");
            assert_eq!(lamp.holds("pai-voice.service"), Some("first"));
            assert_eq!(
                Debt::read(&owed_file),
                Debt {
                    generation: 2,
                    voice: Some(2),
                    ..Debt::default()
                }
            );
            assert!(
                said.last().unwrap().contains("the restart stays owed"),
                "{said:?}"
            );
        }
        let _ = fs::remove_dir_all(folder);
    }
}

/// What a second helper hears while it waits for lamp-update's lock: the
/// voice at rest. Its first look again `UPDATE_LOOK_EVERY` later, which
/// comes only while the lock is held by another, is told on `waiting`, and
/// it then waits, in time, until `until` is set.
struct Waiting {
    now: u64,
    looked: Vec<Duration>,
    waiting: Option<std::sync::mpsc::Sender<()>>,
    until: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl change::Ears for Waiting {
    fn listen(&mut self, wait: Duration) -> Vec<Heard> {
        self.looked.push(wait);
        if wait == change::UPDATE_LOOK_EVERY {
            if let Some(waiting) = self.waiting.take() {
                let _ = waiting.send(());
            }
            let most = std::time::Instant::now() + Duration::from_secs(30);
            while !self.until.load(Ordering::SeqCst) && std::time::Instant::now() < most {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.now += wait.as_millis() as u64;
        vec![Heard::State(Voice::Resting)]
    }
    fn now_ms(&mut self) -> u64 {
        self.now
    }
}

/// P2 2 on #9846, two helpers at once with mixed units: the first owes
/// Phonon and the voice; a second request (a model key: the voice and
/// pai-cloud) is kept and published while the first restarts the voice,
/// and its helper then waits for lamp-update's lock the first holds. The
/// first's voice restart, made before the second change, does not pay the
/// second's voice; what the second owes is made after it was kept, by
/// whichever helper has the lock, and nothing is left owed.
#[test]
fn a_request_waiting_for_the_update_lock_keeps_its_own_restart_owed() {
    use pai_setup::keys::{self, Owed};
    use std::sync::{Arc, Mutex, atomic::AtomicBool, mpsc};
    let (folder, records) = records_folder("keys-owed-waiting");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let kept = folder.join("kept");
    fs::write(&kept, "first").unwrap();
    let lamp = Arc::new(Mutex::new(Lamp::started_on(kept.clone())));
    let first_done = Arc::new(AtomicBool::new(false));
    let (go, going) = mpsc::channel::<()>();
    let (waiting, waits) = mpsc::channel::<()>();
    let second = std::thread::spawn({
        let (lamp, folder, owed_file, kept, until) = (
            Arc::clone(&lamp),
            folder.clone(),
            owed_file.clone(),
            kept.clone(),
            Arc::clone(&first_done),
        );
        move || {
            going.recv_timeout(Duration::from_secs(30)).unwrap();
            fs::write(&kept, "second").unwrap();
            let published = keys::publish(Some(&model_key_kept()), &owed_file);
            let generation = published.generation;
            let records = pai_update::records::Records::new(folder);
            let mut ears = Waiting {
                now: 0,
                looked: Vec::new(),
                waiting: Some(waiting),
                until,
            };
            let mut units = Shared {
                lamp,
                midway: "",
                then: None,
            };
            let said =
                keys::settle_restarts(published, &owed_file, &mut ears, &records, &mut units);
            (said, ears.looked, generation)
        }
    });
    let mut units = Shared {
        lamp: Arc::clone(&lamp),
        midway: "pai-voice.service",
        then: Some(Box::new(move || {
            go.send(()).unwrap();
            // Until the second helper is refused the lock this one holds.
            waits.recv_timeout(Duration::from_secs(30)).unwrap();
        })),
    };
    let mut ears = resting();
    let first = keys::publish(Some(&phonon_removed()), &owed_file);
    let said = keys::settle_restarts(first, &owed_file, &mut ears, &records, &mut units);
    first_done.store(true, Ordering::SeqCst);
    let (second_said, looked, generation) = second.join().unwrap();
    assert_eq!(generation, Some(2));
    assert!(looked.contains(&change::UPDATE_LOOK_EVERY), "{looked:?}");
    assert!(
        said.iter().any(|line| line.starts_with(
            "pai-voice.service took the change it was owed for, but a newer one came meanwhile"
        )),
        "{said:?}"
    );
    let lamp = lamp.lock().unwrap();
    // Phonon paid for the first change; the voice and pai-cloud on the second.
    assert_eq!(lamp.holds("pai-phonon.service"), Some("first"));
    assert_eq!(lamp.holds("pai-voice.service"), Some("second"));
    assert_eq!(lamp.holds("pai-cloud.service"), Some("second"));
    assert_eq!(lamp.count("restart pai-phonon.service"), 1);
    assert_eq!(lamp.count("try-restart pai-voice.service"), 2);
    assert_eq!(lamp.count("try-restart pai-cloud.service"), 1);
    assert!(
        Owed::read(&owed_file).is_empty(),
        "{said:?} {second_said:?}"
    );
    let _ = fs::remove_dir_all(folder);
}

/// P2 2 on #9846: publications are serialized under the debt's lock. Many
/// requests publishing at once each get a generation of their own, none is
/// lost, and each unit is owed at the newest generation that owes it.
#[test]
fn requests_publishing_at_once_each_keep_their_own_generation() {
    use pai_setup::keys::{self, Debt, Done, Unit};
    let (folder, _) = records_folder("keys-owed-publish");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let helpers: Vec<_> = (0..8)
        .map(|helper| {
            let owed_file = owed_file.clone();
            std::thread::spawn(move || {
                let done = Done {
                    restart_voice: true,
                    restart_cloud: helper % 2 == 0,
                    restart_phonon: helper % 3 == 0,
                    said: String::new(),
                };
                (0..20)
                    .map(|_| (keys::owe(&done, &owed_file).unwrap(), keys::Owed::of(&done)))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let made: Vec<_> = helpers
        .into_iter()
        .flat_map(|helper| helper.join().unwrap())
        .collect();
    let mut generations: Vec<u64> = made.iter().map(|(generation, _)| *generation).collect();
    generations.sort_unstable();
    assert_eq!(generations, (1..=160).collect::<Vec<_>>());
    let debt = Debt::read(&owed_file);
    assert_eq!(debt.generation, 160);
    for unit in Unit::ALL {
        let newest = made
            .iter()
            .filter(|(_, owed)| owed.has(unit))
            .map(|(generation, _)| *generation)
            .max();
        assert_eq!(debt.of(unit), newest, "{unit:?}");
    }
    let _ = fs::remove_dir_all(folder);
}

/// The helper's reply socket as the test makes it: it fails at the write
/// (the asker gone before the reply) or at the flush, or takes the line.
struct Reply {
    fail_write: bool,
    fail_flush: bool,
    written: Vec<u8>,
}

impl std::io::Write for Reply {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.fail_write {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.written.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        if self.fail_flush {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}

/// Second HOLD on #9846, point 1: a removed Phonon choice is kept removed by
/// the real `answer`, and what it owes is published before the reply is
/// written. A reply whose write or flush fails (the asker gone) leaves the
/// choice removed and the voice and Phonon still owed, and the next request
/// pays them; a delivered reply leaves the same debt.
#[test]
fn a_reply_that_cannot_be_delivered_leaves_the_restart_owed() {
    use pai_setup::keys::{self, Check, Given, Owed, Store, Verdict};
    struct Never;
    impl Check for Never {
        fn check(&mut self, _: &Given) -> Verdict {
            Verdict::Refused
        }
    }
    for (fail_write, fail_flush) in [(false, false), (true, false), (false, true)] {
        let (folder, records) = records_folder("keys-owed-reply");
        fs::create_dir_all(&folder).unwrap();
        let store = Store(folder.join("own"));
        let owed_file = folder.join("restart-owed");
        let choice = folder.join("own/phonon.voice");
        store
            .keep_phonon(pai_msgs::phonon::voice("Toby").expect("a voice"))
            .unwrap();
        let mut readers = Readers::started_on(choice.clone());
        let (reply, done) = keys::answer_speaking(
            r#"{"remove":"phonon"}"#,
            &store,
            &mut Never,
            true,
            keys::PhononHere::Offered,
        );
        let mut out = Reply {
            fail_write,
            fail_flush,
            written: Vec::new(),
        };
        let (done, published, delivered) =
            keys::publish_then_reply(&reply, done, &owed_file, &mut out);
        let case = format!("write fails {fail_write}, flush fails {fail_flush}");
        assert!(done.is_some_and(|done| done.restart_phonon), "{case}");
        assert_eq!(delivered.is_err(), fail_write || fail_flush, "{case}");
        if !fail_write {
            assert_eq!(out.written, format!("{reply}\n").into_bytes(), "{case}");
        }
        assert!(!choice.exists(), "{case}");
        assert_eq!(published.generation, Some(1), "{case}");
        assert_eq!(
            Owed::read(&owed_file),
            Owed {
                voice: true,
                cloud: false,
                phonon: true
            },
            "{case}"
        );
        // The next request, which changes nothing, pays it.
        let said = keys::settle_restarts(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut resting(),
            &records,
            &mut readers,
        );
        assert_eq!(
            readers.calls,
            [
                "restart pai-phonon.service",
                "try-restart pai-voice.service"
            ],
            "{case}: {said:?}"
        );
        assert_eq!(
            (&readers.phonon_holds, &readers.voice_holds),
            (&None, &None)
        );
        assert!(Owed::read(&owed_file).is_empty(), "{case}");
        let _ = fs::remove_dir_all(folder);
    }
}

/// Second HOLD on #9846, point 2: a debt file that can't be read is not a
/// debt another helper paid. Neither the first look nor a pass takes it for
/// nothing owed: it stays unresolved and is tried again within the half
/// hour, and once it can be read the restart is made. Read again only after
/// the half hour, it is still owed. The control, with nothing in the way,
/// restarts at once.
#[test]
fn a_debt_that_cannot_be_read_stays_owed_and_is_paid_once_it_can() {
    use pai_setup::keys::{self, Owed};
    for fault in ["none", "clears at 20 s", "never clears"] {
        let (folder, records) = records_folder("keys-owed-unread");
        fs::create_dir_all(&folder).unwrap();
        let owed_file = folder.join("restart-owed");
        let kept = folder.join("kept");
        fs::write(&kept, "removed").unwrap();
        keys::publish(Some(&phonon_removed()), &owed_file);
        let saved = fs::read(&owed_file).unwrap();
        if fault != "none" {
            // A directory in its place: reading it fails, and not as missing.
            fs::remove_file(&owed_file).unwrap();
            fs::create_dir(&owed_file).unwrap();
        }
        let (blocked, back) = (owed_file.clone(), saved.clone());
        let mut ears = Script {
            now: 0,
            at: Box::new(move |now| {
                if fault == "clears at 20 s" && now >= 20 * S && blocked.is_dir() {
                    fs::remove_dir(&blocked).unwrap();
                    fs::write(&blocked, &back).unwrap();
                }
                vec![Heard::State(Voice::Resting)]
            }),
        };
        let mut lamp = Lamp::started_on(kept.clone());
        let said = keys::settle_restarts(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut lamp,
        );
        assert!(
            !said.iter().any(|line| line.contains("another helper")),
            "{fault}: {said:?}"
        );
        match fault {
            "none" => {
                assert_eq!(
                    lamp.calls,
                    [
                        "restart pai-phonon.service",
                        "try-restart pai-voice.service"
                    ]
                );
                assert_eq!(ears.now, S);
                assert!(Owed::read(&owed_file).is_empty());
            }
            "clears at 20 s" => {
                assert!(
                    said[0].starts_with("what is owed could not be read"),
                    "{said:?}"
                );
                assert_eq!(
                    lamp.calls,
                    [
                        "restart pai-phonon.service",
                        "try-restart pai-voice.service"
                    ],
                    "{said:?}"
                );
                assert!(ears.now > 20 * S);
                assert!(Owed::read(&owed_file).is_empty());
                assert_eq!(lamp.holds("pai-voice.service"), Some("removed"));
            }
            _ => {
                assert!(lamp.calls.is_empty(), "{said:?}");
                assert!(
                    said.last().unwrap().contains("the restart stays owed"),
                    "{said:?}"
                );
                assert!(
                    ears.now <= (change::QUIET_MOST + Duration::from_secs(1)).as_millis() as u64
                );
                fs::remove_dir(&owed_file).unwrap();
                fs::write(&owed_file, &saved).unwrap();
                assert_eq!(
                    Owed::read(&owed_file),
                    Owed {
                        voice: true,
                        cloud: false,
                        phonon: true
                    }
                );
            }
        }
        let _ = fs::remove_dir_all(folder);
    }
}

#[test]
fn developer_kit_change_holds_lock_through_all_parts_and_never_reports_partial_success() {
    let root = Root::new();
    let config = root.config();
    let paths = pai_update::developer::Paths::new(&config.control_dropin);
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(pai_update::developer::BRIDGE), "unit").unwrap();
    let (folder, records) = records_folder("kit");
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let mut ears = idle();
    let held = records.lock().unwrap();
    let refused = change::close_before_answer(
        "{\"control\":true}",
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap()
    .0;
    assert_eq!(refused, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(!config.control_dropin.exists());
    assert!(units.calls.is_empty());
    drop(held);
    // Exercise an actual enable transition, not an idempotent default On.
    fs::create_dir_all(paths.flag.parent().unwrap()).unwrap();
    fs::write(&paths.flag, pai_update::developer::OFF).unwrap();
    let reply = change::close_before_answer(
        "{\"control\":true}",
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap()
    .0;
    assert!(reply.get("done").is_some(), "{reply}");
    assert!(units.calls.iter().all(|(_, locked)| *locked));
    assert_eq!(
        units
            .calls
            .iter()
            .filter(|(c, _)| c == "restart pai-tasks.service")
            .count(),
        1
    );
    units.stop_fails = true;
    let reply = change::close_before_answer(
        "{\"control\":false}",
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap()
    .0;
    assert!(reply.get("refused").is_some(), "{reply}");
    assert!(paths.pending.exists());
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn connect_sdk_on_off_toggles_the_running_bridge_and_the_same_choice_as_organisers() {
    use std::collections::BTreeMap;
    struct Running<'a> {
        records: &'a pai_update::records::Records,
        states: BTreeMap<String, bool>,
        calls: Vec<String>,
    }
    impl change::Systemd for Running<'_> {
        fn active(&mut self, unit: &str) -> Result<bool, String> {
            assert!(self.records.lock().is_err());
            Ok(self.states[unit])
        }
        fn systemctl(&mut self, args: &[&str]) -> Result<(), String> {
            assert!(self.records.lock().is_err());
            self.calls.push(args.join(" "));
            match args {
                ["stop", unit] => {
                    self.states.insert((*unit).into(), false);
                }
                ["restart", unit] => {
                    self.states.insert((*unit).into(), true);
                }
                ["try-restart", _] | ["daemon-reload"] => {}
                _ => panic!("unexpected {args:?}"),
            }
            Ok(())
        }
    }
    let root = Root::new();
    let config = root.config();
    let paths = pai_update::developer::Paths::new(&config.control_dropin);
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(pai_update::developer::BRIDGE), "unit").unwrap();
    // The former independent flag cannot keep the kit on after the app says Off.
    let obsolete = root.0.join("etc/lampOS/kit/on");
    fs::create_dir_all(obsolete.parent().unwrap()).unwrap();
    fs::write(&obsolete, "on\n").unwrap();
    let (folder, records) = records_folder("connect-kit-live");
    let mut units = Running {
        records: &records,
        states: BTreeMap::from([
            ("pai-bridge.service".into(), false),
            ("pai-eyes.service".into(), true),
            ("pai-tasks.service".into(), true),
            ("pai-control.service".into(), true),
        ]),
        calls: Vec::new(),
    };
    let mut ears = idle();
    let began = std::time::Instant::now();
    // Read only after the fixture has created the systemd directory whose
    // owner Paths::new uses for unprivileged installations.
    let paths = pai_update::developer::Paths::new(&config.control_dropin);
    assert!(paths.enabled().unwrap());
    assert!(!paths.flag.exists());
    for on in [true, false, true, false] {
        units.calls.clear();
        let line = json!({"control": on}).to_string();
        let reply =
            change::close_before_answer(&line, &config, true, &records, &mut ears, &mut units)
                .unwrap()
                .0;
        assert!(reply.get("done").is_some(), "{reply}");
        let paths = pai_update::developer::Paths::new(&config.control_dropin);
        assert_eq!(paths.enabled().unwrap(), on);
        if !on {
            assert_eq!(
                fs::read_to_string(&paths.flag).unwrap(),
                pai_update::developer::OFF
            );
            assert!(
                change::parse(r#"{"local_agent":true}"#, &config)
                    .unwrap_err()
                    .contains("turn developer access on first")
            );
        }
        assert_eq!(units.states[pai_update::developer::BRIDGE], on);
        assert_eq!(units.calls.first().unwrap(), "stop pai-bridge.service");
        assert!(units.calls.contains(&"restart pai-tasks.service".into()));
        assert!(units.calls.contains(&"restart pai-control.service".into()));
        if on {
            assert_eq!(units.calls.last().unwrap(), "restart pai-bridge.service");
            assert_eq!(
                fs::read_to_string(&config.control_dropin).unwrap(),
                change::CONTROL_DROPIN_TEXT
            );
        }
    }
    eprintln!(
        "four Connect SDK toggles, synthetic systemd, request-to-done: {} us",
        began.elapsed().as_micros()
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn connect_sdk_on_without_a_bridge_unit_refuses_while_installation_holds_the_lock() {
    let root = Root::new();
    let config = root.config();
    let records = pai_update::records::Records::new(root.0.join("update"));
    let paths = pai_update::developer::Paths::new(&config.control_dropin);
    assert!(!paths.installed());
    let _installer = records.lock().unwrap();
    let mut ears = idle();
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let (reply, done) = change::close_before_answer(
        r#"{"control":true}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert_eq!(reply, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(done.is_none());
    assert_eq!(ears.now, 8 * S);
    assert!(!config.control_dropin.exists());
    assert!(!paths.pending.exists());
    assert!(units.calls.is_empty());
}

#[test]
fn connect_sdk_rechecks_installation_after_waiting_for_both_on_and_off() {
    use std::{cell::RefCell, rc::Rc};
    for on in [true, false] {
        let root = Root::new();
        let config = root.config();
        if !on {
            assert!(answer(r#"{"control":true}"#, &config, true).1.is_some());
        }
        let records = pai_update::records::Records::new(root.0.join("update"));
        let paths = pai_update::developer::Paths::new(&config.control_dropin);
        assert!(!paths.installed());
        let installer = Rc::new(RefCell::new(Some(records.lock().unwrap())));
        let letting = installer.clone();
        let units_path = paths.units.clone();
        let choice = config.control_dropin.clone();
        let mut ears = Script {
            now: 0,
            at: Box::new(move |now| {
                if now >= 3 * S && letting.borrow().is_some() {
                    // The request must not change the choice during installation.
                    assert_eq!(choice.exists(), !on);
                    fs::create_dir_all(&units_path).unwrap();
                    if on {
                        // The newly installed product has a persisted Off choice.
                        fs::create_dir_all(choice.parent().unwrap()).unwrap();
                        fs::write(&choice, pai_update::developer::OFF).unwrap();
                    }
                    fs::write(units_path.join(pai_update::developer::BRIDGE), "unit").unwrap();
                    letting.borrow_mut().take();
                }
                Vec::new()
            }),
        };
        // All services, including a just-started Bridge on Off, report active.
        let mut units = Units {
            records: &records,
            calls: Vec::new(),
            stop_fails: false,
        };
        let (reply, _) = change::close_before_answer(
            &json!({"control": on}).to_string(),
            &config,
            true,
            &records,
            &mut ears,
            &mut units,
        )
        .unwrap();
        assert_eq!(ears.now, 3 * S);
        assert!(installer.borrow().is_none());
        assert_eq!(reply, json!({"done": {"on": on, "closed": !on}}));
        let paths = pai_update::developer::Paths::new(&config.control_dropin);
        assert_eq!(paths.enabled().unwrap(), on);
        assert_eq!(units.calls.first().unwrap().0, "stop pai-bridge.service");
        assert!(units.calls.iter().all(|(_, locked)| *locked));
        assert!(
            units
                .calls
                .iter()
                .any(|(call, _)| call == "restart pai-tasks.service")
        );
        assert_eq!(
            units
                .calls
                .iter()
                .any(|(call, _)| call == "restart pai-bridge.service"),
            on
        );
        assert!(!paths.pending.exists());
        assert!(records.lock().is_ok());
    }
}

#[test]
fn legacy_connect_sdk_on_writes_and_restarts_under_one_lock_before_reply() {
    let root = Root::new();
    let config = root.config();
    let records = pai_update::records::Records::new(root.0.join("update"));
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    let mut ears = idle();
    let (reply, done) = change::close_before_answer(
        r#"{"control":true}"#,
        &config,
        true,
        &records,
        &mut ears,
        &mut units,
    )
    .unwrap();
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(!done.unwrap().restart_control);
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".into(), true),
            ("restart pai-control.service".into(), true)
        ]
    );
    assert_eq!(
        fs::read_to_string(&config.control_dropin).unwrap(),
        change::CONTROL_DROPIN_TEXT
    );
    assert!(records.lock().is_ok());
}

/// #10758: `agents.model.set` or `remove` owes pai-cloud alone
/// (`restart_voice: false, restart_cloud: true`). Its restart is published
/// as owed before the reply and paid by the settle: pai-cloud is
/// try-restarted, the voice and Phonon never.
#[test]
fn a_cloud_only_change_restarts_pai_cloud_alone() {
    use pai_setup::keys::{self, Done, Owed};
    let (folder, records) = records_folder("keys-owed-cloud-only");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let mut readers = Readers::started_on(folder.join("phonon.voice"));
    let done = Done {
        restart_voice: false,
        restart_cloud: true,
        restart_phonon: false,
        said: "the agents' model was set".to_owned(),
    };
    let mut out = Vec::new();
    let (done, published, delivered) =
        keys::publish_then_reply(&json!({"done": {}}), Some(done), &owed_file, &mut out);
    assert!(delivered.is_ok() && done.is_some());
    assert_eq!(published.generation, Some(1));
    assert_eq!(
        Owed::read(&owed_file),
        Owed {
            voice: false,
            cloud: true,
            phonon: false
        }
    );
    let said = keys::settle_restarts_within(
        published,
        &owed_file,
        &mut resting(),
        &records,
        &mut readers,
        keys::settle_bound(true),
    );
    assert_eq!(readers.calls, ["try-restart pai-cloud.service"], "{said:?}");
    assert!(Owed::read(&owed_file).is_empty());
    let _ = fs::remove_dir_all(folder);
}

/// Sixth's P3 on #9846: a request that owes nothing itself (`keys.get`)
/// gives an earlier change's debt one pass and leaves. In a room that never
/// rests, three page loads each end within `ONE_PASS_MOST`, restart nothing
/// and leave the debt owed, so they no longer hold the socket's connections
/// for half an hour beside the change's own helper. Once the room rests, one
/// such pass pays the debt.
#[test]
fn a_request_that_changes_nothing_makes_one_pass_and_leaves() {
    use pai_setup::keys::{self, Owed};
    let (folder, records) = records_folder("keys-owed-one-pass");
    fs::create_dir_all(&folder).unwrap();
    let owed_file = folder.join("restart-owed");
    let choice = folder.join("phonon.voice");
    fs::write(&choice, "kept").unwrap();
    let mut readers = Readers::started_on(choice.clone());
    keys::owe(&phonon_removed(), &owed_file).unwrap();
    fs::remove_file(&choice).unwrap();
    let owed = Owed {
        voice: true,
        cloud: false,
        phonon: true,
    };
    for _ in 0..3 {
        let mut ears = Script {
            now: 0,
            at: Box::new(|_| vec![Heard::State(Voice::Speaking), Heard::Speech]),
        };
        let said = keys::settle_restarts_within(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut readers,
            keys::ONE_PASS_MOST,
        );
        assert!(
            ears.now <= (keys::ONE_PASS_MOST + Duration::from_secs(1)).as_millis() as u64,
            "{} ms: {said:?}",
            ears.now
        );
        assert!(readers.calls.is_empty(), "{said:?}");
        assert_eq!(Owed::read(&owed_file), owed);
        assert!(
            !said.iter().any(|line| line.contains("trying again")),
            "{said:?}"
        );
        assert!(
            said.last().unwrap().contains("not made within 5 s (")
                && said.last().unwrap().contains("the restart stays owed"),
            "{said:?}"
        );
    }
    assert_eq!(readers.phonon_holds.as_deref(), Some("kept"));
    // A resting room while an update holds lamp-update's lock: the look again
    // is cut to the pass's bound, never the whole 10 s (Reviewer-lead's P2 on
    // #10028).
    {
        let _update = records.lock().unwrap();
        let mut ears = resting();
        let said = keys::settle_restarts_within(
            keys::publish(None, &owed_file),
            &owed_file,
            &mut ears,
            &records,
            &mut readers,
            keys::ONE_PASS_MOST,
        );
        assert!(
            ears.now <= (keys::ONE_PASS_MOST + Duration::from_secs(1)).as_millis() as u64,
            "{} ms: {said:?}",
            ears.now
        );
        assert!(readers.calls.is_empty(), "{said:?}");
        assert_eq!(Owed::read(&owed_file), owed);
        assert!(
            said.last()
                .unwrap()
                .contains("not made within 5 s (an update was installing"),
            "{said:?}"
        );
    }
    // The room rests: the next page load's one pass pays it.
    let mut ears = resting();
    let said = keys::settle_restarts_within(
        keys::publish(None, &owed_file),
        &owed_file,
        &mut ears,
        &records,
        &mut readers,
        keys::ONE_PASS_MOST,
    );
    assert_eq!(
        readers.calls,
        [
            "restart pai-phonon.service",
            "try-restart pai-voice.service"
        ],
        "{said:?}"
    );
    assert_eq!(
        (&readers.phonon_holds, &readers.voice_holds),
        (&None, &None)
    );
    assert!(Owed::read(&owed_file).is_empty());
    let _ = fs::remove_dir_all(folder);
}

/// Reviewer-lead's P3 on #10028: the helper's bound follows whether its own
/// request owes a restart, the half hour, or only found an earlier debt, one
/// pass.
#[test]
fn only_a_request_that_owes_a_restart_waits_the_half_hour() {
    use pai_setup::keys;
    assert_eq!(keys::settle_bound(true), change::QUIET_MOST);
    assert_eq!(keys::settle_bound(false), keys::ONE_PASS_MOST);
    assert!(keys::ONE_PASS_MOST < change::UPDATE_LOOK_EVERY);
}
