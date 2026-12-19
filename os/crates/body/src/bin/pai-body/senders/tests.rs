use super::*;

const LAMPOS: u32 = 990;

/// A caller as the bus names it: the unit its cgroup named, if any.
fn caller(uid: u32, unit: Option<&str>) -> Option<Caller> {
    Some(Caller {
        pid: 4242,
        uid,
        unit: unit.map(str::to_owned),
    })
}

#[test]
fn a_sender_the_body_cannot_name_is_refused_and_counted() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    assert_eq!(judge.allow(None, Kind::Plain), Err(Refusal::Unnamed));
    // Credentials with no unit: the process gone, or in no system service
    // (a login user's own unit of the same name names none).
    assert_eq!(
        judge.allow(caller(LAMPOS, None).as_ref(), Kind::Plain),
        Err(Refusal::NoUnit)
    );
    assert_eq!(judge.refused(Refusal::Unnamed), 1);
    assert_eq!(judge.refused(Refusal::NoUnit), 1);
}

#[test]
fn only_root_and_the_five_parts_as_the_lamp_user_are_let_in() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    assert_eq!(
        judge.allow(caller(0, None).as_ref(), Kind::Plain),
        Ok(Who::Root)
    );
    for (unit, part) in [
        ("pai-voice.service", Unit::Voice),
        ("pai-control.service", Unit::Control),
        ("pai-skills.service", Unit::Skills),
        ("pai-addons.service", Unit::Addons),
        ("pai-bridge.service", Unit::Bridge),
    ] {
        assert_eq!(
            judge.allow(caller(LAMPOS, Some(unit)).as_ref(), Kind::Plain),
            Ok(Who::Part(part))
        );
    }
    // Another lamp program, and a user that is not the lamp's.
    assert_eq!(
        judge.allow(
            caller(LAMPOS, Some("pai-tasks.service")).as_ref(),
            Kind::Plain
        ),
        Err(Refusal::NoUnit)
    );
    assert_eq!(
        judge.allow(
            caller(1000, Some("pai-voice.service")).as_ref(),
            Kind::Plain
        ),
        Err(Refusal::User)
    );
}

/// The unit must be one of the five exactly: a lookalike name, a drop-in
/// folder, a template instance or an empty name is not one of them.
#[test]
fn a_unit_name_that_only_looks_like_a_part_is_refused() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    for name in [
        "pai-voice-evil.service",
        "pai-bridge-evil.service",
        "pai-bridge@x.service",
        "pai-voice.service.d",
        "pai-voice@x.service",
        "pai-voice",
        "xpai-voice.service",
        "",
    ] {
        assert_eq!(
            judge.allow(caller(LAMPOS, Some(name)).as_ref(), Kind::Plain),
            Err(Refusal::NoUnit),
            "{name:?}"
        );
    }
}

#[test]
fn voice_and_addons_may_not_send_a_whole_move() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    for unit in ["pai-voice.service", "pai-addons.service"] {
        assert_eq!(
            judge.allow(caller(LAMPOS, Some(unit)).as_ref(), Kind::Move),
            Err(Refusal::Kind)
        );
    }
    assert_eq!(
        judge.allow(caller(0, None).as_ref(), Kind::Move),
        Err(Refusal::Kind)
    );
    for unit in ["pai-control.service", "pai-skills.service"] {
        assert!(
            judge
                .allow(caller(LAMPOS, Some(unit)).as_ref(), Kind::Move)
                .is_ok()
        );
    }
}

#[test]
fn a_claim_above_the_senders_ceiling_is_lowered() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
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
    let mut off = Judge::with(Some(LAMPOS), None, false);
    assert_eq!(
        off.allow(caller(1000, None).as_ref(), Kind::Plain),
        Err(Refusal::User)
    );
    let mut on = Judge::with(Some(LAMPOS), Some(1000), false);
    assert_eq!(
        on.allow(caller(1000, None).as_ref(), Kind::Move),
        Ok(Who::Own)
    );
    assert_eq!(
        on.allow(caller(1001, None).as_ref(), Kind::Plain),
        Err(Refusal::User)
    );
    // On a lamp, an unnamed datagram is never the developer's; on a
    // laptop that names nobody, it is.
    assert_eq!(on.allow(None, Kind::Plain), Err(Refusal::Unnamed));
    let mut laptop = Judge::with(Some(LAMPOS), Some(1000), true);
    assert_eq!(laptop.allow(None, Kind::Plain), Ok(Who::Own));
    let mut laptop_off = Judge::with(Some(LAMPOS), None, true);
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
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    let start = Instant::now();
    assert_eq!(judge.said(start), None, "nothing refused, nothing said");
    judge.allow(None, Kind::Plain).unwrap_err();
    judge.allow(None, Kind::Plain).unwrap_err();
    judge
        .allow(caller(1234, None).as_ref(), Kind::Plain)
        .unwrap_err();
    assert_eq!(judge.said(start), None, "the minute has not gone");
    let line = judge.said(start + Duration::from_secs(61)).unwrap();
    assert_eq!(
        line,
        "pai-body: requests turned away in the last minute: 2 no sender named, 1 sender's user not served"
    );
    assert_eq!(judge.said(start + Duration::from_secs(200)), None);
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

