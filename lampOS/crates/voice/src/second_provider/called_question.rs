//! Evidence from a spontaneous Nova final on a short, directly called question (#9204).
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering},
};

pub(crate) const ENVIRONMENT: &str = "LAMP_ENDPOINT_CALLED_QUESTION";

pub(crate) const WORDING_ENVIRONMENT: &str = "LAMP_CALLED_QUESTION_WORDING";

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(ENVIRONMENT).as_deref() == Ok("on"))
}

// Carry the line and round origin into the HTTP client's accounting. Each
// fallback attempt gets a separate ID. A missing receipt has unknown cost.
tokio::task_local! { static CHAT_LINE: (u64, &'static str); }

pub(super) async fn account<F: std::future::Future>(
    enabled: bool,
    request: u64,
    origin: &'static str,
    work: F,
) -> F::Output {
    if enabled {
        CHAT_LINE.scope((request, origin), work).await
    } else {
        work.await
    }
}

pub(super) fn chat_attempt(model: &str) -> Option<u64> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    CHAT_LINE.try_with(|(request, origin)| {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        eprintln!("lamp-voice second: request {request}: chat attempt={id} origin={origin} model={model}");
        id
    }).ok()
}

/// Require an explicit address and one punctuated question. A joining word,
/// auxiliary without a complement, or a very short fragment keeps its ordinary wait.
pub fn whole(words: &str) -> bool {
    static WORDING: OnceLock<bool> = OnceLock::new();
    let wording =
        *WORDING.get_or_init(|| std::env::var(WORDING_ENVIRONMENT).as_deref() == Ok("on"));
    whole_with_wording(words, wording)
}

// Only the shape vote uses this slice. STT, admission, chat, and the comparison
// with final words all keep the original transcript.
fn past_address_filler(line: &str) -> &str {
    let Some((filler, rest)) = line.split_once(',') else {
        return line;
    };
    if !["um", "uh", "ok", "okay"]
        .iter()
        .any(|w| filler.trim().eq_ignore_ascii_case(w))
    {
        return line;
    }
    let rest = rest.trim_start();
    let mut words = rest
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let greeting = words.next().unwrap_or_default();
    if ["hey", "hi", "hello"]
        .iter()
        .any(|g| greeting.eq_ignore_ascii_case(g))
        && words
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("lamp"))
    {
        rest
    } else {
        line
    }
}

fn whole_with_wording(words: &str, wording: bool) -> bool {
    let Some(words) = words.trim().strip_suffix('?') else {
        return false;
    };
    // The name as a sentence of its own keeps its wait for the question.
    if words.contains(['.', '!', '?', ';', ':']) {
        return false;
    }
    let words = if wording {
        past_address_filler(words)
    } else {
        words
    };
    let Some(rest) = super::name_call_rest(words).or_else(|| {
        // Nova may omit the comma after "Hey Lamp". With no punctuation,
        // require the explicit greeting to distinguish the noun "lamp".
        let (greeting, rest) = words.trim_start().split_once(char::is_whitespace)?;
        let (name, question) = rest.trim_start().split_once(char::is_whitespace)?;
        (["hey", "hi", "hello"]
            .iter()
            .any(|g| greeting.trim_end_matches(',').eq_ignore_ascii_case(g))
            && name
                .trim_end_matches([',', '.'])
                .eq_ignore_ascii_case("lamp"))
        .then_some(question.trim_start())
    }) else {
        return false;
    };
    if rest.contains(',') {
        return false;
    }
    let mut tokens = rest.split_whitespace();
    let Some(first) = tokens.next() else {
        return false;
    };
    let Some(last) = tokens.next_back() else {
        return false;
    };
    let first = first.to_ascii_lowercase();
    let contracted = wording && matches!(first.as_str(), "what's" | "what’s");
    let count = tokens.count() + 2 + usize::from(contracted);
    (4..=18).contains(&count)
        && matches!(
            if contracted { "what" } else { first.as_str() },
            "what" | "which" | "when" | "where" | "why" | "how" | "who" | "is" | "are"
        )
        && crate::unfinished_words::trailing(rest).is_none()
        && !matches!(
            last.to_ascii_lowercase().as_str(),
            "is" | "are" | "was" | "were" | "does" | "did" | "plus" | "minus" | "times"
        )
}

