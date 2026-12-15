//! A spoken interruption yields the floor. Only a real stop ends the
//! active run. Sleep is requested by the voice tool and needs a way back.
use crate::without_a_tool::Head;

/// Losing ownership during a speaker match cancels the old join.
/// The caller holds the in-flight lock until it has updated the thread.
#[derive(Debug)]
pub(crate) struct LostJoin(u64);

impl LostJoin {
    pub(crate) fn report(self) {
        eprintln!(
            "lamp-voice second: request {} no longer owns the pending join",
            self.0
        );
    }
}

pub(crate) fn check_join(request: u64, joining: bool, owner: Option<u64>) -> Result<(), LostJoin> {
    if joining && owner != Some(request) {
        return Err(LostJoin(request));
    }
    Ok(())
}

/// A newer turn survives retirement of an older one. Release the look
/// before the caller drops the retired turn.
pub(crate) fn retire(
    engine: &crate::second_provider::Engine,
    current: Option<u64>,
    through: u64,
) -> bool {
    if current.is_some_and(|id| id <= through) {
        engine.look_answer_cut("a newer turn took over");
        true
    } else {
        false
    }
}

pub(crate) fn can_sleep(head: Head) -> bool {
    head == Head::Sleep
}

/// Return whether a stop targets a quiet run, or None to continue processing
/// the sentence. The worker clears its own record once. StopAnswered tells the coordinator
/// to cancel the run using its separate record.
pub(crate) fn interrupt(
    words: &str,
    playing: bool,
    just_after: bool,
    admitted: bool,
    suppressed: bool,
    protected: impl FnOnce() -> bool,
    take_run: impl FnOnce() -> bool,
) -> Option<bool> {
    let words = crate::call_name::without_call(words);
    let bare = crate::wait_words::only_a_stop(words);
    if suppressed
        || !(crate::spoken_stop::is_stop_request(words) || (playing && bare))
        || protected()
    {
        return None;
    }
    if !admitted && !bare {
        return None;
    }
    // In quiet, an unaddressed line can end a run only as a command.
    // The stop vocabulary also contains nouns and their modifiers.
    if !playing && !admitted {
        let words = crate::not_speech::plain_words(words);
        let command = words.iter().map(String::as_str).find(|w| {
            !crate::wait_words::FILLERS.contains(w)
                && !crate::wait_words::ACKNOWLEDGEMENTS.contains(w)
                && *w != "please"
        });
        if !command.is_some_and(crate::stop_words::stop_word) {
            return None;
        }
    }
    let run = take_run();
    (run || playing || (admitted && just_after)).then_some(run && !playing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_join_requires_the_original_owner() {
        assert!(check_join(4, true, Some(4)).is_ok());
        assert!(check_join(4, true, Some(5)).is_err());
        assert!(check_join(4, true, None).is_err());
        assert!(check_join(4, false, None).is_ok());
    }

    #[test]
    fn stop_checks_for_work_once_over_playback_or_in_quiet() {
        for playing in [true, false] {
            let mut taken = 0;
            assert_eq!(
                interrupt(
                    "Stop.",
                    playing,
                    false,
                    false,
                    false,
                    || false,
                    || {
                        taken += 1;
                        true
                    }
                ),
                Some(!playing)
            );
            assert_eq!(taken, 1);
        }
        assert_eq!(
            interrupt("Stop.", true, false, false, false, || false, || false),
            Some(false)
        );
        assert_eq!(
            interrupt("Stop.", false, false, false, false, || false, || false),
            None
        );
    }
    #[test]
    fn silence_echo_and_other_requests_never_check_for_a_run() {
        for (line, echo, protected) in [
            ("", false, false),
            ("Stop.", true, false),
            ("Stop.", false, true),
            ("Please don't stop.", false, false),
        ] {
            assert_eq!(
                interrupt(
                    line,
                    true,
                    false,
                    true,
                    echo,
                    || protected,
                    || panic!("checked a run")
                ),
                None
            );
        }
    }
    #[test]
    fn quiet_work_needs_a_command_to_interrupt_it() {
        assert_eq!(
            interrupt(
                "The stop.",
                false,
                false,
                false,
                false,
                || false,
                || panic!("not a command")
            ),
            None
        );
        assert_eq!(
            interrupt(
                "Okay, please stop.",
                false,
                false,
                false,
                false,
                || false,
                || true
            ),
            Some(true)
        );
    }

    #[test]
    fn sleeping_needs_a_wake_control() {
        assert!(can_sleep(Head::Sleep));
        assert!(!can_sleep(Head::Touch));
        assert!(!can_sleep(Head::None));
    }
}
