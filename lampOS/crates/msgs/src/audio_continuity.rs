//! Continuity of microphone audio across the capture, speech and name readers.
//! Use the source's monotonic timestamp, even when blocks are read in a burst.
//! Compare stamps only within one source and microphone incarnation.

/// Maximum interval for adjacent capture blocks or pairs on the microphone topic.
pub const MAX_INTERVAL_US: u64 = 50_000;
/// A live frame stops granting input authority at this age.
pub const INPUT_LEASE_US: u64 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub sequence: u64,
    pub at_us: u64,
}

impl Stamp {
    pub fn follows(self, previous: Self) -> bool {
        previous.sequence.checked_add(1) == Some(self.sequence)
            && self
                .at_us
                .checked_sub(previous.at_us)
                .is_some_and(|dt| dt <= MAX_INTERVAL_US)
    }

    /// Retained pre-roll may be older. Only the current trigger or a new
    /// live frame can renew authority.
    pub fn live(self, now_us: u64) -> bool {
        now_us
            .checked_sub(self.at_us)
            .is_some_and(|age| age < INPUT_LEASE_US)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_must_be_consecutive_and_on_the_capture_clock() {
        let first = Stamp {
            sequence: 0,
            at_us: 10,
        };
        let next = Stamp {
            sequence: 1,
            at_us: 10 + MAX_INTERVAL_US,
        };
        assert!(next.follows(first));
        assert!(
            !Stamp {
                at_us: next.at_us + 1,
                ..next
            }
            .follows(first)
        );
        assert!(!Stamp { at_us: 9, ..next }.follows(first));
        assert!(
            !Stamp {
                sequence: 2,
                ..next
            }
            .follows(first)
        );
        assert!(!first.follows(Stamp {
            sequence: u64::MAX,
            ..first
        }));
        assert!(first.live(10 + INPUT_LEASE_US - 1));
        assert!(!first.live(10 + INPUT_LEASE_US));
        assert!(!first.live(9));
    }
}
