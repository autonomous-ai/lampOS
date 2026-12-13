//! Shared wording checks for questions, requests and the lamp's last reply.

/// Words a question begins with, or a helping verb that makes one: Gemini's
/// transcript often drops the `?` ("and what about tomorrow"). With their
/// contractions, which are one word here ("what's", and "whats" as Gemini
/// may write it).
const QUESTION_WORDS: [&str; 34] = [
    "what", "how", "when", "where", "why", "who", "whom", "whose", "which", "can", "could",
    "would", "will", "shall", "should", "is", "are", "do", "does", "did", "may", "might", "what's",
    "how's", "where's", "who's", "when's", "why's", "whats", "hows", "wheres", "whos", "isn't",
    "aren't",
];

/// Words that tell someone to do something, said first: "Remember that my
/// favourite colour is green." asks the lamp to keep it.
const DOING_WORDS: [&str; 49] = [
    "remember", "note", "forget", "keep", "let", "tell", "make", "set", "play", "turn", "remind",
    "check", "show", "start", "stop", "give", "read", "say", "find", "write", "ask", "put", "help",
    "sing", "dim", "brighten", "open", "close", "call", "send", "add", "change", "go", "come",
    "look", "listen", "wait", "hold", "repeat", "explain", "count", "spell", "switch", "cancel",
    "shut", "let's", "lets", "don't", "dont",
];

/// Words that come before the first that counts: "And what about…",
/// "Okay, now tell me…", "Yes, and we should…".
const LEADING: [&str; 17] = [
    "and", "so", "but", "then", "okay", "ok", "oh", "well", "now", "please", "hey", "hmm", "um",
    "yes", "yeah", "no", "right",
];

/// Helping verbs a question of the lamp's begins with, followed by a person
/// ("Shall I start it", "Would you like another"): not "Will do." or
/// "Should be sunny tomorrow."
const LAMP_ASKS_WITH: [&str; 13] = [
    "shall", "should", "would", "will", "do", "does", "did", "can", "could", "is", "are", "may",
    "might",
];
const PEOPLE: [&str; 11] = [
    "i", "you", "we", "it", "that", "this", "he", "she", "they", "me", "there",
];
/// Words a question of the lamp's begins with when a helping verb follows
/// within four words ("Which one would you like", "What kind of music do
/// you like"), "is" or "are" within two: not "What a lovely poem.", "How
/// nice." or "How nice it is to see you."
const LAMP_ASKS_WH: [&str; 8] = [
    "what", "which", "when", "where", "how", "who", "whom", "whose",
];

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase().replace('\u{2019}', "'"))
}

/// A sentence's words past its leading ones.
fn past_leading(sentence: &str) -> impl Iterator<Item = String> + '_ {
    words(sentence).skip_while(|word| LEADING.contains(&word.as_str()))
}

/// Whether one sentence or clause asks or tells whoever hears it something:
/// it ends in a `?`, says "you" or "please", or past its leading words
/// begins as a question or with a word that tells them to do something.
/// "Your", "thanks" and the lamp's name alone ask nothing
/// here, so a remark about the lamp ("I love your lamp") is not a request
/// (#4175, Fourth's P2 on #4201: "Turn off the lamp.", "Can you dim the
/// lamp?").
pub fn asks_in(clause: &str) -> bool {
    clause.trim_end().ends_with('?')
        || words(clause).any(|word| word == "you" || word == "please")
        || past_leading(clause).next().is_some_and(|first| {
            QUESTION_WORDS.contains(&first.as_str()) || DOING_WORDS.contains(&first.as_str())
        })
}

/// Whether a line is a question, or names the lamp: a `?`, a sentence that
/// begins with a question word or a helping verb (after one "and", "so",
/// "but" or "then" at most: "And how long would that take by train" with no
/// `?`), or the lamp's name. Words like "you", "please",
/// "thanks" or a word that tells someone to do something make no question
/// here (the reviewer and the first builder on #1636: "Thanks, I'll take the
/// car.", said to another person, asks nothing of the lamp).
pub fn questions(heard: &str) -> bool {
    const ONE_BEFORE: [&str; 4] = ["and", "so", "but", "then"];
    heard.contains('?')
        || words(heard).any(|word| word == "lamp")
        || heard.split(['.', '!', ';']).any(|sentence| {
            let mut sentence = words(sentence);
            match sentence.next() {
                Some(first) if ONE_BEFORE.contains(&first.as_str()) => sentence
                    .next()
                    .is_some_and(|second| QUESTION_WORDS.contains(&second.as_str())),
                Some(first) => QUESTION_WORDS.contains(&first.as_str()),
                None => false,
            }
        })
}

