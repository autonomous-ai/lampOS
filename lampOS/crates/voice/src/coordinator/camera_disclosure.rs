//! The lifetime camera explanation rides the existing exact-words turn and
//! actual speaker completion. No say ticket's `begun` is evidence of hearing.
use super::*;
use crate::onboarding::camera_disclosure::{Binding, Local, Source, WORDS};

pub(super) fn poll(trace: &mut SessionState, at_us: u64) {
    if let Some(disclosure) = trace.camera_disclosure.as_mut() {
        disclosure.poll(at_us);
    }
}

pub(super) fn own_words(reply: &mut Option<Reply>, request: u64) {
    if let Some(current) = reply
        .as_mut()
        .filter(|current| current.owner.turn() == request)
        && let Some(permit) = current.camera_disclosure.as_mut()
    {
        permit.exact = true;
    }
}

/// The upgrade path is independent of modern walk metadata and remains
/// outside #9013's start guard. A fresh provision's initial-update evidence,
/// or the guarded walk's actual history/explicit command, selects setup.
pub(super) fn context(
    walk: Option<&crate::onboarding::Onboarding>,
    new_setup: bool,
) -> (bool, bool, bool) {
    let legacy_idle = walk.is_none_or(|walk| walk.camera_disclosure_legacy_idle());
    let setup_due =
        (!legacy_idle || new_setup) && walk.is_some_and(|walk| walk.camera_disclosure_due());
    let setup_allowed = walk.is_some_and(|walk| walk.under_way() == Some(true));
    let upgrade_allowed =
        !new_setup && (legacy_idle || walk.is_none_or(|walk| walk.under_way() == Some(false)));
    (setup_due, setup_allowed, upgrade_allowed)
}

