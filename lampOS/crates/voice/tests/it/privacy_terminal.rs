//! Failure evidence for the Linux privacy fixture, kept pure for host tests.
//! No waits, retry decisions or changed errors: only a bounded diagnostic drain.
use std::io;

pub(super) const DRAIN_LIMIT: usize = 32;

#[derive(Debug)]
pub(super) enum DrainEnd {
    /// No more readable messages now; this does not prove no Fault was sent.
    Empty,
    ReceiveError(io::Error),
    /// No extra probe: the queue may have exactly this many messages or more.
    LimitReached,
}

#[derive(Debug)]
pub(super) struct TerminalEvidence {
    pub first_fault: Option<String>,
    pub received: usize,
    pub end: DrainEnd,
}

impl std::fmt::Display for TerminalEvidence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "first_fault={:?}, received={}, drain=",
            self.first_fault, self.received
        )?;
        match &self.end {
            DrainEnd::Empty => write!(f, "empty (no further readable event)"),
            DrainEnd::ReceiveError(error) => write!(f, "receive error: {error:?}"),
            DrainEnd::LimitReached => write!(f, "limit reached (tail uninspected)"),
        }
    }
}

/// `receive` returns None for an empty queue, Some(None) for a non-Fault,
/// and Some(Some(code)) for a Fault. Retain the first Fault even if a later
/// receive fails or the bound is reached. Never probe past the bound and
/// accidentally consume an unrecorded Fault.
fn drain(mut receive: impl FnMut() -> io::Result<Option<Option<String>>>) -> TerminalEvidence {
    let mut evidence = TerminalEvidence {
        first_fault: None,
        received: 0,
        end: DrainEnd::LimitReached,
    };
    for _ in 0..DRAIN_LIMIT {
        match receive() {
            Ok(Some(fault)) => {
                evidence.received += 1;
                if evidence.first_fault.is_none() {
                    evidence.first_fault = fault;
                }
            }
            Ok(None) => {
                evidence.end = DrainEnd::Empty;
                break;
            }
            Err(error) => {
                evidence.end = DrainEnd::ReceiveError(error);
                break;
            }
        }
    }
    evidence
}

/// Snapshot before draining, report separately, and return the exact primary
/// error (including its typed payload). In particular, supplemental Fault text
/// must never enter the panic text used by the fixture's retry classifier.
pub(super) fn retain_on_exit<S>(
    running: io::Result<()>,
    snapshot: impl FnOnce() -> S,
    receive: impl FnMut() -> io::Result<Option<Option<String>>>,
    report: impl FnOnce(&io::Error, S, TerminalEvidence),
) -> io::Result<()> {
    let Err(primary) = running else {
        return Ok(());
    };
    let at_exit = snapshot();
    let evidence = drain(receive);
    report(&primary, at_exit, evidence);
    Err(primary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;

    #[derive(Debug)]
    struct OriginalExit(&'static str);
    impl std::fmt::Display for OriginalExit {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    impl std::error::Error for OriginalExit {}

    #[test]
    fn queued_fault_and_producer_snapshot_survive_the_original_exit() {
        let primary = io::Error::other(OriginalExit("privacy worker exited: exit status: 0"));
        let original_pointer = primary
            .get_ref()
            .unwrap()
            .downcast_ref::<OriginalExit>()
            .unwrap() as *const OriginalExit;
        let sampled = Cell::new(41);
        let mut queue =
            VecDeque::from([None, Some("first fault".into()), Some("later fault".into())]);
        let mut report = None;
        let returned = retain_on_exit(
            Err(primary),
            || sampled.get(),
            || {
                sampled.set(99);
                Ok(queue.pop_front())
            },
            |primary, at_exit, evidence| {
                assert_eq!(primary.to_string(), "privacy worker exited: exit status: 0");
                report = Some((at_exit, evidence));
            },
        )
        .unwrap_err();
        let (at_exit, evidence) = report.expect("exit must retain queued terminal evidence");
        assert_eq!(at_exit, 41, "snapshot precedes the diagnostic drain");
        assert_eq!(evidence.first_fault.as_deref(), Some("first fault"));
        assert_eq!(evidence.received, 3);
        assert!(matches!(evidence.end, DrainEnd::Empty));
        assert_eq!(
            returned
                .get_ref()
                .unwrap()
                .downcast_ref::<OriginalExit>()
                .unwrap() as *const OriginalExit,
            original_pointer
        );
        assert_eq!(
            returned.to_string(),
            "privacy worker exited: exit status: 0"
        );
    }

    #[test]
    fn a_running_child_does_no_diagnostic_work() {
        retain_on_exit(
            Ok(()),
            || panic!("snapshot"),
            || panic!("receive"),
            |_, _: (), _| panic!("report"),
        )
        .unwrap();
    }

    fn observed(mut queue: VecDeque<io::Result<Option<String>>>) -> TerminalEvidence {
        let mut report = None;
        let error = retain_on_exit(
            Err(io::Error::from_raw_os_error(13)),
            || (),
            || queue.pop_front().transpose(),
            |_, (), evidence| report = Some(evidence),
        )
        .unwrap_err();
        assert_eq!(
            error.raw_os_error(),
            Some(13),
            "drain cannot replace the primary error"
        );
        report.expect("diagnostic report")
    }

    #[test]
    fn no_readable_fault_is_distinct_from_receive_error() {
        let empty = observed(VecDeque::new());
        assert!(empty.first_fault.is_none());
        assert!(matches!(empty.end, DrainEnd::Empty));
        let failed = observed(VecDeque::from([Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "stale or malformed feedback",
        ))]));
        assert!(failed.first_fault.is_none());
        assert!(matches!(failed.end, DrainEnd::ReceiveError(_)));
        assert!(failed.to_string().contains("stale or malformed feedback"));
    }

    #[test]
    fn a_later_receive_error_does_not_erase_the_first_fault() {
        let evidence = observed(VecDeque::from([
            Ok(Some("first fault".into())),
            Err(io::Error::new(io::ErrorKind::InvalidData, "decode error")),
        ]));
        assert_eq!(evidence.first_fault.as_deref(), Some("first fault"));
        assert_eq!(evidence.received, 1);
        assert!(matches!(evidence.end, DrainEnd::ReceiveError(_)));
    }

    #[test]
    fn a_fault_at_the_bound_is_retained_and_the_tail_is_not_probed() {
        for fault_at in [0, DRAIN_LIMIT - 1, DRAIN_LIMIT] {
            let mut queue: VecDeque<_> = (0..=DRAIN_LIMIT)
                .map(|index| (index == fault_at).then(|| "boundary fault".into()))
                .collect();
            let mut report = None;
            retain_on_exit(
                Err(io::Error::other("original exit")),
                || (),
                || Ok(queue.pop_front()),
                |_, (), evidence| report = Some(evidence),
            )
            .unwrap_err();
            let evidence = report.unwrap();
            assert_eq!(evidence.received, DRAIN_LIMIT);
            assert!(matches!(evidence.end, DrainEnd::LimitReached));
            assert_eq!(
                evidence.first_fault.as_deref(),
                (fault_at < DRAIN_LIMIT).then_some("boundary fault")
            );
            assert_eq!(queue.len(), 1, "no destructive overflow probe");
            if fault_at == DRAIN_LIMIT {
                assert_eq!(
                    queue.pop_front().unwrap().as_deref(),
                    Some("boundary fault")
                );
            }
        }
    }
}
