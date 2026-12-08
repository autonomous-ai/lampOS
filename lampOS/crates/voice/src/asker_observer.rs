//! Private, record-only accounting of the existing asker rule. This owns no
//! input or output authority. Missing, censored and lost rows are not Takes.
use crate::{
    admission::{Candidate, CandidateId, CaptureLineage},
    asker_first::{Judgement, Observation},
    asker_observer_store::Recorder,
};
use serde::Serialize;
use std::{io, path::Path};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Live,
    Shadow,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asker_first::{AskerFirst, Mode};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Run(PathBuf);
    impl Run {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "asker-observer-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn observer(&self) -> Observer {
            Observer::start_if_record(&self.0, Mode::Record)
                .unwrap()
                .unwrap()
        }
        fn rows(&self) -> Vec<serde_json::Value> {
            let mut rows = Vec::new();
            for slot in 0..4 {
                for line in
                    fs::read_to_string(self.0.join(format!("asker-first/events-{slot}.jsonl")))
                        .unwrap()
                        .lines()
                {
                    let value: serde_json::Value = serde_json::from_str(line).unwrap();
                    if let Some(row) = value.get("packet").and_then(|v| v.get("row")) {
                        rows.push(row.clone());
                    }
                }
            }
            rows
        }
    }
    impl Drop for Run {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn candidate(serial: u64) -> Candidate {
        Candidate {
            id: CandidateId::for_test(serial),
            capture: CaptureLineage {
                worker: lamp_turn_owner::BootId::new([2; 16]).unwrap(),
                epoch: 1,
                dsp_epoch: 1,
                privacy_generation: 1,
            },
            displaced_owner: None,
            trigger_sequence: 10,
            trigger_read_at_us: 1_100_000,
            first_read_at_us: 1_050_000,
            decision_deadline_us: 1_400_000,
        }
    }
    fn context(candidate: Candidate, phase: Phase, at_us: u64) -> Evaluation {
        Evaluation {
            candidate,
            phase,
            at_us,
            turn: 1,
            own_start_us: 1_050_000,
            last_chance_at_us: 1_300_000,
            pending_ended: false,
            history_limited: false,
        }
    }
    fn rule() -> AskerFirst {
        let mut rule = AskerFirst::default();
        rule.enable_observation();
        for i in 0..6 {
            rule.asking_at(1, 180, i, 900_000 + i * 10_000);
        }
        rule.asked(1, 1_000_000);
        for i in 0..6 {
            rule.heard(1_050_000 + i * 10_000, 80);
        }
        rule
    }

    #[test]
    fn off_and_on_create_no_directory_and_ignore_unusable_path() {
        let run = Run::new();
        for mode in [Mode::Off, Mode::On] {
            assert!(
                Observer::start_if_record(&run.0.join("missing/parent"), mode)
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(fs::read_dir(&run.0).unwrap().count(), 0);
    }

    #[test]
    fn live_and_shadow_evaluations_have_one_owned_window_and_separate_dispositions() {
        let run = Run::new();
        let mut observer = run.observer();
        let rule = rule();
        let candidate = candidate(1);
        observer.asking(1);
        observer.baseline(1, 1_000_000);
        observer.candidate(candidate, 1_100_000);
        let (result, observation) = rule.judge_observed(1, 1_050_000, 1_100_000, false);
        assert_eq!(result, Judgement::Wait);
        observer.evaluated(
            context(candidate, Phase::Live, 1_100_000),
            observation,
            result,
        );
        observer.shadow(candidate.id, 1_100_000);
        observer.disposition(candidate.id, 1_100_001, End::AcceptedByAdmission);
        observer.cancelled(1);
        let (result, observation) = rule.judge_observed(1, 1_050_000, 1_300_000, true);
        observer.evaluated(
            context(candidate, Phase::Shadow, 1_300_000),
            observation,
            result,
        );
        let health = observer.finish(1_400_000);
        assert!(health.acknowledged && !health.degraded, "{health:?}");
        let rows = run.rows();
        let evaluations: Vec<_> = rows.iter().filter(|r| r["kind"] == "evaluation").collect();
        assert_eq!(evaluations.len(), 2);
        assert_eq!(evaluations[0]["window"], evaluations[1]["window"]);
        assert_eq!(evaluations[1]["evaluation"], 2);
        assert_eq!(evaluations[0]["observation"]["result"], "wait");
        assert_eq!(evaluations[1]["observation"]["result"], "keep");
        assert_eq!(evaluations[1]["original_reply_cancelled"], true);
        assert!(rows.iter().any(|r| r["reason"] == "accepted_by_admission"));
        assert!(
            rows.iter()
                .any(|r| r["reason"] == "decision" && r["phase"] == "shadow")
        );
    }

    #[test]
    fn privacy_closes_both_windows_and_cannot_resurrect_shadow_statistics() {
        let run = Run::new();
        let mut observer = run.observer();
        let rule = rule();
        let candidate = candidate(1);
        observer.candidate(candidate, 1_100_000);
        observer.shadow(candidate.id, 1_100_001);
        observer.boundary(1_110_000, End::Privacy);
        let (result, observation) = rule.judge_observed(1, 1_050_000, 1_300_000, true);
        observer.evaluated(
            context(candidate, Phase::Shadow, 1_300_000),
            observation,
            result,
        );
        assert!(observer.finish(1_400_000).acknowledged);
        let rows = run.rows();
        assert_eq!(
            rows.iter()
                .filter(|r| r["kind"] == "end" && r["reason"] == "privacy" && r["censored"] == true)
                .count(),
            2
        );
        assert!(!rows.iter().any(|r| r["kind"] == "evaluation"));
    }

    #[test]
    fn a_live_retry_preserves_the_shadow_and_one_evaluation_sequence() {
        let run = Run::new();
        let mut observer = run.observer();
        let rule = rule();
        let candidate = candidate(1);
        observer.candidate(candidate, 1_100_000);
        for (phase, at) in [
            (Phase::Live, 1_100_000),
            (Phase::Shadow, 1_110_000),
            (Phase::Live, 1_120_000),
            (Phase::Shadow, 1_130_000),
        ] {
            let (result, observation) = rule.judge_observed(1, 1_050_000, at, false);
            observer.evaluated(context(candidate, phase, at), observation, result);
            if matches!(phase, Phase::Live) {
                observer.shadow(candidate.id, at);
            }
        }
        assert!(observer.finish(1_400_000).acknowledged);
        let rows = run.rows();
        let sequence: Vec<_> = rows
            .iter()
            .filter(|r| r["kind"] == "evaluation")
            .map(|r| r["evaluation"].as_u64().unwrap())
            .collect();
        assert_eq!(sequence, [1, 2, 3, 4]);
        assert!(!rows.iter().any(|r| r["reason"] == "replaced"));
    }

    #[test]
    fn a_live_retry_cannot_reopen_a_finished_or_censored_shadow() {
        for baseline_changed in [false, true] {
            let run = Run::new();
            let mut observer = run.observer();
            let rule = rule();
            let candidate = candidate(1);
            observer.candidate(candidate, 1_100_000);
            let (result, observation) = rule.judge_observed(1, 1_050_000, 1_100_000, false);
            observer.evaluated(
                context(candidate, Phase::Live, 1_100_000),
                observation,
                result,
            );
            observer.shadow(candidate.id, 1_100_000);
            if baseline_changed {
                observer.baseline(2, 1_300_001);
            } else {
                let (result, observation) = rule.judge_observed(1, 1_050_000, 1_300_001, true);
                assert!(matches!(result, Judgement::Keep(_)));
                observer.evaluated(
                    context(candidate, Phase::Shadow, 1_300_001),
                    observation,
                    result,
                );
            }
            assert!(observer.shadow.is_none());
            // The same frame's earlier live timestamp still produces Wait.
            let (result, observation) = rule.judge_observed(1, 1_050_000, 1_299_999, false);
            assert_eq!(result, Judgement::Wait);
            observer.evaluated(
                context(candidate, Phase::Live, 1_299_999),
                observation,
                result,
            );
            observer.shadow(candidate.id, 1_299_999);
            assert!(observer.shadow.is_none());
            observer.evaluated(
                context(candidate, Phase::Shadow, 1_310_000),
                observation,
                result,
            );
            assert!(observer.finish(1_400_000).acknowledged);
            let rows = run.rows();
            assert_eq!(
                rows.iter()
                    .filter(|r| r["kind"] == "end" && r["phase"] == "shadow")
                    .count(),
                1
            );
            assert_eq!(
                rows.iter()
                    .filter(|r| r["kind"] == "evaluation" && r["phase"] == "shadow")
                    .count(),
                usize::from(!baseline_changed)
            );
        }
    }

    #[test]
    fn unjudged_candidates_and_replaced_shadows_are_counted() {
        let run = Run::new();
        let mut observer = run.observer();
        observer.candidate(candidate(1), 1);
        observer.shadow(candidate(1).id, 2);
        observer.candidate(candidate(2), 3);
        observer.shadow(candidate(2).id, 4);
        observer.disposition(candidate(2).id, 5, End::Rejected);
        observer.baseline(2, 6);
        assert!(observer.finish(7).acknowledged);
        let rows = run.rows();
        assert!(
            rows.iter()
                .any(|r| r["reason"] == "rejected" && r["evaluations"] == 0)
        );
        assert!(
            rows.iter().any(|r| r["reason"] == "replaced"
                && r["phase"] == "shadow"
                && r["censored"] == true)
        );
        assert!(
            rows.iter()
                .any(|r| r["reason"] == "baseline_changed" && r["censored"] == true)
        );
    }

    #[test]
    fn a_gap_censors_old_baseline_until_a_new_turn_supplies_one() {
        let run = Run::new();
        let mut observer = run.observer();
        let rule = rule();
        let candidate = candidate(1);
        observer.asking(1);
        observer.baseline(1, 1_000_000);
        observer.retained(Frame {
            capture: candidate.capture,
            sequence: 1,
            read_at_us: 1_010_000,
        });
        observer.retained(Frame {
            capture: candidate.capture,
            sequence: 3,
            read_at_us: 1_030_000,
        });
        observer.asking(1);
        observer.baseline(1, 1_040_000);
        observer.candidate(candidate, 1_100_000);
        let (result, observation) = rule.judge_observed(1, 1_050_000, 1_100_000, false);
        observer.evaluated(
            context(candidate, Phase::Live, 1_100_000),
            observation,
            result,
        );
        assert!(observer.finish(1_200_000).acknowledged);
        assert!(
            run.rows()
                .iter()
                .any(|r| r["kind"] == "evaluation" && r["baseline_censored"] == true)
        );
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum End {
    Replaced,
    Rejected,
    AcceptedByAdmission,
    Decision,
    BaselineChanged,
    CaptureGap,
    Privacy,
    CycleEnded,
    RunEnded,
}

/// Fixed vocabulary and numbers only. A candidate links to input_candidate;
/// its capture epochs and the retained frame link to the producer clock.
// Fixed-size queue entries deliberately avoid boxing/allocation on capture.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Row {
    Candidate {
        window: u64,
        candidate: Candidate,
        at_us: u64,
    },
    Evaluation {
        window: u64,
        candidate: Candidate,
        evaluation: u64,
        phase: Phase,
        turn: u64,
        at_us: u64,
        own_start_us: u64,
        last_chance_at_us: u64,
        pending_ended: bool,
        history_limited: bool,
        retained: Option<Frame>,
        name_consumed: Option<Name>,
        baseline_censored: bool,
        window_censored: bool,
        original_reply_cancelled: bool,
        observation: Observation,
    },
    End {
        window: u64,
        candidate: CandidateId,
        at_us: u64,
        phase: Phase,
        evaluations: u64,
        reason: End,
        censored: bool,
    },
    Boundary {
        at_us: u64,
        reason: End,
    },
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct Frame {
    pub capture: CaptureLineage,
    pub sequence: u64,
    pub read_at_us: u64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct Name {
    pub began_us: u64,
    pub consumed_at_us: u64,
}

#[derive(Clone, Copy)]
struct Window {
    id: u64,
    candidate: Candidate,
    evaluations: u64,
    censored: bool,
    turn: Option<u64>,
    original_reply_cancelled: bool,
    shadow_started: bool,
}

pub(crate) struct Observer {
    recorder: Recorder<Row>,
    next_window: u64,
    live: Option<Window>,
    shadow: Option<Window>,
    retained: Option<Frame>,
    name: Option<Name>,
    asking_turn: Option<u64>,
    asking_censored: bool,
    baseline_censored: bool,
}

/// These times describe the coordinator's invocation, not acoustic onset.
pub(crate) struct Evaluation {
    pub candidate: Candidate,
    pub turn: u64,
    pub phase: Phase,
    pub at_us: u64,
    pub own_start_us: u64,
    pub last_chance_at_us: u64,
    pub pending_ended: bool,
    pub history_limited: bool,
}

impl Observer {
    pub(crate) fn start_if_record(
        output: &Path,
        mode: crate::asker_first::Mode,
    ) -> io::Result<Option<Self>> {
        if mode != crate::asker_first::Mode::Record {
            return Ok(None);
        }
        Self::start(output).map(Some)
    }

    fn start(output: &Path) -> io::Result<Self> {
        Ok(Self {
            recorder: Recorder::start(output)?,
            next_window: 0,
            live: None,
            shadow: None,
            retained: None,
            name: None,
            asking_turn: None,
            asking_censored: true,
            baseline_censored: true,
        })
    }

    fn end(&mut self, window: Window, phase: Phase, at_us: u64, reason: End) {
        self.recorder.submit(
            Row::End {
                window: window.id,
                candidate: window.candidate.id,
                at_us,
                phase,
                evaluations: window.evaluations,
                reason,
                censored: window.censored,
            },
            at_us,
        );
    }

    pub(crate) fn candidate(&mut self, candidate: Candidate, at_us: u64) {
        if self.live.is_some_and(|w| w.candidate.id == candidate.id) {
            return;
        }
        if let Some(mut old) = self.live.take() {
            old.censored = true;
            self.end(old, Phase::Live, at_us, End::Replaced);
        }
        // Overflow cannot reuse an identity. No later window is recorded.
        let Some(id) = self.next_window.checked_add(1) else {
            return;
        };
        self.next_window = id;
        self.live = Some(Window {
            id,
            candidate,
            evaluations: 0,
            censored: false,
            turn: None,
            original_reply_cancelled: false,
            shadow_started: false,
        });
        self.recorder.submit(
            Row::Candidate {
                window: id,
                candidate,
                at_us,
            },
            at_us,
        );
    }

    pub(crate) fn evaluated(
        &mut self,
        context: Evaluation,
        observation: Observation,
        result: Judgement,
    ) {
        let next_evaluation = [self.live, self.shadow]
            .into_iter()
            .flatten()
            .filter(|w| w.candidate.id == context.candidate.id)
            .map(|w| w.evaluations)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let slot = match context.phase {
            Phase::Live => &mut self.live,
            Phase::Shadow => &mut self.shadow,
        };
        let Some(window) = slot
            .as_mut()
            .filter(|w| w.candidate.id == context.candidate.id)
        else {
            // A boundary already censored this window. Never manufacture it.
            return;
        };
        window.evaluations = next_evaluation;
        window.turn = Some(context.turn);
        self.recorder.submit(
            Row::Evaluation {
                window: window.id,
                candidate: context.candidate,
                evaluation: window.evaluations,
                phase: context.phase,
                turn: context.turn,
                at_us: context.at_us,
                own_start_us: context.own_start_us,
                last_chance_at_us: context.last_chance_at_us,
                pending_ended: context.pending_ended,
                history_limited: context.history_limited,
                retained: self.retained,
                name_consumed: self.name,
                baseline_censored: self.baseline_censored,
                window_censored: window.censored,
                original_reply_cancelled: window.original_reply_cancelled,
                observation,
            },
            context.at_us,
        );
        // Live may retry while its existing shadow is still running. They
        // share one window's evaluation sequence, never copied counters.
        for window in [&mut self.live, &mut self.shadow].into_iter().flatten() {
            if window.candidate.id == context.candidate.id {
                window.evaluations = next_evaluation;
            }
        }
        if matches!(context.phase, Phase::Shadow)
            && !matches!(result, Judgement::Wait)
            && let Some(window) = self.shadow.take()
        {
            self.end(window, Phase::Shadow, context.at_us, End::Decision);
        }
    }

    pub(crate) fn shadow(&mut self, candidate: CandidateId, at_us: u64) {
        let Some(live) = self.live.as_mut().filter(|w| w.candidate.id == candidate) else {
            return;
        };
        // A frame's live clock can precede the fresh shadow clock across a
        // deadline. A later live Wait must not reopen a completed or censored
        // shadow under the same window identity.
        if live.shadow_started {
            return;
        }
        live.shadow_started = true;
        if let Some(mut old) = self.shadow.take() {
            old.censored = true;
            self.end(old, Phase::Shadow, at_us, End::Replaced);
        }
        // Copy the live window: admission and shadow have distinct lifetimes.
        self.shadow = self.live.filter(|w| w.candidate.id == candidate);
    }

    pub(crate) fn disposition(&mut self, candidate: CandidateId, at_us: u64, reason: End) {
        if self.live.is_some_and(|w| w.candidate.id == candidate)
            && let Some(window) = self.live.take()
        {
            self.end(window, Phase::Live, at_us, reason);
        }
    }

    pub(crate) fn retained(&mut self, frame: Frame) {
        if self.retained.is_some_and(|old| {
            old.capture != frame.capture
                || old.sequence.checked_add(1) != Some(frame.sequence)
                || old.read_at_us >= frame.read_at_us
        }) {
            self.boundary(frame.read_at_us, End::CaptureGap);
        }
        self.retained = Some(frame);
    }

    pub(crate) fn asking(&mut self, turn: u64) {
        if self.asking_turn != Some(turn) {
            self.asking_turn = Some(turn);
            self.asking_censored = false;
        }
    }

    pub(crate) fn baseline(&mut self, turn: u64, at_us: u64) {
        if let Some(mut old) = self.shadow.take() {
            old.censored = true;
            self.end(old, Phase::Shadow, at_us, End::BaselineChanged);
        }
        self.baseline_censored = self.asking_turn != Some(turn) || self.asking_censored;
        self.name = None;
    }

    pub(crate) fn named(&mut self, began_us: u64, consumed_at_us: u64) {
        self.name = Some(Name {
            began_us,
            consumed_at_us,
        });
    }

    pub(crate) fn cancelled(&mut self, turn: u64) {
        for window in [&mut self.live, &mut self.shadow].into_iter().flatten() {
            if window.turn == Some(turn) {
                window.original_reply_cancelled = true;
            }
        }
    }

    pub(crate) fn boundary(&mut self, at_us: u64, reason: End) {
        for (window, phase) in [
            (self.live.take(), Phase::Live),
            (self.shadow.take(), Phase::Shadow),
        ] {
            if let Some(mut window) = window {
                window.censored = true;
                self.end(window, phase, at_us, reason);
            }
        }
        if matches!(reason, End::CycleEnded | End::RunEnded) {
            self.asking_turn = None;
        }
        self.asking_censored = true;
        self.baseline_censored = true;
        self.retained = None;
        self.name = None;
        self.recorder.submit(Row::Boundary { at_us, reason }, at_us);
    }

    pub(crate) fn finish(&mut self, at_us: u64) -> crate::asker_observer_store::Report {
        self.boundary(at_us, End::RunEnded);
        self.recorder.finish()
    }
}