/// True means revoke this turn through ordinary cancellation before output.
pub(super) fn refresh(trace: &SessionState, reply: Option<&mut Reply>, local: Local) -> bool {
    let Some(current) = reply else { return false };
    let Some(before) = current.camera_disclosure else {
        return false;
    };
    let permit = trace
        .camera_disclosure
        .as_ref()
        .and_then(|runner| runner.permit(before.binding, local));
    let Some(mut permit) = permit else {
        return true;
    };
    if matches!(current.cloud.outcome, Some(RequestOutcome::Failed { .. }))
        || current.notice.origin() != SpeechOrigin::Provider
        || current.down_line_said
    {
        return true;
    }
    permit.exact = before.exact;
    current.camera_disclosure = Some(permit);
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn begin(
    trace: &mut SessionState,
    owner: &mut Controller,
    reply: &mut Option<Reply>,
    queue: &mut VecDeque<ProviderInput>,
    local: Local,
    setup_due: bool,
    setup_allowed: bool,
    upgrade_allowed: bool,
    provider_session: Option<u64>,
    start: PlayoutStart,
    mut publish: impl FnMut(Snapshot) -> io::Result<()>,
) -> Result<Option<Snapshot>> {
    let Some(runner) = trace.camera_disclosure.as_mut() else {
        return Ok(None);
    };
    if let Some(source) = if setup_due {
        Some(Source::Setup)
    } else if upgrade_allowed {
        Some(Source::Upgrade)
    } else {
        None
    } && runner.eligible(source, local)
    {
        runner.reserve(source, owner.snapshot(now())?.boot(), local);
    }
    let Some(source) = runner.ready(local, setup_allowed, upgrade_allowed) else {
        return Ok(None);
    };
    let Some(session) = provider_session else {
        return Ok(None);
    };
    let words = crate::onboarding::said_as_is(WORDS).expect("canonical line has no quotes");
    let committed = commit_written_turn(
        owner,
        reply,
        queue,
        &words,
        false,
        "camera_disclosure",
        session,
        start,
        trace,
        &mut publish,
    );
    let snapshot = match committed {
        Ok(snapshot) => snapshot,
        Err(error) => {
            if let Some(runner) = trace.camera_disclosure.as_mut() {
                runner.abandon();
            }
            return Err(error);
        }
    };
    let Some(current) = reply.as_mut() else {
        return Ok(Some(snapshot));
    };
    let binding = Binding {
        boot: current.owner.boot(),
        turn: current.owner.turn(),
    };
    let runner = trace.camera_disclosure.as_mut().unwrap();
    if !runner.bind(binding) {
        runner.abandon();
        cancel_reply(owner, reply, trace, "camera_disclosure_binding_failed")?;
        queue.clear();
        let snapshot = owner.snapshot(now())?;
        publish(snapshot)?;
        return Ok(Some(snapshot));
    }
    current.camera_disclosure = runner.permit(binding, local);
    // A reconnect or route switch cannot replay an at-most-once line.
    current.cloud.same_session_only = true;
    current.cloud.movable = false;
    record(
        trace,
        json!({"kind":"camera_disclosure_bound","source":source,
        "owner":binding,"at_us":local.now_us,"boundary":"reserved durably; no audio claimed"}),
    )?;
    Ok(Some(snapshot))
}

pub(super) fn finished(
    trace: &mut SessionState,
    current: &Reply,
    pending: &Option<PendingSpeaker>,
    snapshot: Snapshot,
) {
    let Some(permit) = current.camera_disclosure else {
        return;
    };
    let delivery = if permit.exact {
        current.invitation_delivery(pending, snapshot, false)
    } else {
        crate::onboarding::Delivery::Unsaid
    };
    finish(trace, permit.binding, delivery);
}

pub(super) fn cancelled(trace: &mut SessionState, current: &Reply) {
    let Some(permit) = current.camera_disclosure else {
        return;
    };
    finish(
        trace,
        permit.binding,
        crate::onboarding::Delivery::unsettled(
            permit.exact && current.invitation_reached_speaker(),
        ),
    );
}

fn finish(trace: &mut SessionState, binding: Binding, delivery: crate::onboarding::Delivery) {
    let Some(runner) = trace.camera_disclosure.as_mut() else {
        return;
    };
    if !runner.finish(binding, delivery) {
        return;
    }
    runner.poll(monotonic_us());
    let _ = record(
        trace,
        json!({"kind":"camera_disclosure_finished", "owner":binding,
        "delivery":format!("{delivery:?}"),"at_us":monotonic_us(),
        "boundary":"actual output outcome; persistence queued separately; attempt never replayed"}),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onboarding::camera_disclosure::{
        Outcome,
        tests::{Fixture, local, until},
    };

    #[test]
    fn configured_upgrade_needs_no_walk_progress_or_modern_fields() {
        let fixture = Fixture::new();
        let mut walk = crate::onboarding::Onboarding::with_storage(
            fixture.paths.progress.clone(),
            fixture.service.client(),
        );
        walk.poll_storage(monotonic_us());
        assert!(walk.kept().steps.is_empty());
        assert_eq!(walk.kept().done_at_unix_ms, None);
        assert_eq!(walk.kept().walk_id, None);
        assert_eq!(context(Some(&walk), false), (false, true, true));
        assert_eq!(
            context(None, false),
            (false, false, true),
            "missing installed skill also permits catch-up"
        );
        assert_eq!(
            context(Some(&walk), true),
            (false, true, false),
            "fresh provision stays with setup"
        );
        let at_us = monotonic_us();
        let mut runner = fixture.runner(at_us);
        crate::onboarding::camera_disclosure::tests::reserve(
            &mut runner,
            Source::Upgrade,
            new_boot().unwrap(),
            at_us,
        );
        assert_eq!(fixture.outcome(), Some(Outcome::Reserved));
    }

    #[test]
    fn canonical_written_turn_is_not_admitted_until_reservation_is_durable() {
        let fixture = Fixture::new();
        let mut owner = Controller::new(new_boot().unwrap(), now());
        owner
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        owner
            .set_camera_permission(now(), Permission::Allowed)
            .unwrap();
        let until_us = MonoTime::from_micros(monotonic_us() + 1_000_000);
        owner
            .set_capture(now(), CaptureState::RetainingUntil(until_us))
            .unwrap();
        owner
            .set_admission(now(), AdmissionState::OpenUntil(until_us))
            .unwrap();
        let at_us = monotonic_us();
        let mut trace = SessionState::default();
        trace.camera_disclosure = Some(fixture.runner(at_us));
        let mut reply = None;
        let mut queue = VecDeque::new();
        assert!(
            begin(
                &mut trace,
                &mut owner,
                &mut reply,
                &mut queue,
                local(at_us),
                true,
                true,
                false,
                Some(1),
                PlayoutStart::default(),
                |_| Ok(())
            )
            .unwrap()
            .is_none()
        );
        assert!(reply.is_none() && queue.is_empty());
        assert!(owner.snapshot(now()).unwrap().owner().is_none());
        until(|| {
            poll(&mut trace, at_us);
            fixture.outcome() == Some(Outcome::Reserved)
        });
        // Poll the completion, not only the file visible before its fsync ack.
        until(|| {
            poll(&mut trace, at_us);
            begin(
                &mut trace,
                &mut owner,
                &mut reply,
                &mut queue,
                local(at_us),
                true,
                true,
                false,
                Some(1),
                PlayoutStart::default(),
                |_| Ok(()),
            )
            .unwrap()
            .is_some()
        });
        let current = reply.as_ref().unwrap();
        assert!(current.camera_disclosure.is_some());
        assert!(current.cloud.same_session_only);
        assert!(
            matches!(queue.front(), Some(ProviderInput::Written { text, look: false, quoted: false, .. })
            if crate::onboarding::own_words(text) == Some(WORDS))
        );
        let turn = current.owner.turn();
        own_words(&mut reply, turn + 1);
        assert!(!reply.as_ref().unwrap().camera_disclosure.unwrap().exact);
        own_words(&mut reply, turn);
        assert!(reply.as_ref().unwrap().camera_disclosure.unwrap().exact);
        cancel_reply(&mut owner, &mut reply, &mut trace, "test_interrupt").unwrap();
        fixture.flush(trace.camera_disclosure.as_mut().unwrap(), at_us);
        assert_eq!(fixture.outcome(), Some(Outcome::Unsaid));
    }
}
