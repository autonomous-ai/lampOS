//! Detect a request that only asks to keep something so the lamp can
//! explain a refusal when it cannot identify the speaker (#7877).

/// Words that ask nothing alone: thanks, a greeting, the name.
const FILLER: &[&str] = &[
    "thanks", "thank", "you", "please", "okay", "ok", "cheers", "lamp", "hey", "hi", "hello",
    "great", "cool", "so", "oh", "much", "very", "alright", "right",
];

/// What ends a clause inside a sentence: past the keep, any words after
/// one but thanks, a greeting or the name are a second clause, whatever
/// they are ("…, and I'd love a joke", "…, so what's the weather like"),
/// and go to round 2 (the Reviewer-lead's P2 on #5594). A spaced dash
/// (" - ") counts too; a dash inside a word does not.
const CLAUSE_ENDS: &[char] = &[
    ',', ':', '\u{2013}', '\u{2014}', '\u{FF0C}', '\u{3001}', '\u{FF1A}',
];

/// After a joining word, the start of a further ask ("…, and what's the
/// weather", "…, then set a timer") or of a new clause ("… and I'd love a
/// joke", "… and let me know the weather").
const JOINING: &[&str] = &["and", "also", "then", "plus", "but", "so", "or"];
/// Words that start a new clause after a joining word with no comma.
const NEW_CLAUSE: &[&str] = &[
    "i", "i'd", "i'm", "i'll", "i've", "you", "you'd", "you're", "we", "we'd", "we're", "we'll",
    "let", "let's", "please", "it's", "there's", "that's", "is", "are", "do", "does", "don't",
    "say", "sing", "help", "send", "call", "add", "ask", "need", "want", "go", "get",
];
const ASKING: &[&str] = &[
    "what", "what's", "whats", "how", "how's", "when", "where", "who", "who's", "why", "which",
    "can", "could", "will", "would", "tell", "set", "turn", "make", "play", "remind", "show",
    "look", "check", "find", "give", "read", "start", "stop", "search", "dim", "brighten",
];

/// Words that ask a question wherever they stand in the line, heard with
/// or without a "?" (speech to text often drops it): English and
/// Vietnamese, accents kept as heard (Thirteen's P3 on #5565: "… in the
/// drawer where are they" is a question made only of common words).
const QUESTION_WORDS: &[&str] = &[
    "what", "what's", "whats", "where", "where's", "wheres", "when", "when's", "whens", "who",
    "who's", "whos", "whom", "whose", "why", "how", "how's", "hows", "which", "gì", "đâu", "nào",
    "sao", "ai", "mấy", "hả", "nhỉ",
];
/// A question's opening shape: one of these followed by one of
/// [`ASKED_OF`] ("… do you", "… is it", "… can you").
const QUESTION_OPENS: &[&str] = &[
    "do", "does", "did", "can", "could", "will", "would", "should", "is", "are", "was", "were",
    "am",
];
const ASKED_OF: &[&str] = &["you", "i", "we", "they", "he", "she", "it", "there"];
/// Vietnamese words that ask how long or how much after "bao" ("bao giờ",
/// "bao nhiêu", "bao lâu").
const BAO_ASKS: &[&str] = &["giờ", "nhiêu", "lâu"];
/// Vietnamese particles that ask a yes or no when they end a sentence
/// ("… phải không", "… chưa"); inside one they say "not" or "not yet".
const ASKS_AT_THE_END: &[&str] = &["không", "chưa"];

/// Whether `said` asks a question anywhere in it, with or without a "?":
/// a question word ([`QUESTION_WORDS`], "bao giờ"), a question's opening
/// shape ("do you", "is it"), or a Vietnamese "không" or "chưa" ending a
/// sentence. Leans to "yes": a keep sent to round 2 only costs the round.
pub fn asks_a_question(said: &str) -> bool {
    let words = crate::known_faces::lower_words(said);
    let asks = words
        .iter()
        .any(|word| QUESTION_WORDS.contains(&word.as_str()))
        || words.windows(2).any(|pair| {
            (QUESTION_OPENS.contains(&pair[0].as_str()) && ASKED_OF.contains(&pair[1].as_str()))
                || (pair[0] == "bao" && BAO_ASKS.contains(&pair[1].as_str()))
        });
    asks || said
        .split([
            '.', '!', ';', ',', '\u{3002}', '\u{FF01}', '\u{FF1B}', '\u{FF0C}',
        ])
        .filter_map(|sentence| crate::known_faces::lower_words(sentence).pop())
        .any(|last| ASKS_AT_THE_END.contains(&last.as_str()))
}

