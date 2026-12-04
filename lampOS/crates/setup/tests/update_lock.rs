//! Setup's helpers under lamp-update's lock (#4490, #4485, the app's restart
//! and shutdown, lamp-control's developer setting), in a binary of their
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
use lamp_msgs::Voice;
use lamp_setup::change::{self, answer};
use lamp_update::quiet::Heard;
use serde_json::json;
use std::{fs, path::PathBuf, sync::atomic::Ordering, time::Duration};

/// A zone's `lamp-schedule` restart waits for the quiet and then for no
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
    let records = lamp_update::records::Records::new(folder.clone());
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
        lamp_update::quiet::QUIET,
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
        lamp_update::quiet::QUIET,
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
        lamp_update::quiet::QUIET,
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
    use lamp_keeper::restart::{INSTALLING, REQUEST, SHUTDOWN_REQUEST};
    let folder = std::env::temp_dir().join(format!(
        "lsc-power-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let records = lamp_update::records::Records::new(folder.clone());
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
    let records = lamp_update::records::Records::new(root.0.join("update"));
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
        json!({"refused": "language must be one of en, vi, ja, zh, ko, fr, da"})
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
    let records = lamp_update::records::Records::new(root.0.join("update"));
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

fn records_folder(name: &str) -> (PathBuf, lamp_update::records::Records) {
    let folder = std::env::temp_dir().join(format!(
        "lsc-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    (folder.clone(), lamp_update::records::Records::new(folder))
}

/// systemd as the test sees it: each call, and whether lamp-update's lock
/// was held when it came; `stop` fails when told to.
struct Units<'a> {
    records: &'a lamp_update::records::Records,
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
/// removed, reload and restart under it (a restart, not a stop: lamp-control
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
            ("restart lamp-control.service".to_owned(), true)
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
    // None there: still selected under the lock, but no service work. On is not this path.
    assert!(
        change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).is_none()
    );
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
            ("restart lamp-control.service".to_owned(), true)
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
    assert_eq!(units.calls[1].0, "restart lamp-control.service");
    // A leftover agent drop-in with developer access off: off restarts too.
    fs::write(&config.agent_dropin, "x").unwrap();
    let mut units = Units {
        records: &records,
        calls: Vec::new(),
        stop_fails: false,
    };
    drop(records.lock().ok());
    change::close_before_answer(off, &config, true, &records, &mut ears, &mut units).unwrap();
    assert_eq!(units.calls[1].0, "restart lamp-control.service");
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
    assert_eq!(units.calls[1].0, "restart lamp-control.service");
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
    assert_eq!(units.calls[1].0, "stop lamp-control.service");
    // The words say the unit was stopped but comes back while a drop-in is there.
    assert!(
        reply["refused"]
            .as_str()
            .unwrap()
            .contains("lamp-control was stopped for now"),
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
        change::make_agent_account(line, &config, true, &records, ears, accts)
    };
    // Developer access off: nothing made (the refusal in words is parse's).
    assert!(make(&mut accts, &mut ears, on).is_none() && accts.calls.is_empty());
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
    let refused = make(&mut accts, &mut ears, on).unwrap();
    assert_eq!(refused, json!({"refused": change::CLOSE_INSTALLING}));
    assert!(accts.calls.is_empty());
    drop(update);
    // A user that cannot be made: said, and the drop-in is not written.
    accts.fail = Some("user");
    let refused = make(&mut accts, &mut ears, on).unwrap();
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
    assert!(make(&mut accts, &mut ears, on).is_none());
    assert_eq!(
        accts.calls,
        vec![
            "user lampagent lamp-agents".to_owned(),
            format!("folder {}", config.agent_folder.display()),
        ],
        "the group the failed try made is there already"
    );
    let (reply, done) = answer(on, &config, true);
    assert_eq!(reply, json!({"done": {"on": true}}));
    assert!(done.unwrap().restart_control);
    assert!(config.agent_dropin.exists());
    // All there: nothing more is made.
    accts.calls.clear();
    assert!(make(&mut accts, &mut ears, on).is_none() && accts.calls.is_empty());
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
        change::make_agent_account(on, &config2, true, &records, &mut ears, &mut none).is_none()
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
    assert_eq!(said, "lamp-control restarted on the developer setting");
    // Looked at every 10 s: free at 30 s.
    assert_eq!(ears.now, 30 * S);
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart lamp-control.service".to_owned(), true)
        ]
    );
    let _ = fs::remove_dir_all(folder);
}

/// #5500: a new room sounds yes from the app restarts lamp-ears under
/// lamp-update's lock alone, as lamp-control: no quiet, never in a round.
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
    assert_eq!(said, "lamp-ears restarted on the room sounds yes");
    assert_eq!(ears.now, 20 * S);
    assert_eq!(
        units.calls,
        vec![("try-restart lamp-ears.service".to_owned(), true)]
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
            ("start lamp-cmedia-speaker.service".to_owned(), true)
        ]
    );
    let _ = fs::remove_dir_all(folder);
}

