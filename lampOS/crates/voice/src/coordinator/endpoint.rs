//! Opt-in end-of-turn confirmation for the directed session.
//!
//! The model runs only in the separate `lamp-turn-end` process. The
//! coordinator holds a non-blocking client: loading, a missing model, failure,
//! recovery and shutdown are observed states, and every pause without a usable
//! verdict ends on the unchanged silence window. Nothing here waits for the
//! worker; its process lifetime is supervised by the client, not by `Rig`.
#[cfg(test)]
use crate::scenario_clock::monotonic_us;
use crate::{
    activity::{ConfirmPolicy, TurnDetector},
    options::{DirectedOptions, Endpoint, TurnTaking},
};
#[cfg(not(test))]
use lamp_ipc::monotonic_us;
use lamp_turn_end_wire::{
    Availability, Classifier, Limits, Monitor, ProcessClassifier, Report, SMART_TURN_MODEL_FILE,
    SMART_TURN_MODEL_SHA256, Teardown, WORKER_EXECUTABLE, WorkerCommand,
};
use serde_json::{Value, json};
use std::{io, path::Path, time::Duration};

/// Speech blocks a line under the commit's floor needs to be sent to the
/// end-of-turn model too (`ConfirmPolicy::short_verdict_blocks`, #2135):
/// 0.2 s, so a word ("Yes.") is asked, and a click or a cough's scrap is
/// not.
pub const SHORT_VERDICT_BLOCKS: u16 = 20;

/// The short lines' floor under the profile's own `least`: none with no
/// floor to go under.
fn short_verdict_blocks(least: u16) -> u16 {
    if least > SHORT_VERDICT_BLOCKS {
        SHORT_VERDICT_BLOCKS
    } else {
        0
    }
}

/// The commit's floor (`ConfirmPolicy::least_speech_blocks`) in ms of
/// speech, the line's start counted toward it (`ConfirmPolicy::count_start`).
/// On lamp-4ace a third of whole played day lines ended as
/// `silence_fallback: short`, never asked, at 600 ms, not the 400 ms commit
/// (the first builder on #2602, 22 Oct 04:28). At 400 ms the replay
/// committed "Hey Lamp," said alone (about 0.6 s of speech, the start
/// counted), the very line the 0.8 s floor was set for on 14 Oct (#2751, 22
/// Oct 06:10); at 500 that name alone is held by the call's wait
/// (`--call-wait-ms`, #782), not by the floor.
pub const LEAST_SPEECH_MS: u16 = 500;

/// [`LEAST_SPEECH_MS`] under the profile's own floor of `least` blocks;
/// none for a profile with no floor or a lower one.
fn least_speech_ms(least: u16) -> Option<u16> {
    (LEAST_SPEECH_MS <= least.saturating_mul(10)).then_some(LEAST_SPEECH_MS)
}

/// Under this verdict probability the line is held to the unfinished window
/// (`ConfirmPolicy::incomplete_probability`, `incomplete_blocks`, 1.5 s). The
/// first builder's night A/B on lamp-4ace (22 Oct): of 110 Ends, 36 were
/// uncertain verdicts ended at the 600 ms window, 17 of them at p 0.2 or
/// under, while people's lines split into 2 to 4 pieces at natural pauses of
/// 0.6 to 1.4 s.
pub const UNFINISHED_BELOW: f32 = 0.5;

/// The silence an uncertain verdict waits before the line ends
/// (`ConfirmPolicy::uncertain_blocks`), from the same night's A/B.
pub const UNSURE_MS: u16 = 1200;
/// `on`: each pause the person goes on from is recorded as
/// `endpoint_pause_shadow` with the end-of-turn verdict it had, for counting
/// what a shorter commit would cut off (#9658). It changes no decision.
pub const PAUSE_SHADOW_SWITCH: &str = "LAMP_ENDPOINT_PAUSE_SHADOW";

