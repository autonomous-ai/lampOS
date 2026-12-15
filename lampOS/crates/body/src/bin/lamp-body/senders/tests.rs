use super::*;
use std::cell::RefCell;

const LAMPOS: u32 = 990;

/// Processes as a test says they are: pid -> (start time, cgroup text).
#[derive(Default)]
struct Fake(RefCell<HashMap<u32, (u64, String)>>);

impl Fake {
    fn set(&self, pid: u32, started: u64, unit: &str) {
        self.0
            .borrow_mut()
            .insert(pid, (started, format!("0::/system.slice/{unit}\n")));
    }
}

impl Processes for &Fake {
    fn started(&self, pid: u32) -> Option<u64> {
        self.0.borrow().get(&pid).map(|(started, _)| *started)
    }
    fn cgroup(&self, pid: u32) -> Option<String> {
        self.0.borrow().get(&pid).map(|(_, text)| text.clone())
    }
}

fn peer(pid: u32, uid: u32) -> Option<Peer> {
    Some(Peer { pid, uid })
}

#[test]
fn a_sender_the_body_cannot_name_is_refused_and_counted() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    assert_eq!(judge.allow(None, Kind::Plain), Err(Refusal::Unnamed));
    // Credentials with no process behind them, or no cgroup unit.
    assert_eq!(
        judge.allow(peer(5, LAMPOS), Kind::Plain),
        Err(Refusal::NoUnit)
    );
    fake.set(6, 1, "user.slice/user-1000.slice/session-3.scope");
    assert_eq!(
        judge.allow(peer(6, LAMPOS), Kind::Plain),
        Err(Refusal::NoUnit)
    );
    assert_eq!(judge.refused(Refusal::Unnamed), 1);
    assert_eq!(judge.refused(Refusal::NoUnit), 2);
}

#[test]
fn only_root_and_the_four_parts_as_the_lamp_user_are_let_in() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    assert_eq!(judge.allow(peer(1, 0), Kind::Plain), Ok(Who::Root));
    for (pid, unit, part) in [
        (10, "lamp-voice.service", Unit::Voice),
        (11, "lamp-control.service", Unit::Control),
        (12, "lamp-skills.service", Unit::Skills),
        (13, "lamp-addons.service", Unit::Addons),
    ] {
        fake.set(pid, 100, unit);
        assert_eq!(
            judge.allow(peer(pid, LAMPOS), Kind::Plain),
            Ok(Who::Part(part))
        );
    }
    // Any other lamp program, and a user that is not the lamp's.
    fake.set(14, 100, "lamp-bridge.service");
    assert_eq!(
        judge.allow(peer(14, LAMPOS), Kind::Plain),
        Err(Refusal::NoUnit)
    );
    fake.set(15, 100, "lamp-voice.service");
    assert_eq!(judge.allow(peer(15, 1000), Kind::Plain), Err(Refusal::User));
}

#[test]
fn a_whole_move_comes_only_from_skills_and_control() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    for (pid, unit) in [(10, "lamp-voice.service"), (13, "lamp-addons.service")] {
        fake.set(pid, 1, unit);
        assert_eq!(
            judge.allow(peer(pid, LAMPOS), Kind::Move),
            Err(Refusal::Kind)
        );
    }
    assert_eq!(judge.allow(peer(1, 0), Kind::Move), Err(Refusal::Kind));
    for (pid, unit) in [(11, "lamp-control.service"), (12, "lamp-skills.service")] {
        fake.set(pid, 1, unit);
        assert!(judge.allow(peer(pid, LAMPOS), Kind::Move).is_ok());
    }
}

#[test]
fn a_process_id_given_to_another_process_is_looked_up_again() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    fake.set(20, 100, "lamp-skills.service");
    assert_eq!(
        judge.allow(peer(20, LAMPOS), Kind::Move),
        Ok(Who::Part(Unit::Skills))
    );
    // The skills process ends; the id is given to a login shell's child.
    fake.set(20, 200, "user.slice/user-1000.slice/session-3.scope");
    assert_eq!(
        judge.allow(peer(20, LAMPOS), Kind::Move),
        Err(Refusal::NoUnit)
    );
    // And to a part of another unit: still not skills'.
    fake.set(20, 300, "lamp-addons.service");
    assert_eq!(
        judge.allow(peer(20, LAMPOS), Kind::Move),
        Err(Refusal::Kind)
    );
}

