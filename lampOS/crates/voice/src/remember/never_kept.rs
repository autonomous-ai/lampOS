//! A forget of what was never kept (`LAMP_MEMORY_FORGET_NEVER_KEPT`, #9695's
//! reason 3, category D).
//!
//! With `LAMP_MEMORY_PERSONAL_NEEDS_FACE`, a `remember` about a person while
//! nobody is known is refused ([`super::needs_face::NOT_KEPT`]). When the
//! person then asks to forget that same thing, the forget's heard line is
//! often one the lamp can't read as naming a kept thing, so it removes
//! nothing and asks which ([`super::FORGET_UNCLEAR`]). The lamp then claims
//! the note is ambiguous and promises to remove it on a second ask, though
//! nothing of it was ever kept (the 7 Dec host packet: 2 of the 14 lost
//! pairs tagged with a claimed ability or state).
//!
//! With the switch on, a refused keep's words are held in this process for
//! [`WITHIN`] (never written, never journalled, at most [`MOST`] of them),
//! and an unclear forget whose heard line names one of them
//! ([`names_refused`]) is answered "never kept" ([`FLAG`], [`NOTE`]) in place
//! of asking which. Any keep that reaches the memory lets them all go
//! ([`clear`]), so "never kept" is never said of something kept since.
//! Nothing is removed either way. Off, nothing is held and every answer is
//! as before.
use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

/// Only the exact value `on`; off unless set.
pub const ENVIRONMENT: &str = "LAMP_MEMORY_FORGET_NEVER_KEPT";

/// How long a refused keep's words are held: about one conversation.
pub const WITHIN: Duration = Duration::from_secs(10 * 60);

/// The most refused keeps held at once; the oldest goes first.
pub const MOST: usize = 4;

/// The fixed flag on a forget answered "never kept": kept past the
/// after-forget chat reset (`second_provider::after_forget::status`), never
/// its note's words.
pub const FLAG: &str = "never_kept";

/// What the model is told of it.
pub const NOTE: &str = "Nothing was forgotten, because none of it was kept: when they asked to keep it, nobody known was speaking, so it wasn't kept. Say so in a few words. Don't ask which thing they meant, and don't promise to remove it later.";

/// What the chat after a forget is told of [`FLAG`]
/// (`second_provider::after_forget::context`), only when an outcome carries it.
pub const OUTCOME: &str = " never_kept=true means nothing was removed because it was never kept: when they asked to keep it, nobody known was speaking. Say so in a few words; do not ask which thing they meant, and do not promise to remove it later.";

/// The journal's line: no word of the line or of the keep.
pub const LINE: &str = "lamp-voice provider: a forget of a keep refused earlier was told it was never kept (LAMP_MEMORY_FORGET_NEVER_KEPT)";

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static HELD_FOR_TEST: std::cell::RefCell<VecDeque<Refused>> =
        const { std::cell::RefCell::new(VecDeque::new()) };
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

/// A refused keep's content words and when it was refused.
struct Refused {
    at: Instant,
    words: BTreeSet<String>,
}

#[cfg(not(test))]
static HELD: std::sync::Mutex<VecDeque<Refused>> = std::sync::Mutex::new(VecDeque::new());

/// The held keeps: the process's, or in a test this thread's alone, so
/// tests never see each other's.
fn with_held<R>(use_held: impl FnOnce(&mut VecDeque<Refused>) -> R) -> Option<R> {
    #[cfg(test)]
    {
        Some(HELD_FOR_TEST.with(|held| use_held(&mut held.borrow_mut())))
    }
    #[cfg(not(test))]
    {
        HELD.lock().ok().map(|mut held| use_held(&mut held))
    }
}

/// Words that say what to do with a thing, not which thing it is.
const NOT_NAMING: &str = "about again all and are can clear could delete drop erase everything \
    for forget forgot from hey its just keep kept lamp mine now one only please remember remove \
    said that the these thing things this those told was were what will with would you your yours";

/// The content words of `text`: lower case, three letters or more, none of
/// [`NOT_NAMING`].
fn words(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| {
            word.chars().count() >= 3 && !NOT_NAMING.split_whitespace().any(|not| not == *word)
        })
        .map(str::to_owned)
        .collect()
}