/// The end-of-turn worker's real-time priority, below the voice's own
/// round-robin 20 (#1608): the voice's capture, playback and coordinator
/// threads take its core back at once, while a verdict still runs ahead of
/// every ordinary process. The fast worker's threads also do not spin while
/// they wait for work: at the voice's priority a spinning thread held its
/// core from everything ordinary there, `lamp-name` among them.
pub const WORKER_PRIORITY: u8 = 10;

/// `policy` with the product's floor, short lines, unfinished bar and
/// uncertain wait.
fn with_product_dials(mut policy: ConfirmPolicy) -> ConfirmPolicy {
    if let Some(ms) = least_speech_ms(policy.least_speech_blocks) {
        policy = policy.with_floor_ms(ms);
    }
    policy.short_verdict_blocks = short_verdict_blocks(policy.least_speech_blocks);
    policy.with_dials(Some(UNFINISHED_BELOW), Some(UNSURE_MS))
}

/// The worker's command for `endpoint`, its threads not spinning (the fast
/// worker only: the exact model has one thread and no pool) and lowered to
/// [`WORKER_PRIORITY`], or none for the silence window alone.
fn worker_command(
    endpoint: Endpoint,
    program: std::path::PathBuf,
    model: std::path::PathBuf,
) -> Option<WorkerCommand> {
    let command = match endpoint {
        Endpoint::Silence => return None,
        Endpoint::SmartTurn => WorkerCommand::smart_turn(program, model),
        Endpoint::SmartTurnFast => {
            WorkerCommand::smart_turn_fast(program, model).without_spinning()
        }
    };
    Some(command.with_realtime_priority(WORKER_PRIORITY))
}

pub(super) struct EndpointRig {
    /// Moved into the session's detector when the conversation starts.
    classifier: Option<Box<dyn Classifier>>,
    /// Absent for in-process test doubles.
    pub(super) monitor: Option<Monitor>,
    command: Option<WorkerCommand>,
    /// The pause after which a confident verdict ends the turn, if the
    /// options chose one (`--endpoint-commit-ms`, #782).
    commit_blocks: Option<u16>,
}

impl EndpointRig {
    /// Starts loading at once; the session never waits for it.
    pub(super) fn start(options: &DirectedOptions, executable: &Path) -> Option<Self> {
        let directory = executable.parent().unwrap_or(Path::new("/"));
        let (program, model) = (
            directory.join(WORKER_EXECUTABLE),
            directory.join(SMART_TURN_MODEL_FILE),
        );
        let command = worker_command(options.endpoint, program, model)?;
        let mut rig = Self::process(command, Limits::default());
        rig.commit_blocks = options.endpoint_commit_blocks;
        Some(rig)
    }

    pub(super) fn process(command: WorkerCommand, limits: Limits) -> Self {
        let classifier = ProcessClassifier::spawn(command.clone(), limits);
        Self {
            monitor: Some(classifier.monitor()),
            classifier: Some(Box::new(classifier)),
            command: Some(command),
            commit_blocks: None,
        }
    }

    #[cfg(test)]
    pub(super) fn double(classifier: Box<dyn Classifier>) -> Self {
        Self {
            classifier: Some(classifier),
            monitor: None,
            command: None,
            commit_blocks: None,
        }
    }