#[test]
fn a_claim_above_the_senders_ceiling_is_lowered() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    let addons = Who::Part(Unit::Addons);
    assert_eq!(
        judge.clamp(addons, Priority::Person, true),
        (Priority::Idle, false, true)
    );
    let skills = Who::Part(Unit::Skills);
    // A request with no priority is the conversation's, as before; a claim
    // above it is lowered.
    assert_eq!(
        judge.clamp(skills, Priority::Conversation, true),
        (Priority::Conversation, true, false)
    );
    assert_eq!(
        judge.clamp(skills, Priority::Skill, true),
        (Priority::Skill, true, false)
    );
    assert_eq!(
        judge.clamp(skills, Priority::Person, true),
        (Priority::Conversation, true, true)
    );
    assert_eq!(
        judge.clamp(Who::Part(Unit::Voice), Priority::Conversation, false),
        (Priority::Conversation, false, false)
    );
    assert_eq!(
        judge.clamp(Who::Part(Unit::Voice), Priority::Person, false),
        (Priority::Conversation, false, true)
    );
}

#[test]
fn the_developers_own_user_is_let_in_only_when_asked() {
    let fake = Fake::default();
    let mut off = Judge::with(&fake, Some(LAMPOS), None, false);
    assert_eq!(off.allow(peer(30, 1000), Kind::Plain), Err(Refusal::User));
    let mut on = Judge::with(&fake, Some(LAMPOS), Some(1000), false);
    assert_eq!(on.allow(peer(30, 1000), Kind::Move), Ok(Who::Own));
    assert_eq!(on.allow(peer(30, 1001), Kind::Plain), Err(Refusal::User));
    // On a lamp, an unnamed datagram is never the developer's; on a
    // laptop that names nobody, it is.
    assert_eq!(on.allow(None, Kind::Plain), Err(Refusal::Unnamed));
    let mut laptop = Judge::with(&fake, Some(LAMPOS), Some(1000), true);
    assert_eq!(laptop.allow(None, Kind::Plain), Ok(Who::Own));
    let mut laptop_off = Judge::with(&fake, Some(LAMPOS), None, true);
    assert_eq!(laptop_off.allow(None, Kind::Plain), Err(Refusal::Unnamed));
}

/// The product's body runs as root or the lamp's user: the argument is
/// refused there, so no unit file can turn the check off on a lamp.
#[test]
fn own_user_is_refused_for_root_and_for_the_lamp_user() {
    assert!(own_user_allowed(0, Some(LAMPOS)).is_err());
    assert!(own_user_allowed(LAMPOS, Some(LAMPOS)).is_err());
    assert_eq!(own_user_allowed(1000, Some(LAMPOS)), Ok(1000));
    assert_eq!(own_user_allowed(1000, None), Ok(1000));
}

#[test]
fn refusals_are_said_as_numbers_once_a_minute() {
    let fake = Fake::default();
    let mut judge = Judge::with(&fake, Some(LAMPOS), None, false);
    let start = Instant::now();
    assert_eq!(judge.said(start), None, "nothing refused, nothing said");
    judge.allow(None, Kind::Plain).unwrap_err();
    judge.allow(None, Kind::Plain).unwrap_err();
    judge.allow(peer(1, 1234), Kind::Plain).unwrap_err();
    assert_eq!(judge.said(start), None, "the minute has not gone");
    let line = judge.said(start + Duration::from_secs(61)).unwrap();
    assert_eq!(
        line,
        "lamp-body: requests turned away in the last minute: 2 no sender named, 1 sender's user not served"
    );
    assert_eq!(judge.said(start + Duration::from_secs(200)), None);
}

#[test]
fn the_start_time_is_read_from_after_the_commands_closing_bracket() {
    let stat = "42 (lamp (voice) x) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 12345 20 21";
    assert_eq!(start_of(stat), Some(12345));
    assert_eq!(start_of("garbage"), None);
}

#[test]
fn a_move_is_told_from_a_mood_by_its_key() {
    assert_eq!(
        Kind::of(br#"{"move":{"name":"x","step_ms":20,"frames":[]}}"#),
        Kind::Move
    );
    assert_eq!(Kind::of(br#"{"gesture":"nod"}"#), Kind::Plain);
    assert_eq!(
        Kind::of(br#"{"mood":"listening","level":128}"#),
        Kind::Plain
    );
    assert_eq!(Kind::of(b"not json"), Kind::Plain);
}

/// No unit file the lamp ships passes `--accept-own-user`: it is for the
/// virtual lamp, and the body refuses it as root and as the lamp's user.
#[test]
fn no_unit_the_lamp_ships_passes_accept_own_user() {
    fn walk(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "service") {
                found.push(path);
            }
        }
    }
    let deploy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy");
    let mut units = Vec::new();
    walk(&deploy, &mut units);
    assert!(
        units.len() > 5,
        "the unit files were not found under {deploy:?}"
    );
    for unit in units {
        let text = std::fs::read_to_string(&unit).unwrap();
        assert!(
            !text.contains("accept-own-user"),
            "{} passes --accept-own-user",
            unit.display()
        );
    }
}
