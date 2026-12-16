//! A retry is one more switch, not another start inside that switch.
use super::*;
use lamp_update::{records::Records, status};

const BODY: &str = "lamp-body.service";

fn records(lamp: &Lamp) -> Records {
    Records::new(lamp.root.join("var/lib/lampos-update"))
}

fn attempts(lamp: &Lamp) -> Option<u8> {
    let status = status::status(records(lamp).folder(), "idle", None, None);
    status.retry.map(|r| {
        assert_eq!(r.sequence, 3);
        assert_eq!(r.cause, "part_unwell");
        r.attempts
    })
}

fn ready() -> Lamp {
    let mut lamp = Lamp::new();
    lamp.publish(2, &[("lamp-body", "body 2")], &[]);
    assert_eq!(lamp.round(), Outcome::Switched(2));
    lamp.publish(3, &[("lamp-body", "body 3")], &[]);
    lamp
}

fn fail_start(lamp: &mut Lamp) {
    lamp.systemd
        .refused_restarts
        .extend([BODY.into(), BODY.into()]);
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack {
            sequence: 3,
            after: Ok(()),
            ..
        }
    ));
    assert_eq!(lamp.state()["installed"]["sequence"], 2);
    assert_eq!(lamp.state()["refused"][0]["kind"], "part_unwell");
}

#[test]
fn two_refused_body_starts_count_once_then_the_next_round_installs() {
    let mut lamp = ready();
    fail_start(&mut lamp);
    assert_eq!(attempts(&lamp), Some(1));
    lamp.config.apply = false;
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(attempts(&lamp), Some(1));
    lamp.config.apply = true;
    assert_eq!(lamp.round(), Outcome::Switched(3));
    assert!(lamp.state()["refused"].as_array().unwrap().is_empty());
    assert_eq!(attempts(&lamp), Some(2));
    assert_eq!(lamp.round(), Outcome::UpToDate(3));
}

#[test]
fn a_second_failure_is_final_even_after_an_owner_check_and_eviction() {
    let mut lamp = ready();
    fail_start(&mut lamp);
    fail_start(&mut lamp);
    assert_eq!(attempts(&lamp), Some(2));
    let calls = lamp.calls().len();
    let mut state = records(&lamp).peek_state();
    assert!(!state.forget_refusal(3));
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    state.refused.clear();
    records(&lamp).save_state(&state).unwrap();
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(lamp.calls().len(), calls);
    lamp.publish(4, &[("lamp-body", "body 4")], &[]);
    assert_eq!(lamp.round(), Outcome::Switched(4));
    assert_eq!(attempts(&lamp), None);
}

#[test]
fn a_cut_during_the_retry_never_buys_another_switch() {
    let mut lamp = ready();
    fail_start(&mut lamp);
    lamp.systemd.cut_at_reload = true;
    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lamp.round()));
    assert!(cut.is_err());
    assert_eq!(attempts(&lamp), Some(2));
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack { after: Ok(()), .. }
    ));
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(lamp.state()["refused"][0]["kind"], "cut_short");
}

#[test]
fn an_unwell_old_build_cannot_arm_or_spend_a_retry() {
    let mut lamp = ready();
    lamp.systemd
        .refused_restarts
        .extend([BODY.into(), BODY.into(), BODY.into()]);
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack { after: Err(_), .. }
    ));
    lamp.systemd.start(BODY);
    assert!(matches!(lamp.round(), Outcome::Refused(_)));

    let mut lamp = ready();
    fail_start(&mut lamp);
    lamp.systemd.status.insert(BODY.into(), HELD_STATUS.into());
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(attempts(&lamp), Some(1));
    lamp.systemd.status.clear();
    assert_eq!(lamp.round(), Outcome::Switched(3));
}