    /// Moves the classifier into the detector and describes the policy.
    pub(super) fn attach(
        endpoint: Option<&mut Self>,
        turn_taking: TurnTaking,
        mut detector: TurnDetector,
    ) -> io::Result<(TurnDetector, Value)> {
        let Some(endpoint) = endpoint else {
            let silence = detector.endpoint_silence_ms();
            return Ok((detector, policy_event(turn_taking, silence, None, None)));
        };
        let classifier = endpoint
            .classifier
            .take()
            .ok_or_else(|| io::Error::other("endpoint classifier already in use"))?;
        // The parity profile ends a confident turn after one second, which
        // only makes sense under a longer silence window. A window chosen
        // shorter than that asks for a quicker lamp, so a confident verdict
        // ends the turn at 400 ms and the window itself decides the rest.
        let mut policy = if detector.endpoint_silence_ms()
            > u64::from(ConfirmPolicy::default().commit_blocks) * 10
        {
            ConfirmPolicy::default()
        } else {
            ConfirmPolicy::responsive()
        };
        // A longer commit keeps a person who pauses at a comma (#782); the
        // record of the policy says which was in force.
        if let Some(commit) = endpoint.commit_blocks {
            policy.commit_blocks = commit;
        }
        // The product's endpoint (#2135, #2602, the night A/B of 22 Oct): a
        // lower floor, the line's start counted toward it, first, so the
        // short lines' floor is taken under it; then an unfinished verdict's
        // bar and an uncertain verdict's wait.
        policy = with_product_dials(policy);
        detector = detector
            .with_confirmation(classifier, policy)
            .map_err(io::Error::other)?;
        // Each pause the person went on from, recorded, never acted on
        // (#9658).
        if std::env::var(PAUSE_SHADOW_SWITCH).ok().as_deref() == Some("on") {
            detector.keep_pause_shadows(true);
            eprintln!(
                "lamp-voice: each pause the person goes on from is recorded with its verdict ({PAUSE_SHADOW_SWITCH}); nothing acts on it"
            );
        }
        let event = policy_event(
            turn_taking,
            detector.endpoint_silence_ms(),
            detector.confirmation_policy(),
            endpoint.command.as_ref(),
        );
        Ok((detector, event))
    }
}

fn policy_event(
    turn_taking: TurnTaking,
    silence_ms: u64,
    confirmation: Option<ConfirmPolicy>,
    command: Option<&WorkerCommand>,
) -> Value {
    let mut event = json!({"kind":"endpoint_policy","at_us":monotonic_us(),
        "turn_taking":turn_taking,"silence_wait_ms":silence_ms,
        "basis":"consecutive_low_vad_scores","semantic_confirmation":false});
    // The baseline record keeps exactly its existing fields.
    if let Some(confirmation) = confirmation {
        event["basis"] = json!("smart_turn_with_silence_fallback");
        event["semantic_confirmation"] = json!(true);
        event["confirmation"] = json!(confirmation);
        event["worker"] = json!(command.map(|command| json!({"program":command.program,
            "args":command.args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>()})));
        event["model"] = json!({"file":SMART_TURN_MODEL_FILE,"sha256":SMART_TURN_MODEL_SHA256});
    }
    event
}

pub(super) fn availability_json(availability: &Availability) -> Value {
    let (state, detail) = match availability {
        Availability::Ready => ("ready", None),
        Availability::Loading => ("loading", None),
        Availability::Recovering(reason) => ("recovering", Some(reason)),
        Availability::Failed(reason) => ("failed", Some(reason)),
        Availability::Closed => ("closed", None),
    };
    json!({"state":state,"detail":detail})
}

pub(super) fn report_json(report: &Report) -> Value {
    json!({"worker":report.worker,"pid":report.pid,"spawned":report.spawned,"ready":report.ready,
        "load_us":report.load_us,"cold_us":report.cold_us,"ready_after_us":report.ready_after_us,
        "model_sha256":report.model_sha256,"requests":report.requests,"verdicts":report.verdicts,
        "errors":report.errors,"discarded":report.discarded,"lost":report.lost,"kills":report.kills,
        "last_exit":report.last_exit,"last_failure":report.last_failure,
        "kill_requested_after_us":report.kill_requested_after_us,
        "native_exit_after_us":report.native_exit_after_us,"native_reaped":report.native_reaped,
        "reader_finished_after_us":report.reader_finished_after_us})
}

/// Records each change of classifier availability with the worker report.
#[derive(Default)]
pub(super) struct Watch {
    last: Option<Availability>,
}

impl Watch {
    pub(super) fn observe(
        &mut self,
        detector: &TurnDetector,
        monitor: Option<&Monitor>,
    ) -> Option<Value> {
        let availability = detector.classifier_availability()?;
        if self.last.as_ref() == Some(&availability) {
            return None;
        }
        let event = json!({"kind":"endpoint_worker","at_us":monotonic_us(),
            "availability":availability_json(&availability),
            "report":monitor.map(|monitor| report_json(&monitor.report()))});
        self.last = Some(availability);
        Some(event)
    }
}

