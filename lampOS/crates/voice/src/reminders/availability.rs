//! Bounded parent mailbox. An opening never replaces an unsent closed interval.
use super::{FromWorker, ToWorker};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, io};

const CAPACITY: usize = 64;
const RENEW_US: u64 = 250_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Availability {
    Available,
    Away,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Muted {
    Slide,
    Software,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observation {
    pub sequence: u64,
    pub since_us: u64,
    pub at_us: u64,
    pub presence: Availability,
    pub muted: Option<Muted>,
    /// Delivery eligibility only; never a capture or speaker permission.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed_output: bool,
}
impl Observation {
    pub fn closed_available(&self) -> bool {
        self.closed_output
            && self.muted == Some(Muted::Slide)
            && self.presence == Availability::Unknown
    }
    pub fn unavailable(&self) -> bool {
        self.muted.is_some() || self.presence == Availability::Away
    }
    pub fn available(&self) -> bool {
        self.muted.is_none() && self.presence == Availability::Available
    }
}

#[derive(Default)]
pub(super) struct Mailbox {
    last: Option<Observation>,
    pending: VecDeque<Observation>,
    sent: bool,
    kept: u64,
    kept_available: bool,
    kept_closed: bool,
    closed_until: Option<u64>,
    last_look_us: Option<u64>,
}
impl Mailbox {
    pub fn observe_closed(&mut self, allowed: bool, now_us: u64) -> io::Result<()> {
        self.closed_until = allowed.then(|| now_us.saturating_add(50_000));
        if allowed {
            // The slide/control proof says nothing about room presence.
            self.observe(Availability::Unknown, Some(Muted::Slide), now_us)
        } else if self.last.as_ref().is_some_and(|last| last.closed_output) {
            self.observe(Availability::Unknown, None, now_us)
        } else {
            Ok(())
        }
    }
    pub fn closed_available(&self, now_us: u64) -> bool {
        self.closed_until.is_some_and(|until| now_us < until)
            && self.kept_closed
            && self.kept > 0
            && self
                .last
                .as_ref()
                .is_some_and(Observation::closed_available)
            && self.pending.iter().all(Observation::closed_available)
    }
    pub fn observe(
        &mut self,
        presence: Availability,
        muted: Option<Muted>,
        now_us: u64,
    ) -> io::Result<()> {
        let closed_output = self.closed_until.is_some_and(|until| now_us < until)
            && muted == Some(Muted::Slide)
            && presence == Availability::Unknown;
        let continuous = self
            .last_look_us
            .is_some_and(|last| now_us.saturating_sub(last) <= super::LEASE_US);
        self.last_look_us = Some(now_us);
        if let Some(last) = &self.last {
            if now_us < last.at_us {
                return Err(io::Error::other("reminder availability clock regressed"));
            }
            if last.presence == presence
                && last.muted == muted
                && last.closed_output == closed_output
                && now_us - last.at_us < RENEW_US
            {
                return Ok(());
            }
        }
        let same = self.last.as_ref().is_some_and(|last| {
            last.presence == presence && last.muted == muted && last.closed_output == closed_output
        });
        // Keep the transition's first timestamp and extend only an unsent
        // renewal. A slow child does not consume one slot each 250 ms.
        if same
            && continuous
            && (!self.sent || self.pending.len() > 1)
            && let Some(tail) = self.pending.back_mut()
        {
            tail.at_us = now_us;
            self.last = Some(tail.clone());
            return Ok(());
        }
        if self.pending.len() >= CAPACITY {
            return Err(io::Error::other("reminder availability mailbox full"));
        }
        let sequence = self
            .last
            .as_ref()
            .map_or(Some(1), |last| last.sequence.checked_add(1))
            .ok_or_else(|| io::Error::other("reminder availability sequence exhausted"))?;
        let since_us = if same && continuous {
            self.last.as_ref().map_or(now_us, |last| last.at_us)
        } else {
            now_us
        };
        let observation = Observation {
            sequence,
            since_us,
            at_us: now_us,
            presence,
            muted,
            closed_output,
        };
        self.last = Some(observation.clone());
        self.pending.push_back(observation);
        Ok(())
    }
    pub fn available(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|last| last.available() && self.kept > 0 && self.kept_available)
            && self.pending.iter().all(Observation::available)
    }
    pub fn confirmed_unavailable(&self) -> bool {
        self.last.as_ref().is_some_and(Observation::unavailable)
            || self.pending.iter().any(Observation::unavailable)
    }
    pub fn command(&self) -> Option<ToWorker> {
        (!self.sent)
            .then(|| self.pending.front().cloned())
            .flatten()
            .map(|observation| ToWorker::Availability { observation })
    }
    pub fn sent(&mut self) {
        self.sent = true;
    }
    pub fn kept(&mut self, sequence: u64) {
        if self
            .pending
            .front()
            .is_some_and(|front| front.sequence == sequence)
        {
            self.kept = sequence;
            self.kept_closed = self
                .pending
                .front()
                .is_some_and(Observation::closed_available);
            self.kept_available = self
                .pending
                .pop_front()
                .is_some_and(|seen| seen.available());
            self.sent = false;
        }
    }
    #[cfg(test)]
    pub fn available_for_test() -> Self {
        Self {
            last: Some(Observation {
                sequence: 1,
                since_us: 0,
                at_us: 0,
                presence: Availability::Available,
                muted: None,
                closed_output: false,
            }),
            kept: 1,
            kept_available: true,
            ..Self::default()
        }
    }
}

pub(super) fn kept(sequence: u64) -> FromWorker {
    FromWorker::AvailabilityKept { sequence }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_permission_needs_durable_mailbox_and_fresh_independent_control_proof() {
        let mut mailbox = Mailbox::default();
        mailbox.observe_closed(true, 1_000_000).unwrap();
        assert!(!mailbox.available());
        assert!(!mailbox.closed_available(1_000_001));
        let Some(ToWorker::Availability { observation }) = mailbox.command() else {
            panic!("observation")
        };
        assert_eq!(observation.presence, Availability::Unknown);
        assert_eq!(observation.muted, Some(Muted::Slide));
        mailbox.sent();
        mailbox.kept(observation.sequence);
        assert!(mailbox.closed_available(1_000_001));
        assert!(!mailbox.closed_available(1_050_000));
        mailbox.observe_closed(true, 1_050_000).unwrap();
        assert!(mailbox.closed_available(1_050_001));
        mailbox
            .observe(Availability::Unknown, Some(Muted::Software), 1_050_002)
            .unwrap();
        assert!(!mailbox.closed_available(1_050_003));
        mailbox.observe_closed(false, 1_050_004).unwrap();
        assert!(!mailbox.closed_available(1_050_005));
        assert!(!mailbox.available());
    }

    #[test]
    fn a_minute_of_backpressure_keeps_closed_coverage_and_the_return_in_three_slots() {
        let mut mailbox = Mailbox::default();
        mailbox
            .observe(Availability::Unknown, Some(Muted::Slide), 1_000_000)
            .unwrap();
        let Some(ToWorker::Availability { observation: first }) = mailbox.command() else {
            panic!("first close")
        };
        mailbox.sent();
        for step in 1..=240 {
            mailbox
                .observe(
                    Availability::Unknown,
                    Some(Muted::Slide),
                    1_000_000 + step * RENEW_US,
                )
                .unwrap();
        }
        mailbox
            .observe(Availability::Available, None, 61_100_000)
            .unwrap();
        assert_eq!(mailbox.pending.len(), 3);
        assert!(!mailbox.available());
        mailbox.kept(first.sequence);
        let Some(ToWorker::Availability {
            observation: closed,
        }) = mailbox.command()
        else {
            panic!("closed coverage")
        };
        assert_eq!((closed.since_us, closed.at_us), (1_000_000, 61_000_000));
        mailbox.sent();
        mailbox.kept(closed.sequence);
        assert!(
            !mailbox.available(),
            "return still needs durable acceptance"
        );
        let Some(ToWorker::Availability {
            observation: opened,
        }) = mailbox.command()
        else {
            panic!("return")
        };
        mailbox.sent();
        mailbox.kept(opened.sequence);
        assert!(mailbox.available());
    }

    #[test]
    fn coalescing_never_bridges_an_unobserved_gap() {
        let mut mailbox = Mailbox::default();
        mailbox
            .observe(Availability::Away, None, 1_000_000)
            .unwrap();
        mailbox
            .observe(Availability::Away, None, 20_000_000)
            .unwrap();
        assert_eq!(mailbox.pending.len(), 2);
        assert_eq!(mailbox.pending[0].at_us, 1_000_000);
        assert_eq!(mailbox.pending[1].since_us, 20_000_000);
    }
}
