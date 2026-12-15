//! Each client's rates (docs/control.md, "Safety, rates and quiet hours").
//!
//! Counted per client and per kind of action over sliding windows, on the
//! caller's monotonic clock: a refusal says how long until the oldest
//! counted action leaves its window. A refused action is not counted.

use std::collections::{HashMap, VecDeque};

use crate::protocol::Op;

/// A kind of action, each with its own windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// A change of the phrases a connection listens for: 6 a minute, so a
    /// program can't swap word lists to probe the room's speech
    /// (Fourteen's P2 on #3868). It bounds `hear` for privacy, not pace
    /// (harness-reviewer's P2 on #4360).
    Phrases,
    /// An `agent.task`: one a minute and 20 a day (each starts the lamp's
    /// agent on the owner's grant, with no spoken yes).
    AgentTask,
    /// Actions a part refused: 20 a second, then the connection closes
    /// (Fourteen's P3 on #3798: a refusal is a round trip to a part, so
    /// spinning refused actions must cost something).
    Refused,
}

impl Class {
    /// The class an op is counted in, if any.
    pub fn of(op: &Op) -> Option<Self> {
        matches!(op, Op::AgentTask { .. }).then_some(Self::AgentTask)
    }

    /// (most, within µs) pairs, each holding.
    pub fn windows(self) -> &'static [(usize, u64)] {
        const S: u64 = 1_000_000;
        match self {
            Self::Phrases => &[(6, 60 * S)],
            Self::AgentTask => &[(1, 60 * S), (20, 86_400 * S)],
            Self::Refused => &[(20, S)],
        }
    }

    /// The class's bounds, as a refusal's why says them.
    pub fn says(self) -> &'static str {
        match self {
            Self::Phrases => "phrases: 6 changes a minute",
            Self::AgentTask => "One task a minute and 20 a day from a computer.",
            Self::Refused => "refused actions: 20 a second",
        }
    }

    fn longest(self) -> u64 {
        self.windows()
            .iter()
            .map(|(_, within)| *within)
            .max()
            .unwrap_or(0)
    }
}

/// The actions counted, by client and class.
#[derive(Debug, Default)]
pub struct Rates {
    seen: HashMap<(String, Class), VecDeque<u64>>,
}

impl Rates {
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts `client`'s action of `class` at `now_us`, or refuses it with
    /// how many ms until it would be allowed.
    pub fn take(&mut self, client: &str, class: Class, now_us: u64) -> Result<(), u64> {
        self.check(client, class, now_us)?;
        self.count(client, class, now_us);
        Ok(())
    }

    /// Whether `client`'s action of `class` fits at `now_us`, counting
    /// nothing: the door counts it once the part takes it, so a refused
    /// action isn't counted (harness-reviewer's P2 on #3778).
    pub fn check(&mut self, client: &str, class: Class, now_us: u64) -> Result<(), u64> {
        let seen = self.seen.entry((client.to_owned(), class)).or_default();
        let longest = class.longest();
        while seen.front().is_some_and(|at| at + longest <= now_us) {
            seen.pop_front();
        }
        let mut wait_us = 0;
        for (most, within) in class.windows() {
            let inside: Vec<u64> = seen
                .iter()
                .copied()
                .filter(|at| at + within > now_us)
                .collect();
            if inside.len() >= *most {
                // The action that must leave for one more to fit.
                let oldest = inside[inside.len() - most];
                wait_us = wait_us.max(oldest + within - now_us);
            }
        }
        if wait_us > 0 {
            return Err(wait_us.div_ceil(1_000));
        }
        Ok(())
    }

    /// Counts `client`'s action of `class` at `now_us`.
    pub fn count(&mut self, client: &str, class: Class, now_us: u64) {
        self.seen
            .entry((client.to_owned(), class))
            .or_default()
            .push_back(now_us);
    }

    /// Forgets a client's counts (revoked or unpaired).
    pub fn forget(&mut self, client: &str) {
        self.seen.retain(|(of, _), _| of != client);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    #[test]
    fn each_class_holds_its_windows_for_each_client() {
        let mut rates = Rates::new();
        for n in 0..6 {
            assert_eq!(rates.take("c_1", Class::Phrases, n * S), Ok(()), "{n}");
        }
        assert_eq!(rates.take("c_1", Class::Phrases, 6 * S), Err(54_000));
        assert_eq!(rates.take("c_2", Class::Phrases, 6 * S), Ok(()));
        for n in 0..20 {
            assert_eq!(rates.take("c_1", Class::Refused, n), Ok(()), "{n}");
        }
        assert!(rates.take("c_1", Class::Refused, 20).is_err());
        assert_eq!(rates.take("c_1", Class::AgentTask, 0), Ok(()));
        assert_eq!(rates.take("c_1", Class::AgentTask, 30 * S), Err(30_000));
        rates.forget("c_1");
        assert_eq!(rates.take("c_1", Class::Phrases, 6 * S), Ok(()));
    }
}