impl EndpointRig {
    /// Runtime teardown, never the live loop: closes a client the session did
    /// not take, then waits at most `limit` for its last worker to be reaped,
    /// so a later runtime cannot overlap it. Returns the final record.
    ///
    /// Returns the record, and an error unless every worker process was
    /// confirmed reaped: an unconfirmed exit must keep a later runtime, such
    /// as a service cycle after a physical mute, from starting.
    pub(super) fn finish(mut self, limit: Duration) -> Option<(Value, io::Result<()>)> {
        drop(self.classifier.take());
        let monitor = self.monitor?;
        let teardown = monitor.wait_finished(limit);
        let (reaped, result) = match &teardown {
            Teardown::Reaped => (true, Ok(())),
            Teardown::Pending => (
                false,
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "endpoint worker exit not confirmed within {} ms",
                        limit.as_millis()
                    ),
                )),
            ),
            Teardown::Unreaped(reason) => (
                false,
                Err(io::Error::other(format!("endpoint worker {reason}"))),
            ),
        };
        let event = json!({"kind":"endpoint_worker_final","at_us":monotonic_us(),
            "reaped":reaped,"teardown":format!("{teardown:?}"),
            "availability":availability_json(&monitor.availability()),
            "report":report_json(&monitor.report())});
        Some((event, result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_turn_end_wire::{Outcome, Submit, Token};

    /// #2135, #2602 and the night A/B: the responsive profile's floor goes
    /// to 0.5 s with the start counted, short lines from 0.2 s are asked, an
    /// unfinished verdict is under 0.5 and an uncertain one waits 1.2 s; the
    /// parity profile has no floor to lower and no short lines. Each passes
    /// the policy's check, and the record says them.
    #[test]
    fn the_products_endpoint_dials() {
        let quick = with_product_dials(ConfirmPolicy::responsive());
        assert_eq!(quick.least_speech_blocks, 50);
        assert!(quick.count_start);
        assert_eq!(quick.short_verdict_blocks, SHORT_VERDICT_BLOCKS);
        assert_eq!(quick.incomplete_probability, UNFINISHED_BELOW);
        assert_eq!(quick.uncertain_blocks, 120);
        assert!(quick.validate().is_ok());
        assert_eq!(json!(quick)["uncertain_blocks"], json!(120));
        let parity = with_product_dials(ConfirmPolicy::default());
        assert_eq!(
            parity.least_speech_blocks,
            ConfirmPolicy::default().least_speech_blocks
        );
        assert_eq!(parity.short_verdict_blocks, 0);
        assert!(parity.validate().is_ok());
        assert_eq!(least_speech_ms(80), Some(500));
        assert_eq!(least_speech_ms(40), None);
        assert_eq!(short_verdict_blocks(SHORT_VERDICT_BLOCKS), 0);
    }

    /// #1608: the fast worker never spins, and either model runs at
    /// [`WORKER_PRIORITY`].
    #[test]
    fn the_worker_is_lowered_and_the_fast_one_does_not_spin() {
        let args = |endpoint| {
            worker_command(endpoint, "w".into(), "m".into()).map(|command| {
                command
                    .args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(args(Endpoint::Silence), None);
        let fast = args(Endpoint::SmartTurnFast).unwrap();
        assert!(fast.iter().any(|arg| arg == "--no-spin"));
        assert!(fast.iter().any(|arg| arg == "--fast"));
        assert!(
            !args(Endpoint::SmartTurn)
                .unwrap()
                .iter()
                .any(|arg| arg == "--no-spin")
        );
        for endpoint in [Endpoint::SmartTurn, Endpoint::SmartTurnFast] {
            let args = args(endpoint).unwrap();
            let at = args
                .iter()
                .position(|arg| arg == "--realtime-priority")
                .unwrap();
            assert_eq!(args[at + 1], "10", "{endpoint:?}");
        }
    }

    #[test]
    fn worker_report_keeps_native_reap_separate_from_reader_completion() {
        let report = Report {
            worker: 3,
            kill_requested_after_us: Some(300_000),
            native_exit_after_us: Some(301_000),
            native_reaped: Some(true),
            ..Report::default()
        };
        let value = report_json(&report);
        assert_eq!(value["worker"], 3);
        assert_eq!(value["kill_requested_after_us"], 300_000);
        assert_eq!(value["native_exit_after_us"], 301_000);
        assert_eq!(value["native_reaped"], true);
        assert!(value["reader_finished_after_us"].is_null());
        assert!(value["last_exit"].is_null());
        let finished = report_json(&Report {
            reader_finished_after_us: Some(302_000),
            ..report
        });
        assert_eq!(finished["reader_finished_after_us"], 302_000);
    }

    struct Silent;
    impl Classifier for Silent {
        fn submit(&mut self, _: Token, _: &[i16]) -> Submit {
            Submit::Unavailable
        }
        fn poll(&mut self) -> Option<Outcome> {
            None
        }
        fn availability(&self) -> Availability {
            Availability::Loading
        }
        fn cancel(&mut self) {}
    }

    fn attached(detector: TurnDetector) -> io::Result<ConfirmPolicy> {
        let mut rig = EndpointRig::double(Box::new(Silent));
        let (detector, _) = EndpointRig::attach(Some(&mut rig), TurnTaking::V1Baseline, detector)?;
        Ok(detector.confirmation_policy().unwrap())
    }

    #[test]
    fn a_short_silence_window_selects_the_quicker_profile_and_stays_the_fallback() {
        // The baseline window keeps the parity profile exactly.
        let parity = attached(TurnDetector::v1_baseline()).unwrap();
        assert_eq!(
            (
                parity.commit_blocks,
                parity.fallback_blocks,
                parity.incomplete_blocks
            ),
            (100, 120, 150)
        );
        // 700 ms chosen: a confident verdict ends at 400 ms, an unfinished one
        // holds to 1.5 s, and everything else ends on the 700 ms chosen.
        let quick = attached(TurnDetector::v1_baseline().with_end_silence(70).unwrap()).unwrap();
        assert_eq!(
            (
                quick.commit_blocks,
                quick.fallback_blocks,
                quick.incomplete_blocks
            ),
            (40, 70, 150)
        );
        assert_eq!(quick.complete_probability, parity.complete_probability);
        // A window no longer than the quick commit leaves nothing to confirm.
        assert!(attached(TurnDetector::v1_baseline().with_end_silence(40).unwrap()).is_err());
    }

    #[test]
    fn a_chosen_commit_changes_only_when_a_confident_verdict_ends_the_turn() {
        let with = |commit: Option<u16>, detector: TurnDetector| {
            let mut rig = EndpointRig::double(Box::new(Silent));
            rig.commit_blocks = commit;
            EndpointRig::attach(Some(&mut rig), TurnTaking::Duplex, detector)
                .map(|(detector, event)| (detector.confirmation_policy().unwrap(), event))
        };
        // lamp-4ace's 600 ms window: none chosen is the quick profile with
        // the product's dials.
        let window = || TurnDetector::v1_baseline().with_end_silence(60).unwrap();
        let (none, _) = with(None, window()).unwrap();
        assert_eq!(
            none,
            with_product_dials(ConfirmPolicy {
                fallback_blocks: 60,
                ..ConfirmPolicy::responsive()
            })
        );
        let (later, event) = with(Some(55), window()).unwrap();
        assert_eq!(
            later,
            ConfirmPolicy {
                commit_blocks: 55,
                ..none
            }
        );
        assert_eq!(event["confirmation"]["commit_blocks"], json!(55));
        // A commit at or past the window cannot be.
        assert!(with(Some(60), window()).is_err());
    }
}
