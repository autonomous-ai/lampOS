//! What the lamp says of its agent switch (`docs/tasks.md`, "The agent
//! switch"): only the task news for work the switch ended, in a
//! conversation or not, as any task news.
//!
//! The lamp runs one agent, its default (OpenClaw or Hermes). When the
//! default changes, lamp-tasks ends the old agent's work, told as a
//! stopped task with lamp-tasks' `direct::SWITCHED` as its last words,
//! and the voice says it as the lamp's exact line ([`ended_note`]). The
//! switch itself is said by no line: "Switching to X." and "X is ready."
//! (#8660) are gone, the owner's call on #9210: an app switch is shown in
//! the app only, from `update.status`'s `engines.gateway`.
use crate::language::Language;

/// The task news for work the switch ended (lamp-tasks' `direct::SWITCHED`
/// as its last words), in English, then Vietnamese, Japanese, Chinese,
/// Korean, French, Danish and Spanish ([`column`]'s order).
const ENDED_LINE: (&str, [&str; 7]) = (
    crate::skill_words::SWITCHED_LINE,
    [
        "Việc đó đã dừng vì mình chuyển sang agent khác. Bạn hỏi lại mình nhé.",
        "エージェントを切り替えたので、それは止まったよ。もう一度聞いてね。",
        "因为我切换到了另一个智能体，那件事停下了。请再问我一次。",
        "다른 에이전트로 바꿔서 그 일은 멈췄어요. 다시 물어봐 주세요.",
        "Ça s'est arrêté parce que je suis passé à un autre agent. Redemande-moi, s'il te plaît.",
        "Det stoppede, fordi jeg skiftede til en anden agent. Spørg mig igen.",
        "Eso se detuvo porque cambié a otro agente. Pregúntame de nuevo.",
    ],
);

/// The task news for work the switch ended, in `language`, English for
/// none, as a written turn the route says as written
/// (`onboarding::said_as_is`). The lamp's own fixed line, never worded by
/// the chat model: given the line inside a prompt, the model answered a
/// sound heard just before with its own small talk and the person never
/// heard it (lamp, Hermes to OpenClaw).
pub fn ended_note(language: Option<Language>) -> Option<String> {
    let (english, words) = ENDED_LINE;
    crate::onboarding::said_as_is(language.map_or(english, |language| words[column(language)]))
}

/// The language's place in [`ENDED_LINE`]'s words.
fn column(language: Language) -> usize {
    match language {
        Language::Vietnamese => 0,
        Language::Japanese => 1,
        Language::Chinese => 2,
        Language::Korean => 3,
        Language::French => 4,
        Language::Danish => 5,
        Language::Spanish => 6,
    }
}

#[cfg(test)]
mod tests;