/// Tutorial 6 sends a three-frame move through the bridge (`lamp.move`): the
/// bridge's unit is let in with a whole move, at the conversation's level, and
/// may replace a move of its name (the PhysicalAI SDK is fully open in developer mode).
#[test]
fn the_bridge_may_send_a_whole_move() {
    let mut judge = Judge::with(Some(LAMPOS), None, false);
    let who = judge
        .allow(
            caller(LAMPOS, Some("pai-bridge.service")).as_ref(),
            Kind::Move,
        )
        .expect("the bridge's move is let in");
    assert_eq!(who, Who::Part(Unit::Bridge));
    assert_eq!(Judge::ceiling(who), Judge::ceiling(Who::Part(Unit::Skills)));
}

#[test]
fn a_lamp_whose_parts_run_as_the_bodys_own_user_is_judged_by_unit() {
    // two older lamp models run every part, the body too, as one login
    // user and have no `pai`: their parts are the five units, by name.
    const LOGIN: u32 = 1000;
    let mut judge = Judge::with(None, None, false).serving_body_user(LOGIN);
    assert_eq!(
        judge.allow(
            caller(LOGIN, Some("pai-skills.service")).as_ref(),
            Kind::Move
        ),
        Ok(Who::Part(Unit::Skills))
    );
    assert_eq!(
        judge.allow(
            caller(LOGIN, Some("pai-voice.service")).as_ref(),
            Kind::Plain
        ),
        Ok(Who::Part(Unit::Voice))
    );
    // A login shell or any other service of that user is still nobody.
    assert_eq!(
        judge.allow(caller(LOGIN, None).as_ref(), Kind::Plain),
        Err(Refusal::NoUnit)
    );
    assert_eq!(
        judge.allow(
            caller(LOGIN, Some("pai-skills-evil.service")).as_ref(),
            Kind::Plain
        ),
        Err(Refusal::NoUnit)
    );
    // Another user is refused whatever unit it claims, and root is root.
    assert_eq!(
        judge.allow(
            caller(LOGIN + 1, Some("pai-skills.service")).as_ref(),
            Kind::Plain
        ),
        Err(Refusal::User)
    );
    assert_eq!(
        judge.allow(caller(0, None).as_ref(), Kind::Plain),
        Ok(Who::Root)
    );
    // A body run by root adds no user: nothing but root and the lamp user.
    let mut as_root = Judge::with(Some(LAMPOS), None, false).serving_body_user(0);
    assert_eq!(
        as_root.allow(
            caller(LOGIN, Some("pai-skills.service")).as_ref(),
            Kind::Plain
        ),
        Err(Refusal::User)
    );
}

/// What each lamp's deploy folder says: the five units that send to the body
/// run as the body's own user or as root, or the judge turns them away there.
#[test]
fn every_lamps_deployed_parts_run_as_a_user_the_judge_lets_in() {
    let deploy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy");
    let user = |path: &std::path::Path| {
        std::fs::read_to_string(path).ok().and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("User=")
                    .map(|user| user.trim().to_owned())
            })
        })
    };
    let mut checked = 0;
    for entry in std::fs::read_dir(&deploy).unwrap() {
        let folder = entry.unwrap().path();
        let Some(body) = user(&folder.join("pai-body.service")) else {
            continue;
        };
        for unit in [
            "pai-voice",
            "pai-control",
            "pai-skills",
            "pai-addons",
            "pai-bridge",
        ] {
            let Some(runs_as) = user(&folder.join(format!("{unit}.service"))) else {
                continue;
            };
            assert!(
                runs_as == "root" || runs_as == body,
                "{}: {unit} runs as {runs_as}, the body as {body}: the judge would turn it away",
                folder.display()
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 5,
        "only {checked} units found under {}",
        deploy.display()
    );
}