#[test]
fn skill_cut_short_and_unknown_refusals_have_no_startup_allowance() {
    let (mut lamp, _) = skill_refusals(r#"{"dance":{"other":"needs air"}}"#);
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(attempts(&lamp), None);
    assert!(lamp.calls().is_empty());

    for kind in [Some("cut_short"), Some("future"), Some("part_unwell"), None] {
        let mut lamp = ready();
        let mut state = records(&lamp).peek_state();
        let build = lamp_update::records::Build {
            sequence: 3,
            commit: format!("{:040}", 3),
        };
        state.refuse_as(&build, "lamp-body.service failed (failed)", kind, None);
        records(&lamp).save_state(&state).unwrap();
        assert!(matches!(lamp.round(), Outcome::Refused(_)));
        assert_eq!(attempts(&lamp), None);
    }
}

#[test]
fn immediate_restart_loop_gets_one_retry_but_later_health_errors_do_not() {
    let mut lamp = ready();
    lamp.publish(3, &[("lamp-body", "body 3 crashes")], &[]);
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack { after: Ok(()), .. }
    ));
    assert_eq!(attempts(&lamp), Some(1));
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack { after: Ok(()), .. }
    ));
    assert!(matches!(lamp.round(), Outcome::Refused(_)));

    let mut lamp = ready();
    lamp.publish(3, &[("lamp-body", "body 3 unwell")], &[]);
    assert!(matches!(
        lamp.round(),
        Outcome::RolledBack { after: Ok(()), .. }
    ));
    assert_eq!(attempts(&lamp), None);
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
}

#[test]
fn a_changed_target_or_missing_previous_identity_cannot_use_the_allowance() {
    let mut lamp = ready();
    fail_start(&mut lamp);
    let saved = records(&lamp).peek_state();
    let mut changed = saved.clone();
    changed.startup.as_mut().unwrap().target.commit = "f".repeat(40);
    records(&lamp).save_state(&changed).unwrap();
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    let mut unknown = saved.clone();
    unknown.installed = None;
    records(&lamp).save_state(&unknown).unwrap();
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    records(&lamp).save_state(&saved).unwrap();
    assert_eq!(lamp.round(), Outcome::Switched(3));
}

#[test]
fn a_hold_on_the_second_attempt_cannot_lapse_after_a_reboot_or_a_day() {
    let mut lamp = ready();
    fail_start(&mut lamp);
    lamp.systemd.held_at_restart.push(BODY.into());
    assert!(matches!(lamp.round(), Outcome::RolledBack { .. }));
    let mut state = records(&lamp).peek_state();
    assert_eq!(state.refusal(3).unwrap().reason(), "held");
    assert_eq!(state.lapse_held(3, u64::MAX, Some("another-boot")), None);
    assert!(!state.forget_refusal(3));
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
}

#[test]
fn a_start_failure_after_an_owner_retried_hold_is_final() {
    let mut lamp = ready();
    lamp.systemd.held_at_restart.push(BODY.into());
    assert!(matches!(lamp.round(), Outcome::RolledBack { .. }));
    let records = records(&lamp);
    assert_eq!(records.peek_state().refusal(3).unwrap().reason(), "held");
    lamp.systemd.held_at_restart.clear();
    lamp.systemd.status.clear();

    lamp_update::app_check::drop_refusals(&records, &[3], &mut |_| {});
    assert!(records.peek_state().refusal(3).is_none());
    fail_start(&mut lamp);
    assert_eq!(attempts(&lamp), Some(2));
    let state = records.peek_state();
    assert!(state.refusal(3).unwrap().retried);
    assert!(!state.startup.unwrap().armed);

    let calls = lamp.calls().len();
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    lamp_update::app_check::drop_refusals(&records, &[3], &mut |_| {});
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(lamp.calls().len(), calls);
    assert_eq!(attempts(&lamp), Some(2));
}

#[test]
fn recovery_remembers_the_held_attempt_before_a_failed_start() {
    let mut lamp = ready();
    lamp.systemd.held_at_restart.push(BODY.into());
    assert!(matches!(lamp.round(), Outcome::RolledBack { .. }));
    lamp.systemd.held_at_restart.clear();
    lamp.systemd.status.clear();
    let records = records(&lamp);
    let mut state = records.peek_state();
    assert_eq!(state.refusal(3).unwrap().reason(), "held");
    state.refused[0].at_unix_ms = 0;
    records.save_state(&state).unwrap();

    lamp.systemd
        .refused_restarts
        .extend([BODY.into(), BODY.into()]);
    let mut starts = 0;
    lamp.systemd.at_call = Some(Box::new(move |call| {
        if call == "restart lamp-body.service" {
            starts += 1;
        }
        starts == 3
    }));
    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lamp.round()));
    assert!(cut.is_err());
    lamp.systemd.at_call = None;
    assert!(records.journal().unwrap().unwrap().startup.is_some());
    assert!(matches!(lamp.round(), Outcome::RolledBack { .. }));
    assert_eq!(attempts(&lamp), Some(2));
    let calls = lamp.calls().len();
    assert!(matches!(lamp.round(), Outcome::Refused(_)));
    assert_eq!(lamp.calls().len(), calls);
}