/// #5883: the dev monitor goes the way developer access does, for
/// lamp-peek. On is answered with the drop-in written, then lamp-peek is
/// restarted under lamp-update's lock; off with the drop-in there stops
/// lamp-peek under the lock before the reply exists.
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
        "[Service]\nEnvironment=LAMP_PEEK=monitor\n"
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
    assert_eq!(said, "lamp-peek restarted on the dev monitor");
    assert_eq!(
        units.calls,
        vec![
            ("daemon-reload".to_owned(), true),
            ("restart lamp-peek.service".to_owned(), true)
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
            ("stop lamp-peek.service".to_owned(), true)
        ]
    );
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert_eq!(
        done.unwrap().said,
        "the dev monitor is off; lamp-peek stopped"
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
/// whether lamp-peek's kept turns were still there.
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
/// lamp-peek's kept turns, and the `.new` beside them, at once, but only
/// once lamp-peek stopped (its stop writes the turns over since its last
/// look). A stop that fails leaves them to lamp-peek's next start; a
/// removal that fails is said, never claimed. Root's unit may write the
/// folder, and the product's path is lamp-peek's.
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
            ("stop lamp-peek.service".to_owned(), true)
        ]
    );
    assert!(!kept.exists() && !kept_new.exists());
    assert_eq!(reply, json!({"done": {"on": false, "closed": true}}));
    assert_eq!(
        done.unwrap().said,
        "the dev monitor is off; lamp-peek stopped"
    );
    // A stop that fails: lamp-peek may still write them, so they stay.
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
        "the dev monitor is off; lamp-peek stopped; its kept turns could not be removed"
    ));
    assert!(!kept_new.exists());
    // The product's: lamp-peek's file, in a folder root's unit may write
    // and the reset wipes.
    let own: lamp_setup::serve::Config =
        serde_json::from_str(include_str!("../fixtures/serve-own-page.json")).unwrap();
    assert_eq!(own.monitor_kept, std::path::Path::new(change::MONITOR_KEPT));
    let unit = include_str!("../../../deploy/product/lamp-setup-change@.service");
    assert!(
        unit.lines()
            .any(|line| line.starts_with("ReadWritePaths=")
                && line.contains(" -/var/lib/lampos-peek"))
    );
    let plan: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/reset-plan-product.json")).unwrap();
    assert!(
        plan["wipe"]
            .as_array()
            .unwrap()
            .iter()
            .any(|wiped| wiped == "/var/lib/lampos-peek")
    );
    let _ = fs::remove_dir_all(folder);
}

/// A person's key saved or removed (#8710, the lead's call, 26 Nov): the
/// voice restarts to take it after 1 s of quiet, not an update's 45 s, so
/// the next words already go the new way; never in a turn. At rest: the
/// lock after 1 s. A turn in flight until 20 s: waited out, then 1 s. A
/// zone's `lamp-schedule` restart still waits the update's 45 s.
#[test]
fn a_key_change_restarts_the_voice_after_one_second_of_quiet() {
    let folder = std::env::temp_dir().join(format!(
        "lsc-keyquiet-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let records = lamp_update::records::Records::new(folder.clone());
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
        lamp_update::quiet::QUIET,
        change::QUIET_MOST,
    )
    .unwrap();
    assert_eq!(ears.now, 45 * S);
    drop(held);
    let _ = fs::remove_dir_all(folder);
}

/// #8735: a key change is answered first, then the voice restarts once the
/// lamp is quiet and no update is at work, under lamp-update's lock; a model
/// key's change restarts lamp-cloud 5 s after it, which #8742's forwarder needs
/// to load the key, and the journal says why. Never for ElevenLabs or
/// Deepgram.
#[test]
fn a_model_key_change_restarts_the_voice_then_lamp_cloud_once_quiet() {
    use lamp_setup::keys::{self, Check, Given, Store, Verdict};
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
        // The voice after 1 s of quiet (#8710); lamp-cloud 5 s after it, its
        // reply relayed by then (#8741, option b).
        assert_eq!(ears.now, if cloud { 6 * S } else { S }, "{line}");
        let mut want = vec![("try-restart lamp-voice.service".to_owned(), true)];
        if cloud {
            want.push(("try-restart lamp-cloud.service".to_owned(), true));
        }
        assert_eq!(units.calls, want, "{line}");
        assert_eq!(said.len(), want.len(), "{said:?}");
        if cloud {
            assert!(
                said[1].starts_with("lamp-cloud restarted to load the person's model key"),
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
        said[0].contains("the voice and lamp-cloud take them at its next start"),
        "{said:?}"
    );
    drop(update);
    let _ = fs::remove_dir_all(folder);
}

/// Option (b) on #8741: lamp-cloud restarts a fixed `CLOUD_AFTER_REPLY`
/// (5 s) after the voice's restart returns, under the same lock, with no
/// rest waited for: a room with sound (a 0-word line every ~40 s, kit-8735
/// runs 2 and 3) never gives 45 s of rest, and lamp-cloud must still load
/// the person's model key. The voice still restarts after 1 s of rest.
#[test]
fn lamp_cloud_restarts_5_s_after_the_voice_even_while_the_room_keeps_sounding() {
    use lamp_setup::keys::{self, Check, Given, Store, Verdict};
    use std::{cell::Cell, rc::Rc};
    struct Works;
    impl Check for Works {
        fn check(&mut self, _: &Given) -> Verdict {
            Verdict::Works
        }
    }
    struct Timed<'a> {
        clock: Rc<Cell<u64>>,
        records: &'a lamp_update::records::Records,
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
                ("try-restart lamp-voice.service".to_owned(), S, true),
                ("try-restart lamp-cloud.service".to_owned(), 6 * S, true),
            ],
            "busy {busy}: {said:?}"
        );
        assert!(
            said[1].starts_with("lamp-cloud restarted to load the person's model key"),
            "{said:?}"
        );
        let _ = fs::remove_dir_all(folder);
    }
}

