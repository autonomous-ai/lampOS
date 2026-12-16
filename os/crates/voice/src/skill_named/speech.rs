//! A second chance for a whole declared ask. Names and shared asks are checked exactly first.

/// Remove only a leading address or courtesy, never words from the request itself.
pub(super) fn after_greeting(mut words: &[String]) -> &[String] {
    if crate::call_name::robot().is_some() {
        while let [word, rest @ ..] = words {
            if !matches!(word.as_str(), "hello" | "okay" | "ok" | "please") {
                break;
            }
            words = rest;
        }
        return words;
    }
    loop {
        match words {
            [a, lamp, rest @ ..]
                if matches!(a.as_str(), "hey" | "hi" | "hello" | "a") && lamp == "lamp" =>
            {
                words = rest
            }
            [word, rest @ ..]
                if matches!(word.as_str(), "hello" | "okay" | "ok" | "please" | "lamp") =>
            {
                words = rest
            }
            _ => return words,
        }
    }
}

/// All matching phrases must identify the same function. Two similar asks cannot win by file order.
pub(super) fn unique<'a>(
    heard: &[String],
    phrases: &'a [(Vec<String>, String)],
) -> Option<&'a str> {
    let mut found: Option<&str> = None;
    for (ask, function) in phrases {
        if matches_ask(heard, ask) {
            if found.is_some_and(|other| other != function) {
                return None;
            }
            found = Some(function);
        }
    }
    found
}

fn matches_ask(heard: &[String], ask: &[String]) -> bool {
    if ask.len() < 2 {
        return false;
    }
    if heard.len() == ask.len() {
        return aligned(heard.iter(), ask);
    }
    // One unaccented inserted syllable inside the request, as in "play in my evening".
    heard.len() == ask.len() + 1
        && (1..heard.len() - 1).any(|i| {
            matches!(heard[i].as_str(), "in" | "um" | "uh")
                && aligned(heard[..i].iter().chain(&heard[i + 1..]), ask)
        })
}

fn aligned<'a>(heard: impl Iterator<Item = &'a String>, ask: &[String]) -> bool {
    let mut anchor = false;
    for (at, (said, wanted)) in heard.zip(ask).enumerate() {
        // Only the opening word may be mistranscribed. The rest identifies the target:
        // "visit Joann" must never start "visit Joanne", even when a date follows the name.
        if at == 0 && said != wanted {
            if !near_word(said, wanted) {
                return false;
            }
            continue;
        }
        if said != wanted {
            return false;
        }
        // An article, pronoun or courtesy alone cannot identify a skill.
        anchor |= wanted.chars().count() >= 4
            && !matches!(
                wanted.as_str(),
                "please"
                    | "your"
                    | "some"
                    | "with"
                    | "this"
                    | "that"
                    | "what"
                    | "have"
                    | "would"
                    | "could"
            );
    }
    anchor
}

fn near_word(said: &str, wanted: &str) -> bool {
    // Keep short words literal ("my", "by", "on", "off"). One spelling edit, optionally
    // after ASR joins an English "-ing" syllable to the verb ("playing" -> "play" / "plan").
    let close = |word: &str| {
        (4..=64).contains(&word.chars().count())
            && (4..=64).contains(&wanted.chars().count())
            && word.chars().next() == wanted.chars().next()
            && (word == wanted || crate::known_faces::one_letter_apart(word, wanted))
    };
    close(said) || said.strip_suffix("ing").is_some_and(close)
}
