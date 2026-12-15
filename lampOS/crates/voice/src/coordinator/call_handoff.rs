/// How long after a turn's end a sound may begin and still go on from it.
const GOES_ON_WITHIN_US: u64 = crate::second_provider::NAME_CARRIES_FOR.as_micros() as u64;

/// The second route carries a bare call into the next line when name carry is on.
pub(super) fn call_takes_next_from_environment() -> bool {
    enabled(
        std::env::var(crate::second_provider::NAME_CARRIES_ENVIRONMENT)
            .ok()
            .as_deref(),
    )
}

/// The turn, and when its speech ended, whose final `words` are only the
/// lamp's name (`crate::attention::only_the_name`), when a sound begun within 2.5 s of its end takes
/// the turn as [`goes_on`] says, decided at once. `None` with the switch off.
pub(super) fn called(
    on: bool,
    words: &str,
    in_hand: Option<(u64, bool)>,
    ended: Option<(u64, u64)>,
) -> Option<(u64, u64)> {
    let (turn, _) = in_hand.filter(|(_, unheard)| on && *unheard)?;
    let ended = ended.filter(|(ended, _)| *ended == turn)?;
    crate::attention::only_the_name(words).then_some(ended)
}

fn enabled(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether a sound first read at `first_read_us` goes on from the turn
/// `open` names: still the turn in hand, none of its answer heard, and the
/// sound begun within [`GOES_ON_WITHIN_US`] of its end.
pub(super) fn goes_on(
    open: Option<(u64, u64)>,
    in_hand: Option<(u64, bool)>,
    first_read_us: u64,
) -> bool {
    open.is_some_and(|(turn, ended_us)| {
        in_hand == Some((turn, true)) && first_read_us <= ended_us.saturating_add(GOES_ON_WITHIN_US)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only `on` turns it on.
    #[test]
    fn it_is_on_only_with_on() {
        for value in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!enabled(value), "{value:?}");
        }
        assert!(enabled(Some("on")));
    }

    /// The call taking the next line: the turn in hand whose words are only the
    /// lamp's name, its answer unheard, is called; a sound begun within 2.5 s
    /// of its end takes the turn. Nothing with the switch off, with more words
    /// than the name, for an end not this turn's, or once its answer is heard.
    #[test]
    fn a_sound_just_after_the_bare_name_takes_the_turn() {
        let waiting = Some((7, true));
        let ended = Some((7, 1_000_000));
        for alone in ["Lamp.", "Lamp", "Hey Lamp,", "Lamb."] {
            assert_eq!(
                called(true, alone, waiting, ended),
                Some((7, 1_000_000)),
                "{alone}"
            );
        }
        assert_eq!(called(false, "Lamp.", waiting, ended), None);
        assert_eq!(called(true, "Lamp, tell me a joke.", waiting, ended), None);
        assert_eq!(called(true, "Hey Lamp, my name is", waiting, ended), None);
        assert_eq!(called(true, "Lamp.", waiting, Some((6, 1_000_000))), None);
        assert_eq!(called(true, "Lamp.", Some((7, false)), ended), None);
        assert_eq!(called(true, "Lamp.", None, ended), None);
        let call = called(true, "Lamp.", waiting, ended);
        assert!(goes_on(call, waiting, 1_300_000), "the line 300 ms after");
        assert!(goes_on(call, waiting, 3_500_000), "at 2.5 s");
        assert!(!goes_on(call, waiting, 3_500_001), "past 2.5 s");
        assert!(
            !goes_on(call, Some((7, false)), 1_300_000),
            "its answer heard"
        );
    }
}
