//! Nightly summaries (#9395, a proposal behind
//! [`super::SUMMARY_ENVIRONMENT`]):
//! after a known person's day is applied, one call for their summary
//! (Days `summary_prepare` and `summary_apply`, `docs/memory.md` "Nightly
//! summaries"), inside the night's caps. The lamp's owner first: their
//! days and summary lead the queue, and while theirs may still be asked the
//! night's last call is held for it. Never the room, a rules scope or a
//! guest: only a known person's day is ever passed.
use super::{Lamp, Memory, Model, Night, Step, nonzero};
use serde_json::json;

/// The drop reasons Days counts for a summary; any other key is not read.
pub const SUMMARY_REASONS: [&str; 5] = [
    "shape",
    "unknown_source",
    "forgotten",
    "grounded",
    "private_kind",
];

impl<M: Memory, L: Lamp, K: Model> Night<M, L, K> {
    /// Whose summary is next: one with a day applied tonight and no day
    /// left to pass, the owner first.
    pub(super) fn summary_next(&self, today: i64, owners: &[String]) -> Option<String> {
        let ready = |person: &&String| {
            !self
                .pending
                .iter()
                .any(|(day, p)| *day < today && p == *person)
        };
        let mut ready = self.due.iter().filter(ready);
        let first = ready.clone().find(|person| owners.contains(person));
        first.or_else(|| ready.next()).cloned()
    }

    /// Whether the owner's summary may still be asked tonight: a day of
    /// theirs waits for its pass, or one applied waits for its summary.
    pub(super) fn owner_waits(&self, today: i64, owners: &[String]) -> bool {
        owners.iter().any(|owner| {
            !self.summed.contains(owner)
                && (self.due.contains(owner)
                    || self
                        .pending
                        .iter()
                        .any(|(day, p)| *day < today && p == owner))
        })
    }

    /// `person`'s summary: prepared, asked and applied once tonight, the
    /// owner's with the owner's cap; let go whatever came of it.
    pub(super) fn summary(&mut self, person: &str, owner: bool) -> Step {
        let stirs = self.lamp.stirs();
        let line = json!({"op":"summary_prepare","person":person,"owner":owner,
            "feelings":self.switches.feelings});
        let let_go = |night: &mut Self| {
            night.due.remove(person);
            night.summed.insert(person.to_owned());
        };
        let input = match self.memory.summary(&line) {
            Some(answer) if answer["ok"] == true && answer["reason"] == "nothing" => {
                let_go(self);
                return self.told(Step::Nothing);
            }
            Some(answer)
                if answer["ok"] == true
                    && answer["input"]["job"]
                        .as_str()
                        .is_some_and(|job| !job.is_empty()) =>
            {
                answer["input"].clone()
            }
            _ => {
                let_go(self);
                return self.told(Step::Refused);
            }
        };
        let most_bytes = input["most_bytes"].as_u64().unwrap_or(1_024);
        let system = crate::nightly_prompt::summary_system(most_bytes);
        let user = crate::nightly_prompt::summary_user(&input);
        let (proposal, emptied) = match self.ask(&system, &user, stirs) {
            Ok(asked) => asked,
            Err(step) => return self.told(step),
        };
        let applied = self
            .memory
            .summary(&json!({"op":"summary_apply","person":person,
            "job":input["job"],"proposal":proposal}));
        let_go(self);
        let step = match (emptied, applied) {
            (Some(emptied), _) => Step::Emptied(emptied),
            (None, Some(answer)) if answer["ok"] == true => Step::Summary {
                kept: answer["accepted"] == 1,
                reasons: nonzero(
                    &SUMMARY_REASONS,
                    &SUMMARY_REASONS.map(|key| answer["reasons"][key].as_u64().unwrap_or(0)),
                ),
            },
            (None, _) => Step::Unanswered,
        };
        self.told(step)
    }
}
