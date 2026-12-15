//! Commit a playback cut once, before the next turn snapshots the thread.
//! The ledger counts output samples per piece, not word timestamps.
use crate::said_as_heard::{self, HeardOfCut, Piece};
use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct Boundary(Mutex<Option<(u64, u64)>>);

impl Boundary {
    pub(crate) fn consume(
        &self,
        previous: Option<(u64, u64)>,
        session: u64,
        next: u64,
        cut: HeardOfCut,
        recorded: u64,
        pieces: &[Piece],
    ) -> Option<(String, usize)> {
        let key = (cut.request, session);
        if previous != Some(key) || next <= cut.request {
            return None;
        }
        let mut last = self.0.lock().ok()?;
        if *last == Some(key) {
            return None;
        }
        // A cancelled answer can have no packet yet. Never borrow a previous
        // request's words, even if its audio is still in the output ledger.
        let pieces = if recorded == cut.request { pieces } else { &[] };
        let words = said_as_heard::heard(pieces, cut.samples);
        let said = if !words.is_empty() && crate::sign_in::marked(cut.request) {
            crate::sign_in::SAID_LINE.to_owned()
        } else {
            crate::sign_in::scrub_piece(&words)
        };
        *last = Some(key);
        Some((said, said_as_heard::words_in(pieces)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cut(boundary: &Boundary, session: u64, samples: u64) -> Option<(String, usize)> {
        let pieces = ["First word", "never heard"].map(|words| Piece {
            words: Some(words.into()),
            samples: 100,
        });
        boundary.consume(
            Some((81, 2)),
            session,
            82,
            HeardOfCut {
                request: 81,
                samples,
            },
            81,
            &pieces,
        )
    }

    #[test]
    fn cut_at_a_word_boundary() {
        let b = Boundary::default();
        assert_eq!(cut(&b, 3, 100), None);
        assert_eq!(cut(&b, 2, 100), Some(("First word".into(), 4)));
        assert_eq!(cut(&b, 2, 200), None);
    }

    #[test]
    fn before_first_word_no_previous_audio_is_kept() {
        let b = Boundary::default();
        let old = Piece {
            words: Some("old".into()),
            samples: 20,
        };
        assert_eq!(
            b.consume(
                Some((2, 3)),
                3,
                4,
                HeardOfCut {
                    request: 2,
                    samples: 0
                },
                1,
                &[old]
            ),
            Some((String::new(), 0))
        );
    }

    #[test]
    fn interrupted_confirmation_is_not_consent() {
        use crate::services;
        services::pending_for_test(Some(services::Pending::new(
            "id",
            81,
            std::time::Instant::now(),
            "Send a mail.",
            "ann",
        )));
        let (said, _) = cut(&Boundary::default(), 2, 100).unwrap();
        crate::thread::Thread::new().heard_only(81, &said);
        assert!(services::pending_for_test_take().unwrap().cut);
    }
}

/// A receipt belongs to one dispatch and must never cross a speaker or session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Audience {
    session: u64,
    owner: String,
}

impl Audience {
    pub(crate) fn for_turn(
        begun: Option<(u64, u64)>,
        request: u64,
        scope: Option<&crate::memory_scope::ScopeLease>,
    ) -> Option<Self> {
        let (current, session) = begun?;
        if current != request || scope.is_some_and(|lease| lease.key().session != session) {
            return None;
        }
        Some(Self {
            session,
            owner: crate::services::owner_of(scope)?,
        })
    }
}

/// A late service completion can settle its receipt without authorizing
/// speech on the turn that was waiting for it.
#[derive(Debug)]
pub(crate) struct LostReceipt(u64);

impl LostReceipt {
    pub(crate) fn report(self) {
        eprintln!(
            "lamp-voice second: request {} lost the turn while waiting for a receipt",
            self.0
        );
    }
}

pub(crate) fn publication(
    request: u64,
    current: Option<u64>,
    same_owner: bool,
) -> Result<(), LostReceipt> {
    if current == Some(request) && same_owner {
        Ok(())
    } else {
        Err(LostReceipt(request))
    }
}

#[test]
fn a_late_receipt_belongs_to_its_turn_and_owner() {
    assert!(publication(3, Some(3), true).is_ok());
    assert!(publication(3, Some(4), true).is_err());
    assert!(publication(3, None, true).is_err());
    assert!(publication(3, Some(3), false).is_err());
}
