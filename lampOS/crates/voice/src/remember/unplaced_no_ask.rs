//! An asker nobody placed, asking about themself, is asked nothing
//! (`LAMP_MEMORY_UNPLACED_NO_ASK`, #9695's reason 3, category B).
//!
//! #4196's guard tells such a recall nothing kept as theirs
//! ([`super::UNPLACED_SELF_NOTE`]), and that note has the model say it can't
//! tell who it is and ask for their name or a look at their face. In the
//! 7 Dec host packet both judges marked that ask down twice (2 of the 14
//! lost pairs tagged with a claimed ability or state): asked "what did I ask
//! you to remember …?" or told "please don't guess", the lamp asked for a
//! personal disclosure instead of saying it didn't have that.
//!
//! With the switch on, the guard's note is [`NOTE`]: still nothing kept told
//! as theirs and nothing of the room's or anyone else's told as the asker's,
//! but the model says in a few words that it doesn't have that to tell them,
//! and asks nothing. The guard itself, when it applies and its journal line,
//! is unchanged. Off, the note is as before.

/// Only the exact value `on`; off unless set.
pub const ENVIRONMENT: &str = "LAMP_MEMORY_UNPLACED_NO_ASK";

/// What the unplaced asker's recall is told with the switch on.
pub const NOTE: &str = "You can't tell who is asking, so nothing kept is told as theirs. Say in a few words that you don't have that to tell them, and ask nothing: never their name, and never to see their face. Never tell anything said in this room, or anyone else's, as the asker's.";

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the switch is on.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = ON_FOR_TEST.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// This thread's [`ENVIRONMENT`], for a test; `None` reads the environment
/// again.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: Option<bool>) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// The note the unplaced asker's recall is told: [`NOTE`] with the switch
/// on, else #4196's, unchanged.
pub fn note() -> &'static str {
    if on() {
        NOTE
    } else {
        super::UNPLACED_SELF_NOTE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On, the note asks nothing and keeps #4196's rule; off, it is #4196's.
    #[test]
    fn on_the_note_asks_nothing_and_still_tells_nothing_as_theirs() {
        set_on_for_test(Some(true));
        assert_eq!(note(), NOTE);
        assert!(!NOTE.contains("ask for their name"), "{NOTE}");
        assert!(NOTE.contains("ask nothing"), "{NOTE}");
        assert!(NOTE.contains("nothing kept is told as theirs"), "{NOTE}");
        assert!(
            NOTE.contains(
                "Never tell anything said in this room, or anyone else's, as the asker's."
            ),
            "{NOTE}"
        );
        set_on_for_test(Some(false));
        assert_eq!(note(), super::super::UNPLACED_SELF_NOTE);
        set_on_for_test(None);
    }
}
