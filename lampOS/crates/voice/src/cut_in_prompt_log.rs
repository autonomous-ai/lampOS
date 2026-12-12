//! Removed (the owner's 11 Dec "remove all switches", Queue #9075): the
//! debug switch that journaled a cut-in's prompt, people's words among it
//! (#6218). It was off in every product unit; nothing is journaled now.
//!
//! What is left is only what the second route's files still read
//! (`process.rs`, `second_provider.rs`, `second_provider/worker.rs`), each
//! fixed at the product's value, off, until their owner takes the reads out.

use crate::second_provider::net::Message;

/// The removed switch's name, still listed by `process.rs`; nothing reads
/// its value.
pub const ENVIRONMENT: &str = "LAMP_CUT_IN_PROMPT_LOG";

/// Always off: the switch is removed.
pub fn on() -> bool {
    false
}

/// One chat request of a turn, as the second route still builds it.
pub struct Asked<'a> {
    pub request: u64,
    pub round: usize,
    pub messages: &'a [Message],
    /// The request's bytes and its tool count, when the services can say.
    pub measured: Option<(usize, usize)>,
}

/// Never a block: the switch is removed.
pub fn told(_on: bool, _cut_in: bool, _private: bool, _asked: &Asked<'_>) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removed_switch_is_off_and_journals_nothing() {
        assert!(!on());
        let messages = [Message::user(
            "Hold on, Lamp, make the light a little warmer",
        )];
        let asked = Asked {
            request: 21,
            round: 1,
            messages: &messages,
            measured: Some((14_210, 61)),
        };
        assert_eq!(told(true, true, false, &asked), None);
    }
}