/// Whether `said` asks only to keep something: at least one sentence is a
/// plain ask to keep, each other sentence holds only thanks, a greeting or
/// the name, none is a question, no clause after the keep's own holds more
/// than those ([`CLAUSE_ENDS`]), and no joining word starts a further ask
/// or a new clause. Leans to "no": a dropped answer is the bad failure; a
/// keep sent to round 2 only costs the round.
pub fn only_keeps(said: &str) -> bool {
    let said = said.replace('\u{2019}', "'").replace(" - ", ", ");
    if said.contains(['?', '\u{FF1F}'])
        || asks_a_question(&said)
        || !crate::remember::asked::asks_to_keep(&said)
    {
        return false;
    }
    let filler = |words: &[String]| words.iter().all(|word| FILLER.contains(&word.as_str()));
    for sentence in said.split_inclusive(['.', '!', ';', '\u{3002}', '\u{FF01}', '\u{FF1B}']) {
        if filler(&crate::known_faces::lower_words(sentence)) {
            continue;
        }
        if !crate::remember::asked::asks_to_keep(sentence) {
            return false;
        }
        // One clause is the keep; every other is thanks, a greeting or the
        // name ("Hey lamp, remember…", "…, thanks").
        let mut kept = false;
        for clause in sentence.split(CLAUSE_ENDS) {
            let words = crate::known_faces::lower_words(clause);
            if filler(&words) {
                continue;
            }
            if kept || !crate::remember::asked::asks_to_keep(clause) {
                return false;
            }
            kept = true;
            if words.windows(2).any(|pair| {
                JOINING.contains(&pair[0].as_str())
                    && (ASKING.contains(&pair[1].as_str())
                        || NEW_CLAUSE.contains(&pair[1].as_str()))
            }) {
                return false;
            }
        }
    }
    true
}

/// Whether `said` asks only to keep, for a keep refused with nobody known
/// (#7877, `needs_face::REFUSED_LINE`): [`only_keeps`], or the same with
/// the keep's own details after it in clauses of their own ("… at level
/// B2, spot 4T") and a short address before it that isn't the lamp's
/// usual name ("Lynn, remember that …", the name as heard). Since nothing
/// of the line is kept, a detail clause loses nothing; a question or a
/// further ask anywhere still says no.
pub fn only_keeps_refused(said: &str) -> bool {
    if only_keeps(said) {
        return true;
    }
    let said = said.replace('\u{2019}', "'").replace(" - ", ", ");
    if said.contains(['?', '\u{FF1F}']) || asks_a_question(&said) {
        return false;
    }
    let filler = |words: &[String]| words.iter().all(|word| FILLER.contains(&word.as_str()));
    let mut any = false;
    for sentence in said.split_inclusive(['.', '!', ';', '\u{3002}', '\u{FF01}', '\u{FF1B}']) {
        if filler(&crate::known_faces::lower_words(sentence)) {
            continue;
        }
        let mut kept = false;
        for clause in sentence.split(CLAUSE_ENDS) {
            let words = crate::known_faces::lower_words(clause);
            if filler(&words) {
                continue;
            }
            if words.windows(2).any(|pair| {
                JOINING.contains(&pair[0].as_str())
                    && (ASKING.contains(&pair[1].as_str())
                        || NEW_CLAUSE.contains(&pair[1].as_str()))
            }) {
                return false;
            }
            if !kept {
                if crate::remember::asked::asks_to_keep(clause) {
                    kept = true;
                } else if words.len() > 2 {
                    // Words before the keep that are no address.
                    return false;
                }
            } else if words.first().is_some_and(|word| {
                ASKING.contains(&word.as_str())
                    || NEW_CLAUSE.contains(&word.as_str())
                    || JOINING.contains(&word.as_str())
            }) {
                // A clause after the keep that asks or starts anew.
                return false;
            }
        }
        // A sentence of an address alone ("Hey, Liz."), before the keep's:
        // its every clause filler or a short address, or it said no above.
        if !kept && !any {
            continue;
        }
        if !kept {
            return false;
        }
        any = true;
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_ask_to_keep_is_only_a_keep() {
        for said in [
            "Remember that my dentist is on Tuesday.",
            "Lamp, remember that I take my coffee black.",
            "Hey lamp. Remember my sister's name is Mai. Thanks!",
            "Please remember that the spare key is under the blue pot.",
            "Don't forget that I have yoga at six and dinner at eight.",
            // The latency win stays for a plain keep with "and" inside it.
            "Remember that I like tea and coffee",
            "Remember my locker code is 441",
            "Hey lamp, remember that I like tea. Thanks, lamp!",
        ] {
            assert!(only_keeps(said), "{said}");
        }
    }

    #[test]
    fn a_line_with_more_in_it_is_not_only_a_keep() {
        for said in [
            "Remember that my dentist is on Tuesday. What's the weather?",
            "Remember that my dentist is on Tuesday, and set a timer for five minutes.",
            "Remember that I like tea. Tell me a joke.",
            "Can you remember what I said about the dentist?",
            "Remember that I like tea, and what time is it",
            "My dentist is on Tuesday.",
            "Don't remember that.",
            "Remember that I like tea, but never mind.",
            // The Reviewer-lead's P2 on #5594: any clause after the keep,
            // whatever its words, goes to round 2.
            "Remember that I like tea, and I'd love a joke.",
            "Remember that I like tea, so what's the weather like",
            "Remember that I like tea, and let me know the weather.",
            "Remember that I like tea and I'd love a joke.",
            "Remember that I like tea - and a joke please",
            "Remember that I like tea; also the news.",
        ] {
            assert!(!only_keeps(said), "{said}");
        }
    }
}
