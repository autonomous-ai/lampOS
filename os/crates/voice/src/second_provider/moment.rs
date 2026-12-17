//! A moment's silence is the model's own choice (#10683). A skill's own
//! note marked `moment` by lamp-skills' trigger run is framed as a moment
//! here ([`crate::say::moment_turn`]), and only that turn is offered
//! [`crate::say::STAY_QUIET`]. The model's
//! call of it, never the words of its answer, ends the turn: the round's
//! other calls (a glance) run, no round follows, and the say is answered
//! `unsaid` when none of the answer's words went out.
use super::*;

/// Whether the turn is a moment: a written turn marked so by its source
/// (`ProviderInput::Written`'s `moment`), never by its words.
pub(super) fn of_asker(asked: Asker) -> bool {
    matches!(
        asked,
        Asker::Written {
            moment: true,
            looking: false,
            search: false,
            quoted: false,
            news: false,
        }
    )
}

/// Whether `name`, called in this turn, is the model leaving it unsaid.
pub(super) fn quiet_call(moment: bool, name: &str) -> bool {
    moment && name == crate::say::STAY_QUIET
}

/// The turn ends after the round that called [`quiet_call`]. With none of
/// its words out, the coordinator is told, so the say is answered
/// `unsaid` ([`crate::say::STAYED_QUIET`]); with words out, it is what
/// those words make it.
pub(super) async fn stayed_quiet(
    shared: &Shared,
    request: u64,
    round: impl std::fmt::Display,
    words_out: bool,
) -> Result<(), Stop> {
    eprintln!(
        "lamp-voice second: request {request} chat round {round}: the model called {}: the moment ends here{}",
        crate::say::STAY_QUIET,
        if words_out {
            ", after words that went out"
        } else {
            ", unsaid"
        }
    );
    if !words_out && !shared.emit(ProviderOutput::StayedQuiet { request }).await {
        return Err(Stop::Gone);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_moments_own_call_leaves_it_unsaid() {
        let written = |moment, quoted| Asker::Written {
            looking: false,
            search: false,
            quoted,
            news: false,
            moment,
        };
        assert!(of_asker(written(true, false)));
        // Unmarked, quoted, or a person's line: no moment.
        assert!(!of_asker(written(false, false)));
        assert!(!of_asker(written(true, true)));
        assert!(!of_asker(Asker::Spoken));
        assert!(quiet_call(true, crate::say::STAY_QUIET));
        assert!(!quiet_call(false, crate::say::STAY_QUIET));
        assert!(!quiet_call(true, "look_at"));
    }
}
