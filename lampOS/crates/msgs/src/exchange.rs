//! A turn's exchange with the second voice's model (`voice/exchange`,
//! #9211).
//!
//! V1's Flow Monitor showed each turn in → out: the message sent to the
//! model, its reply, each tool call with its arguments, and the stages'
//! times. This is that, for the second route: one message a request the
//! model answered or failed on, once the turn ends. On the bus it never
//! carries words ([`VoiceExchange::without_words`]): the tools' names, the
//! request's number and the stages' times only. Its words (what was sent,
//! the reply, a call's arguments and result) go only to lamp-peek's own
//! words socket, only while its monitor flag is there, and only for a turn
//! the lamp answered (`lamp_ipc::monitor`).
use crate::{DECISION_MOST_TOOL_BYTES, Invalid, cut_whole_chars};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

/// The most bytes of one piece of words on `voice/exchange`, cut on a whole
/// character.
pub const EXCHANGE_MOST_BYTES: usize = 2_048;
/// The most tool calls one exchange lists; later ones are left out.
pub const EXCHANGE_MOST_CALLS: usize = 16;

/// Words on `voice/exchange`: at most [`EXCHANGE_MOST_BYTES`], cut on a
/// whole character; `cut` says they were.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeWords {
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

impl ExchangeWords {
    /// `text`, cut to [`EXCHANGE_MOST_BYTES`] on a whole character.
    pub fn of(text: &str) -> Self {
        let kept = cut_whole_chars(text, EXCHANGE_MOST_BYTES);
        Self {
            text: kept.to_owned(),
            cut: kept.len() < text.len(),
        }
    }
}

/// One tool the model called in the turn, in the order called: its name
/// always; its arguments and result only with words on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeCall {
    /// At most [`DECISION_MOST_TOOL_BYTES`] lowercase letters, digits or `_`.
    pub name: String,
    /// The arguments as the model sent them (JSON text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<ExchangeWords>,
    /// What the call gave back to the model; absent when none was given
    /// back in the turn (a hand-over that ended it, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<ExchangeWords>,
}

/// A request's exchange with the second voice's model (`voice/exchange`,
/// #9211), once its turn ends: the tools it called and the stages' times
/// (the session's `answer_stages`). The words sent, the reply and each
/// call's arguments and result are filled only in the copy handed to
/// lamp-peek's words socket (`lamp_ipc::monitor`), never on the bus. Only a
/// turn the lamp answered or that failed on its way has one; a line held
/// back has none, so its words never go anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceExchange {
    /// The turn's request, as `voice/heard` and `voice/decision` number it.
    pub request: u64,
    /// At most [`EXCHANGE_MOST_CALLS`], in the order called.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<ExchangeCall>,
    /// The stages, in ms from the line's end (a written request's start),
    /// as the session's `answer_stages` has them: speech to text's words, a
    /// wait cue begun, the chat's first piece, the answer's first audio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_first_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_answer_audio_ms: Option<u64>,
    /// The person's line as it was sent to the model (round 1's last user
    /// message), words on only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<ExchangeWords>,
    /// The model's whole reply, words on only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<ExchangeWords>,
}

impl VoiceExchange {
    pub const TYPE: &str = "lamp_msgs/VoiceExchange";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/exchange";

    /// One a turn, as it ends: no period, nothing kept on the bus.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// The same exchange with no words: names, numbers and times only.
    pub fn without_words(mut self) -> Self {
        self.sent = None;
        self.reply = None;
        for call in &mut self.calls {
            call.args = None;
            call.result = None;
        }
        self
    }

    pub fn check(&self) -> Result<(), Invalid> {
        let named = |name: &str| {
            !name.is_empty()
                && name.len() <= DECISION_MOST_TOOL_BYTES
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        };
        if self.calls.len() > EXCHANGE_MOST_CALLS
            || !self.calls.iter().all(|call| named(&call.name))
        {
            return Err(Invalid(format!(
                "at most {EXCHANGE_MOST_CALLS} calls, each named by 1..{DECISION_MOST_TOOL_BYTES} lowercase letters, digits or _"
            )));
        }
        let words = self
            .calls
            .iter()
            .flat_map(|call| [&call.args, &call.result])
            .chain([&self.sent, &self.reply])
            .flatten();
        if words
            .into_iter()
            .any(|words| words.text.len() > EXCHANGE_MOST_BYTES)
        {
            return Err(Invalid(format!(
                "words on voice/exchange are at most {EXCHANGE_MOST_BYTES} bytes each"
            )));
        }
        Ok(())
    }
}