/// Map the service's covered PCM samples back to the coordinator's actual
/// microphone read stamps. No wall-clock extrapolation. Discard carried or
/// malformed audio and long lines. Normal provider input is one 10 ms block.
pub(super) struct Capture {
    vote: Arc<AtomicU64>,
    ends: Vec<u64>,
    told: Option<u64>,
    valid: bool,
}

impl Capture {
    pub(super) fn new(vote: Arc<AtomicU64>) -> Self {
        Self {
            vote,
            ends: Vec::new(),
            told: None,
            valid: true,
        }
    }

    pub(super) fn block(
        &mut self,
        fresh: bool,
        samples: usize,
        read_us: u64,
    ) -> Option<Option<u64>> {
        self.valid &= fresh
            && samples == lamp_audio::CAPTURE_SAMPLES
            && read_us > 0
            && self.ends.len() < 800
            && self.ends.last().is_none_or(|last| *last < read_us);
        let through = if self.valid {
            self.ends.push(read_us);
            let samples = self.vote.load(Ordering::Acquire);
            let block = usize::try_from(samples).ok()? / lamp_audio::CAPTURE_SAMPLES;
            block
                .checked_sub(1)
                .and_then(|index| self.ends.get(index))
                .copied()
        } else {
            None
        };
        if self.told == through {
            return None;
        }
        self.told = through;
        Some(through)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_final_question_needs_the_opening_call_and_complete_words() {
        for text in [
            "Hey Lamp, what is two plus two?",
            "Hi Lamp, what is five times six?",
            "Hey Lamp what is five times six?",
            "Hello Lamp, which animal says moo?",
            "Lamp, is anyone else here?",
        ] {
            assert!(whole(text), "{text}");
        }
        for text in [
            "What is two plus two?",
            "Hey Lamp?",
            "Hey Lamp. What time is it?",
            "Hey Lamp, what is?",
            "Hey Lamp, how long have I been here",
            "Hey Lamp, what is the?",
            "Hey Lamp, could you remind me?",
            "Hey Lamp, what is six plus?",
            "He said Lamp, what should I do?",
            "Hey Lamp, what time is it? And?",
            "Lamp, turn off the lights?",
        ] {
            assert!(!whole(text), "{text}");
        }
    }

    #[test]
    fn called_question_wording_only_extends_the_address_and_question_shape() {
        for line in [
            "Um, hey Lamp, what time is it?",
            "Okay, hey Lamp, what’s on my calendar?",
            "Hey Lamp, what's two plus two?",
            "Uh, hi Lamp, how far is the moon?",
        ] {
            assert!(!whole_with_wording(line, false), "{line}");
            assert!(whole_with_wording(line, true), "{line}");
        }
        for line in [
            "Um, hey Anna, what's on my calendar?",
            "Um, what's on my calendar?",
            "She said, hey Lamp, what's on my calendar?",
            "Um, hey Lamp. What time is it?",
            "Okay, hey Lamp, what's the?",
            "Hey Lamp, what's new?",
            "Okay, hey Lamp, what's two plus?",
            "Um, hey Lamp, what's on my calendar",
            "Okay, hey Lamp, what's on my calendar, and tomorrow?",
        ] {
            assert!(!whole_with_wording(line, true), "{line}");
        }
        for line in
            include_str!("../../../../docs/verification/called-question-endpoint/room-talk.txt")
                .lines()
        {
            assert!(!whole_with_wording(line, true), "{line}");
        }
    }

    #[test]
    fn coverage_uses_whole_observed_blocks_and_carried_audio_revokes_it() {
        let vote = Arc::new(AtomicU64::new(319));
        let mut capture = Capture::new(vote.clone());
        assert_eq!(capture.block(true, 160, 51), Some(Some(51)));
        assert_eq!(capture.block(true, 160, 76), None);
        vote.store(320, Ordering::Release);
        assert_eq!(capture.block(true, 160, 98), Some(Some(76)));
        assert_eq!(capture.block(false, 160, 115), Some(None));
        assert_eq!(capture.block(true, 160, 124), None);
    }
}

#[cfg(test)]
#[test]
fn called_question_rejects_all_eval_room_dialogue_and_monologue_finals() {
    let room = include_str!("../../../../docs/verification/called-question-endpoint/room-talk.txt");
    assert_eq!(room.lines().count(), 43);
    for line in room.lines() {
        assert!(!whole(line), "{line}");
    }
}