#[cfg(test)]
mod question_tests {
    /// The reviewer on #1636: a question, not a line with "you" or a word
    /// that tells someone to do something.
    #[test]
    fn a_question_is_a_question_mark_or_a_question_word_first() {
        for question in [
            "What about a name for a black kitten then?",
            "And how long would that take by train?",
            "and what about tomorrow",
            "so which one is cheaper",
            "Lamp, the black kitten",
            "Do you like that name?",
        ] {
            assert!(super::questions(question), "{question}");
        }
        for statement in [
            "Yes, and you should bring yours too.",
            "Okay, let's leave a bit early then.",
            "Thanks, I'll take the car.",
            "Yes, and we should leave a bit early.",
            "But the client wants to meet in person.",
            "Remember that my favourite colour is green.",
            "Okay, so what now",
        ] {
            assert!(!super::questions(statement), "{statement}");
        }
    }
}

/// Whether the lamp's words, as the end of them was last heard, asked a
/// question: a `?` anywhere in that end ("Shall I start it? It takes about
/// a minute."), or its last sentence asks without one: a helping verb and a
/// person ("Shall I start it", "Is there anything else"), a question word
/// with a helping verb within four words after it ("Which one would you
/// like"), "how about", "or would", "Want me to…", or "let me know".
pub fn lamp_asked(said_last: &str) -> bool {
    if said_last.contains('?') {
        return true;
    }
    let said = said_last.trim_end().trim_end_matches(['.', '!', ' ']);
    let Some(last) = said.rsplit(['.', '!']).next() else {
        return false;
    };
    let opening: Vec<String> = past_leading(last).take(5).collect();
    let asks_with = match opening.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["want", "me" | "to", ..] | ["how", "about", ..] => true,
        [helper, person, ..] if LAMP_ASKS_WITH.contains(&helper) && PEOPLE.contains(&person) => {
            true
        }
        // "is" and "are" only right after it ("What time is it"), not "How
        // nice it is to see you".
        [wh, ref after @ ..] if LAMP_ASKS_WH.contains(&wh) => {
            after.iter().enumerate().any(|(at, word)| {
                LAMP_ASKS_WITH.contains(word) && (at < 2 || !matches!(*word, "is" | "are"))
            })
        }
        _ => false,
    };
    let lower = last.to_lowercase();
    asks_with || lower.contains("let me know") || lower.contains("or would")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lamp's question known by the end of its line, with or without
    /// its `?`, and in the shapes the reviewer on #1499 found missed.
    #[test]
    fn the_lamps_question_is_known_by_how_it_ends() {
        for asked in [
            "I can ask Claude Code to write a poem about the rain. Shall I start it?",
            "I can ask Claude Code to write a poem about the rain. Shall I start it",
            "Shall I start it.",
            "Do you want another one",
            "Here it is. Would you like a second verse?  ",
            "Shall I start it? It takes about a minute.",
            "Would you like a second verse? Just say the word.",
            "Let me know if you want me to start it.",
            "Want me to start it",
            // The lamp's own questions without their `?` (the reviewer's
            // second probe on #1499).
            "Which one would you like",
            "What would you like to hear",
            "When should I remind you",
            "What time should I set it for",
            "How about a song",
            "Is there anything else",
            "Tea, or would you like coffee",
            "What kind of music do you like",
        ] {
            assert!(lamp_asked(asked), "{asked}");
        }
        for told in [
            "There you go, turned it down for you.",
            "It will be sunny tomorrow",
            "Will do.",
            "What a lovely poem.",
            "How nice.",
            "Should be sunny tomorrow.",
            "How nice it is to see you.",
            // Known misses (Thirteen on #1533): "is" or "are" said third or
            // later as the only helping verb, the price of keeping "How nice
            // it is to see you" out. They matter only without the `?`.
            "Which of these is better",
            "What kind of tea is it",
            "Where in the house is it",
            "",
        ] {
            assert!(!lamp_asked(told), "{told}");
        }
    }
}