/// #8754: Phonon chosen or removed restarts lamp-phonon before the voice,
/// both under lamp-update's lock once the lamp is quiet, so lamp-phonon
/// starts on the choice (or stops without it) and the voice, after it, says
/// what Phonon can't until it is ready; never lamp-cloud. A lamp without the
/// unit says so and the voice still restarts.
#[test]
fn a_phonon_choice_restarts_lamp_phonon_then_the_voice_once_quiet() {
    use lamp_setup::keys::{self, Done};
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
                ("restart lamp-phonon.service".to_owned(), true),
                ("try-restart lamp-voice.service".to_owned(), true),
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
    // A key's change leaves lamp-phonon alone.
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
        vec![("try-restart lamp-voice.service".to_owned(), true)]
    );
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn developer_kit_change_holds_lock_through_all_parts_and_never_reports_partial_success() {
    let root = Root::new();
    let config = root.config();
    let paths = lamp_update::developer::Paths::new(&config.control_dropin);
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(lamp_update::developer::BRIDGE), "unit").unwrap();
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
            .filter(|(c, _)| c == "restart lamp-tasks.service")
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
        records: &'a lamp_update::records::Records,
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
    let paths = lamp_update::developer::Paths::new(&config.control_dropin);
    fs::create_dir_all(&paths.units).unwrap();
    fs::write(paths.units.join(lamp_update::developer::BRIDGE), "unit").unwrap();
    // The former independent flag cannot keep the kit on after the app says Off.
    let obsolete = root.0.join("etc/lampOS/kit/on");
    fs::create_dir_all(obsolete.parent().unwrap()).unwrap();
    fs::write(&obsolete, "on\n").unwrap();
    let (folder, records) = records_folder("connect-kit-live");
    let mut units = Running {
        records: &records,
        states: BTreeMap::from([
            ("lamp-bridge.service".into(), false),
            ("lamp-eyes.service".into(), true),
            ("lamp-tasks.service".into(), true),
            ("lamp-control.service".into(), true),
        ]),
        calls: Vec::new(),
    };
    let mut ears = idle();
    let began = std::time::Instant::now();
    for on in [true, false, true, false] {
        units.calls.clear();
        let line = json!({"control": on}).to_string();
        let reply =
            change::close_before_answer(&line, &config, true, &records, &mut ears, &mut units)
                .unwrap()
                .0;
        assert!(reply.get("done").is_some(), "{reply}");
        let paths = lamp_update::developer::Paths::new(&config.control_dropin);
        assert_eq!(paths.enabled().unwrap(), on);
        assert_eq!(units.states[lamp_update::developer::BRIDGE], on);
        assert_eq!(units.calls.first().unwrap(), "stop lamp-bridge.service");
        assert!(units.calls.contains(&"restart lamp-tasks.service".into()));
        assert!(units.calls.contains(&"restart lamp-control.service".into()));
        if on {
            assert_eq!(units.calls.last().unwrap(), "restart lamp-bridge.service");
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
    let records = lamp_update::records::Records::new(root.0.join("update"));
    let paths = lamp_update::developer::Paths::new(&config.control_dropin);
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
        let records = lamp_update::records::Records::new(root.0.join("update"));
        let paths = lamp_update::developer::Paths::new(&config.control_dropin);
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
                    fs::write(units_path.join(lamp_update::developer::BRIDGE), "unit").unwrap();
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
        let paths = lamp_update::developer::Paths::new(&config.control_dropin);
        assert_eq!(paths.enabled().unwrap(), on);
        assert_eq!(units.calls.first().unwrap().0, "stop lamp-bridge.service");
        assert!(units.calls.iter().all(|(_, locked)| *locked));
        assert!(
            units
                .calls
                .iter()
                .any(|(call, _)| call == "restart lamp-tasks.service")
        );
        assert_eq!(
            units
                .calls
                .iter()
                .any(|(call, _)| call == "restart lamp-bridge.service"),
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
    let records = lamp_update::records::Records::new(root.0.join("update"));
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
            ("restart lamp-control.service".into(), true)
        ]
    );
    assert_eq!(
        fs::read_to_string(&config.control_dropin).unwrap(),
        change::CONTROL_DROPIN_TEXT
    );
    assert!(records.lock().is_ok());
}