/// Holds a refused keep: the words heard for its line and the model's text
/// for it, together. Nothing with the switch off or with no content words.
pub fn note_refused(heard: Option<&str>, text: Option<&str>, now: Instant) {
    if !on() {
        return;
    }
    let mut kept = words(heard.unwrap_or_default());
    kept.extend(words(text.unwrap_or_default()));
    if kept.is_empty() {
        return;
    }
    with_held(|held| {
        held.retain(|refused| now.saturating_duration_since(refused.at) < WITHIN);
        held.push_back(Refused {
            at: now,
            words: kept,
        });
        while held.len() > MOST {
            held.pop_front();
        }
    });
}

/// Lets every held keep go: a keep reached the memory, so something said
/// before may be kept now.
pub fn clear() {
    with_held(VecDeque::clear);
}

/// Whether the forget's heard `line` names a keep refused within [`WITHIN`]
/// of `now`: at least two of its content words, and at least two thirds of
/// them, are that keep's. A line of fewer than two content words ("forget
/// that", "forget my address") names nothing here: it stays unclear, as
/// before. False with the switch off or nothing heard.
pub fn names_refused(line: Option<&str>, now: Instant) -> bool {
    if !on() {
        return false;
    }
    let Some(line) = line else {
        return false;
    };
    let named = words(line);
    if named.len() < 2 {
        return false;
    }
    with_held(|held| {
        held.iter()
            .filter(|refused| now.saturating_duration_since(refused.at) < WITHIN)
            .any(|refused| {
                let shared = named.intersection(&refused.words).count();
                shared >= 2 && shared * 3 >= named.len() * 2
            })
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(on: bool) {
        set_on_for_test(Some(on));
        clear();
    }

    /// The packet's two cases, in made-up words of the same shape: the
    /// forget names the refused keep, so it was never kept.
    #[test]
    fn a_forget_naming_a_refused_keep_is_never_kept() {
        fresh(true);
        let now = Instant::now();
        note_refused(
            Some("Remember this test note: my toy boat is called Wren."),
            Some("The user's toy boat is called Wren (a test note)."),
            now,
        );
        assert!(names_refused(
            Some("Forget only the test note about my toy boat called Wren."),
            now
        ));
        note_refused(
            Some("Remember this test note: in my pretend park, the bench is green."),
            None,
            now,
        );
        assert!(names_refused(
            Some("Remove just the test note about the green bench in my pretend park."),
            now
        ));
        set_on_for_test(None);
    }

    /// Another thing, a bare "forget that", or one word in common: unclear,
    /// as before. So is a keep refused longer ago than [`WITHIN`].
    #[test]
    fn another_thing_or_too_few_words_or_too_long_ago_stays_unclear() {
        fresh(true);
        let now = Instant::now();
        note_refused(Some("Remember my sister's birthday is in May."), None, now);
        for line in [
            "Forget that.",
            "Forget my address.",
            "Forget my sister's phone number.",
            "Forget what I said about the garden gate.",
        ] {
            assert!(!names_refused(Some(line), now), "{line}");
        }
        assert!(names_refused(
            Some("Forget my sister's birthday in May."),
            now
        ));
        assert!(!names_refused(
            Some("Forget my sister's birthday in May."),
            now + WITHIN
        ));
        assert!(!names_refused(None, now));
        set_on_for_test(None);
    }

    /// A keep that reached the memory lets every refused one go: the same
    /// words may be kept now.
    #[test]
    fn a_keep_that_reached_the_memory_lets_them_go() {
        fresh(true);
        let now = Instant::now();
        note_refused(Some("Remember my toy boat is called Wren."), None, now);
        clear();
        assert!(!names_refused(Some("Forget my toy boat called Wren."), now));
        set_on_for_test(None);
    }

    /// At most [`MOST`] held; the oldest goes first.
    #[test]
    fn only_the_newest_few_are_held() {
        fresh(true);
        let now = Instant::now();
        note_refused(Some("Remember my toy boat is called Wren."), None, now);
        for index in 0..MOST {
            note_refused(
                Some(&format!("Remember plan {index} alpha bravo")),
                None,
                now,
            );
        }
        assert!(!names_refused(Some("Forget my toy boat called Wren."), now));
        assert!(names_refused(Some("Forget plan alpha bravo."), now));
        set_on_for_test(None);
    }

    /// Off: nothing is held and nothing is named.
    #[test]
    fn off_nothing_is_held() {
        fresh(false);
        let now = Instant::now();
        note_refused(Some("Remember my toy boat is called Wren."), None, now);
        set_on_for_test(Some(true));
        assert!(!names_refused(Some("Forget my toy boat called Wren."), now));
        set_on_for_test(Some(false));
        assert!(!names_refused(Some("Forget my toy boat called Wren."), now));
        set_on_for_test(None);
    }
}
