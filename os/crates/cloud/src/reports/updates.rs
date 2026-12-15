//! Failures observed on update/status since the broker's last acknowledgement.
//! The existing report identity lets the fleet count distinct lamps separately
//! from attempts. No device identity, event time or diagnostic goes in a row.
use lamp_msgs::{UpdateCause, UpdateResult};
use serde::{Deserialize, Serialize};

const MAX_ROWS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Outcome {
    Refused,
    Failed,
    RolledBack,
    SelfPutBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Key {
    target: Option<u64>,
    outcome: Outcome,
    cause: UpdateCause,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    #[serde(flatten)]
    key: Key,
    count: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    rows: Vec<Row>,
    overflow: u64,
}

impl Counts {
    pub fn empty(&self) -> bool {
        self.rows.is_empty() && self.overflow == 0
    }

    fn add(&mut self, key: Key) {
        if let Some(row) = self.rows.iter_mut().find(|r| r.key == key) {
            row.count = row.count.saturating_add(1);
        } else if self.rows.len() < MAX_ROWS {
            self.rows.push(Row { key, count: 1 });
        } else {
            self.overflow = self.overflow.saturating_add(1);
        }
    }

    pub(super) fn subtract(&mut self, sent: &Self) {
        for row in &sent.rows {
            if let Some(ours) = self.rows.iter_mut().find(|r| r.key == row.key) {
                ours.count = ours.count.saturating_sub(row.count);
            }
        }
        self.rows.retain(|r| r.count != 0);
        self.overflow = self.overflow.saturating_sub(sent.overflow);
    }

    /// Unsent rows remain pending for the next report.
    pub(super) fn trim(&mut self) -> bool {
        if self.rows.pop().is_some() {
            return true;
        }
        std::mem::take(&mut self.overflow) != 0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Pending {
    // The round end has the same timestamp on every refresh and after restart.
    last: Option<(u64, Option<u64>, Outcome)>,
    pub counts: Counts,
}

impl Pending {
    pub fn observe(&mut self, end: &UpdateResult, since_s: Option<u64>) -> bool {
        let outcome = match end.outcome.as_str() {
            "refused" => Outcome::Refused,
            "failed" => Outcome::Failed,
            "rolled-back" => Outcome::RolledBack,
            "self-put-back" => Outcome::SelfPutBack,
            _ => return false,
        };
        let stamp = (end.at_unix_ms, end.sequence, outcome);
        // Choice timestamps have second precision. Exclude the boundary
        // second too, to avoid counting an end from before consent.
        if self.last == Some(stamp) || since_s.is_some_and(|s| end.at_unix_ms / 1000 <= s) {
            return false;
        }
        self.last = Some(stamp);
        self.counts.add(Key {
            target: end.sequence,
            outcome,
            cause: end.cause.unwrap_or_default(),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_cause_is_fixed_and_only_negative_outcomes_count() {
        let mut pending = Pending::default();
        for (n, (outcome, cause)) in [
            ("refused", "skill_incompatible"),
            ("rolled-back", "part_unwell"),
            ("rolled-back", "cut_short"),
            ("self-put-back", "self_unconfirmed"),
            ("failed", "other"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut end: UpdateResult = serde_json::from_value(json!({
                "outcome": outcome, "cause": cause, "sequence": 42, "at_unix_ms": n,
                "reason": "Alice /home/private"
            }))
            .unwrap();
            assert!(pending.observe(&end, None));
            assert!(!pending.observe(&end, None));
            assert_eq!(pending.counts.rows[n].key.cause.name(), cause);
            end.outcome = "Alice /home/private".into();
            assert!(!pending.observe(&end, None));
        }
        let end: UpdateResult = serde_json::from_value(json!({
            "outcome":"failed","cause":"Alice /home/private","sequence":null,"at_unix_ms":65
        }))
        .unwrap();
        assert!(pending.observe(&end, None));
        let wire = serde_json::to_string(&pending.counts).unwrap();
        assert!(!wire.contains("Alice") && !wire.contains("private"));
        assert_eq!(
            pending.counts.rows.last().unwrap().key.cause,
            UpdateCause::Other
        );
    }

    #[test]
    fn bounds_and_ack_preserve_newer_attempts() {
        let mut c = Counts::default();
        for i in 0..MAX_ROWS + 2 {
            c.add(Key {
                target: Some(i as u64),
                outcome: Outcome::Failed,
                cause: UpdateCause::Other,
            });
        }
        assert_eq!(c.rows.len(), MAX_ROWS);
        assert_eq!(c.overflow, 2);
        let mut sent = c.clone();
        sent.trim();
        c.add(c.rows[0].key);
        c.subtract(&sent);
        assert_eq!(c.rows.len(), 2);
        assert_eq!(c.overflow, 0);
        assert_eq!(c.rows[0].count, 1);
    }
}
