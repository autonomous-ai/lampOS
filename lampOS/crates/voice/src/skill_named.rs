//! Validate proposed skill phrases and identify skills in actual tool calls.
//! A transcript never selects or executes a skill here.
use crate::known_faces::lower_words;
use serde_json::Value;
/// The removed switch of the speech hints and whole-line near matching of
/// declared asks (always on since 11 Dec), kept as the name the
/// coordinator passes on.
pub const SPEECH_ENVIRONMENT: &str = "LAMP_SKILL_ASK_SPEECH";

/// Always on: the switch was removed (it was on unless set `off`). Kept for
/// the second route's key terms.
pub(crate) fn speech_on() -> bool {
    true
}

// A skill name must not shadow a built-in request. No tool is selected here.
const RESERVED: &[&[&str]] = &[
    &["remind", "me"],
    &["set", "a", "timer"],
    &["set", "a", "reminder"],
    &["set", "an", "alarm"],
    &["start", "a", "timer"],
    &["timer", "for"],
    &["wake", "me"],
    &["what", "reminders", "do", "i", "have"],
    &["what", "reminders", "i", "have"],
    &["what", "reminders", "have", "i", "got"],
    &["do", "i", "have", "any", "reminders"],
    &["have", "i", "got", "any", "reminders"],
    &["are", "there", "any", "reminders"],
    &["what", "are", "my", "reminders"],
    &["what're", "my", "reminders"],
    &["list", "my", "reminders"],
    &["read", "my", "reminders"],
    &["tell", "me", "my", "reminders"],
    &["reading", "light"],
    &["focus", "light"],
    &["relax", "light"],
    &["relaxing", "light"],
    &["movie", "light"],
    &["night", "light"],
    &["light", "show"],
    &["party", "lights"],
    &["who", "made", "you"],
    &["who", "makes", "you"],
    &["who", "built", "you"],
    &["who", "created", "you"],
    &["what", "company", "made", "you"],
    &["which", "company", "made", "you"],
    &["where", "can", "i", "buy", "you"],
    &["where", "can", "i", "get", "you"],
    &["where", "do", "i", "buy", "you"],
    &["where", "can", "i", "buy", "one"],
    &["where", "can", "i", "buy", "a", "lamp", "like", "you"],
    &["how", "much", "do", "you", "cost"],
    &["how", "much", "are", "you"],
    &["what", "do", "you", "cost"],
    &["what", "is", "your", "price"],
    &["what's", "your", "price"],
    &["whats", "your", "price"],
    &["ai", "làm", "ra", "bạn"],
    &["ai", "tạo", "ra", "bạn"],
    &["ai", "đã", "làm", "ra", "bạn"],
    &["ai", "đã", "tạo", "ra", "bạn"],
    &["ai", "sản", "xuất", "ra", "bạn"],
    &["công", "ty", "nào", "làm", "ra", "bạn"],
    &["công", "ty", "nào", "tạo", "ra", "bạn"],
    &["công", "ty", "nào", "sản", "xuất", "ra", "bạn"],
    &["hãng", "nào", "làm", "ra", "bạn"],
    &["mua", "bạn", "ở", "đâu"],
    &["có", "thể", "mua", "bạn", "ở", "đâu"],
    &["tôi", "có", "thể", "mua", "bạn", "ở", "đâu"],
    &["mình", "có", "thể", "mua", "bạn", "ở", "đâu"],
    &["tôi", "mua", "bạn", "ở", "đâu"],
    &["mình", "mua", "bạn", "ở", "đâu"],
    &["bạn", "giá", "bao", "nhiêu", "tiền"],
    &["bạn", "giá", "bao", "nhiêu"],
    &["bạn", "bao", "nhiêu", "tiền"],
    &["giá", "của", "bạn", "là", "bao", "nhiêu"],
    &["giá", "bạn", "bao", "nhiêu"],
];
const AROUND: &[&[&str]] = &[
    &["hey"],
    &["hi"],
    &["hello"],
    &["ok"],
    &["okay"],
    &["lamp"],
    &["so"],
    &["oh"],
    &["wait"],
    &["please"],
    &["now"],
    &["thanks"],
    &["thank", "you"],
    &["a"],
    &["an"],
    &["the"],
    &["my"],
    &["some"],
];
const REQUESTS: &[&[&str]] = &[
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["give", "me"],
    &["give", "us"],
    &["show", "me"],
    &["show", "us"],
    &["set"],
    &["put", "on"],
    &["turn", "on"],
    &["switch", "on"],
    &["do"],
    &["start"],
    &["play"],
    &["make", "it"],
    &["let's"],
    &["lets"],
    &["i'd", "like"],
    &["id", "like"],
    &["i", "would", "like"],
    &["i", "want"],
    &["i", "need"],
];
fn phrase_at(words: &[String], at: usize, phrases: &[&[&str]]) -> Option<usize> {
    phrases
        .iter()
        .find(|phrase| {
            phrase
                .iter()
                .enumerate()
                .all(|(next, word)| words.get(at + next).is_some_and(|said| said == word))
        })
        .map(|phrase| phrase.len())
}

/// Fillers a spoken line may hold anywhere around a skill's name or ask,
/// as the words `AROUND` it are: "um, daily brief now" (the lead's live
/// test, 19 Nov). Sounds, never words with a meaning of their own, so no
/// yes or no is read from them.
pub const FILLERS: &[&str] = &["um", "umm", "uh", "uhm", "er", "erm", "hmm"];

/// Words a line that names a skill may hold anywhere besides those
/// `AROUND` it: what asks to run a skill, and the skill itself ("run the
/// photo booth skill", "use your photo booth", "photo booth for me").
pub const RUNS: &[&[&str]] = &[
    &["run"],
    &["use"],
    &["open"],
    &["launch"],
    &["try"],
    &["skill"],
    &["your"],
    &["for", "me"],
    &["for", "us"],
];

/// A function's name as it is matched: number words as digits, and no
/// `_` or `-` between its words.
fn loose(name: &str) -> String {
    crate::made_skill::name_digits(&name.replace('_', "-")).replace('-', "")
}
fn loose_ask(ask: &str) -> String {
    loose(&lower_words(ask).join("-"))
}

/// Words that, anywhere in an ask, make it a no or a refusal: what is said
/// to refuse is the model's, never a skill's run.
pub(crate) const NEGATIONS: &[&str] = &[
    "no",
    "not",
    "never",
    "none",
    "nothing",
    "nobody",
    "neither",
    "nor",
    "without",
    "nope",
    "nah",
    "don't",
    "dont",
    "doesn't",
    "doesnt",
    "didn't",
    "didnt",
    "can't",
    "cant",
    "cannot",
    "won't",
    "wont",
    "isn't",
    "isnt",
    "aren't",
    "arent",
    "wasn't",
    "wasnt",
    "shouldn't",
    "wouldn't",
    "couldn't",
];

/// Words that, anywhere in an ask, make it a question (as
/// `tools::skill_asked` leaves "what", "who" and the rest to the model).
const QUESTION_WORDS: &[&str] = &[
    "what", "what's", "whats", "who", "who's", "whos", "whom", "whose", "why", "how", "how's",
    "hows", "where", "where's", "wheres", "when", "which", "whether",
];

/// Words that, first in an ask, begin a question ("is there a camera").
const QUESTION_FIRST: &[&str] = &[
    "is", "are", "am", "was", "were", "does", "did", "should", "shall",
];

/// Words that, anywhere in an ask, are the lamp's own doing: its light and
/// sound turned off or changed, its sleep, its reminders and timers, a
/// skill taken off: "turn off the light", "remind me in ten minutes".
const LAMPS_OWN: &[&str] = &[
    "off",
    "brighter",
    "dimmer",
    "dim",
    "brightness",
    "volume",
    "louder",
    "quieter",
    "softer",
    "mute",
    "unmute",
    "sleep",
    "asleep",
    "wake",
    "awake",
    "goodnight",
    "goodbye",
    "bye",
    "cancel",
    "delete",
    "remove",
    "uninstall",
    "install",
    "update",
    "restart",
    "reboot",
    "remind",
    "reminder",
    "reminders",
    "timer",
    "timers",
    "alarm",
    "alarms",
];

/// Greetings and goodbyes, words in a row: "good night" is said to the
/// lamp, never a skill's ask.
const GREETINGS: &[&[&str]] = &[
    &["good", "morning"],
    &["good", "night"],
    &["good", "evening"],
    &["good", "afternoon"],
    &["good", "bye"],
    &["see", "you"],
    &["see", "ya"],
];

/// An ask's words that say nothing of a skill of its own: with only these
/// beside the words said around an ask, it is the lamp's own ("turn on
/// the light", "play some music", "show me something").
const NOTHING_OF_ITS_OWN: &[&str] = &[
    "light",
    "lights",
    "lamp",
    "music",
    "song",
    "songs",
    "sound",
    "sounds",
    "time",
    "date",
    "day",
    "today",
    "weather",
    "news",
    "voice",
    "it",
    "this",
    "that",
    "these",
    "those",
    "there",
    "here",
    "me",
    "us",
    "you",
    "something",
    "anything",
    "everything",
    "one",
    "more",
    "again",
    "go",
];

/// Whether `words` hold `phrase` as words in a row.
fn holds(words: &[String], phrase: &[&str]) -> bool {
    !phrase.is_empty()
        && words
            .windows(phrase.len())
            .any(|window| window.iter().zip(phrase).all(|(said, word)| said == word))
}

/// Whether the heard line holds `ask`, one of a skill's `asks` never
/// refused ([`ask_refused`]), as words in a row ([`holds`]), wherever in
/// the line: what `crate::requested_audio::asks_to_play_or_skill_ask`
/// lets a called skill's recording play for (#5749).
pub fn line_holds_ask(heard: &str, ask: &str) -> bool {
    let phrase = lower_words(ask);
    let phrase: Vec<&str> = phrase.iter().map(String::as_str).collect();
    ask_refused(ask).is_none() && holds(&lower_words(heard), &phrase)
}

/// Why [`ask_refused`] refuses an ask, each as it says it (#8451: a made
/// skill whose asks are the person's own words is told each plainly,
/// `crate::made_skill`'s `their_ask_refused`): a no or a question.
pub const REFUSED_NO_OR_QUESTION: &str =
    "it holds a no or a question, which is the model's to answer";
/// [`ask_refused`]'s: a stop.
pub const REFUSED_STOP: &str = "it is a stop, which is the lamp's own";
/// [`ask_refused`]'s: the lamp's own words for what it does itself.
pub const REFUSED_LAMPS_OWN: &str = "it is the lamp's own words for what it does itself";
/// [`ask_refused`]'s: only words said around an ask.
pub const REFUSED_ONLY_AROUND: &str =
    "it is only words said around an ask, a greeting or a request";
/// [`ask_refused`]'s: nothing of the skill's own, only the lamp's.
pub const REFUSED_NOTHING_OWN: &str = "it names nothing of the skill's own, only the lamp's";
/// [`made_ask_refused`]'s: every word of its own is a short answer
/// ([`ANSWER_WORDS`]), a yes or a no being the lamp's to answer (#8451):
/// a made skill's alone ([`made_ask_refused`]).
pub const REFUSED_ANSWER: &str =
    "it is only a short answer, and a yes or a no is the lamp's to answer";

/// The short answers an ask may not have as all its words of its own past
/// those said around an ask ([`made_ask_refused`]): "yes please", "fine
/// thanks", "yeah sure", "yes yes" are answers said to the lamp, never a
/// skill's start (#8451, the first builder's call; Twelve's P2 on #8469).
/// Beside another word of its own one passes ("great job pebble", "yes
/// indeed"). "ok" and "okay" are also said around an ask, so "okay please"
/// is refused as only such words ([`REFUSED_ONLY_AROUND`]), and "no" and
/// "nope" as a no ([`REFUSED_NO_OR_QUESTION`]), [`ask_refused`] first.
const ANSWER_WORDS: &[&str] = &[
    "yes", "yeah", "yep", "ok", "okay", "sure", "alright", "no", "nope", "fine", "good", "great",
    "cool", "right", "maybe",
];

/// Why `ask`, one of a skill's `asks` (#6772), is never matched, if it is
/// refused: lamp-skills refuses such a skill as it loads
/// (`lamp_skills`' `checked_asks`), and [`wanted`] drops the phrase all
/// the same. Its checks are of its shape, never of what a word means (the
/// owner's ruling on #6842: whether a line is a yes is the model's to
/// judge, and while the lamp waits for an answer no line is read for a
/// skill at all, `second_provider`'s `lamp_awaits_answer`): never a no or a
/// question; never a stop; never the lamp's own words for what it does
/// itself, which its first-round rules force (Thirteen's P2s); and never
/// only the words said around an ask (the Reviewer-lead's P2). A made
/// skill's asks are held to [`made_ask_refused`] too.
pub fn ask_refused(ask: &str) -> Option<&'static str> {
    let words = lower_words(ask);
    let any = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let holds_any = |phrases: &[&[&str]]| phrases.iter().any(|phrase| holds(&words, phrase));
    if any(NEGATIONS)
        || any(QUESTION_WORDS)
        || words
            .first()
            .is_some_and(|word| QUESTION_FIRST.contains(&word.as_str()))
    {
        return Some(REFUSED_NO_OR_QUESTION);
    }
    if crate::stop_words::stop_phrase(ask) {
        return Some(REFUSED_STOP);
    }
    let rules = RESERVED.iter().chain(crate::remember::asked::ASKS).copied();
    if any(LAMPS_OWN)
        || holds_any(GREETINGS)
        || rules.into_iter().any(|phrase| holds(&words, phrase))
    {
        return Some(REFUSED_LAMPS_OWN);
    }
    let own = own_words(&words);
    if own.is_empty() {
        return Some(REFUSED_ONLY_AROUND);
    }
    if own.iter().all(|word| NOTHING_OF_ITS_OWN.contains(word)) {
        return Some(REFUSED_NOTHING_OWN);
    }
    None
}

/// Why `ask`, one of a skill's asks made here (`crate::made_skill`: its
/// cap, its keep and the person's own words at the make), is refused:
/// [`ask_refused`]'s, or only short answers as its words of its own
/// ([`ANSWER_WORDS`], [`REFUSED_ANSWER`], #8451: "yes please", "fine
/// thanks", "yeah sure"). Only a made skill's: a pushed or Store skill's "yes please"
/// still loads, a yes heard judged by the model in context (the owner's
/// ruling on #6842, lamp-skills' `it::asks`).
pub fn made_ask_refused(ask: &str) -> Option<&'static str> {
    ask_refused(ask).or_else(|| {
        let words = lower_words(ask);
        let own = own_words(&words);
        (!own.is_empty() && own.iter().all(|word| ANSWER_WORDS.contains(word)))
            .then_some(REFUSED_ANSWER)
    })
}

/// What is left of a line's `words` past those said around an ask (a
/// greeting, the lamp's name, a "please", a request before it, a word that
/// asks to run it), as [`named_among`] skips them.
fn own_words(words: &[String]) -> Vec<&str> {
    let mut own = Vec::new();
    let mut at = 0;
    while at < words.len() {
        if let Some(taken) = phrase_at(words, at, AROUND)
            .or_else(|| FILLERS.contains(&words[at].as_str()).then_some(1))
            .or_else(|| phrase_at(words, at, REQUESTS))
            .or_else(|| phrase_at(words, at, RUNS))
        {
            at += taken;
        } else {
            own.push(words[at].as_str());
            at += 1;
        }
    }
    own
}

/// How many words of its own an ask phrase has past those said around an
/// ask ([`own_words`]): a made skill's the making model chose needs two
/// (`crate::made_skill::made_asks`, #7233), so one ordinary word with a
/// "please" ("play please") never starts one; the person's own words may
/// have one (#8451), never a short answer alone ([`made_ask_refused`]:
/// "yes please" is refused for a made skill on every path).
pub fn own_words_of(ask: &str) -> usize {
    own_words(&lower_words(ask)).len()
}

/// The words of its own an ask phrase has ([`own_words`]), lowercased: a
/// made skill refused on [`own_words_of`] names them (#8451).
pub fn own_words_in(ask: &str) -> Vec<String> {
    let words = lower_words(ask);
    own_words(&words).into_iter().map(str::to_owned).collect()
}

/// Whether `ask` is a run of words said in `line`, the person's own line
/// for a make, compared as a heard line's words are read
/// ([`lower_words`]: their case and punctuation not told apart): "pebble
/// hello" in "whenever I say pebble hello" (#8451, the first builder's
/// call (b)). None of `ask`'s words, or no line, is no run.
pub fn said_in(ask: &str, line: &str) -> bool {
    let phrase = lower_words(ask);
    let phrase: Vec<&str> = phrase.iter().map(String::as_str).collect();
    holds(&lower_words(line), &phrase)
}

/// What ends a clause of the person's line for a make ([`said_whole`]).
const CLAUSE_ENDS: &[char] = &[',', '.', ';', ':', '!', '?'];

/// The words a person names a skill's start after ("whenever I say ...").
/// Never "says" or "saying", which in a make's line mostly tell what the
/// skill says ("a skill that says good morning", Thirteen's P2 on #8469).
const SAY_CUES: &[&str] = &["say", "said", "hear", "heard"];

/// The words one of [`SAY_CUES`] counts only right after: "whenever I say",
/// "when you hear", "I said". An order to the skill ("when I wake up, say
/// good morning") names what it says, never its start (Thirteen's P2 on
/// #8469, at 77700b81fb).
const CUE_SAYERS: &[&str] = &["i", "you"];

/// What speech to text puts right after a cue without ending the clause
/// ([`said_whole`]): "whenever I say, pebble hello", "when you hear:
/// pebble hello".
const AFTER_CUE: &[char] = &[',', ':'];

/// The person's whole phrase in `line` that holds `ask` as words in a row
/// ([`said_in`]), lowercased (#8451, the first builder's required change
/// on #8469): the words after the last of [`SAY_CUES`] before it with
/// "I" or "you" right before that ([`CUE_SAYERS`]), to the end of its
/// clause ([`CLAUSE_ENDS`]): "hello there pebble" for "hello there" in
/// "whenever I say hello there pebble, email me". After a `,` or `:`
/// right after the cue ([`AFTER_CUE`]), the next clause when it starts
/// with `ask`: "pebble hello" in "whenever I say, pebble hello". Of the
/// places a line holds it so, the shortest phrase that starts with `ask`
/// is theirs ("pebble hello" in "when I say hi pebble hello, and also
/// when I say pebble hello", #8451), of equal lengths the earliest, else
/// the first. None when no clause
/// holds it after such words ("say good morning" alone).
pub fn said_whole(ask: &str, line: &str) -> Option<Vec<String>> {
    let phrase = lower_words(ask);
    if phrase.is_empty() {
        return None;
    }
    // Each clause's words and what ended it.
    let mut clauses: Vec<(Vec<String>, Option<char>)> = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        match rest.find(CLAUSE_ENDS) {
            Some(at) => {
                let end = rest[at..].chars().next();
                clauses.push((lower_words(&rest[..at]), end));
                rest = &rest[at + end.map_or(1, char::len_utf8)..];
            }
            None => {
                clauses.push((lower_words(rest), None));
                rest = "";
            }
        }
    }
    // Every place the clause holds the ask, never only its first: a skill
    // named with its own trigger ("make a skill called pebble hello …
    // whenever I say pebble hello") holds it first in its name, with no
    // cue before it (lamp-06c1 on #8469, run-1843).
    let (all, wanted) = (&clauses, phrase.as_slice());
    let found: Vec<Vec<String>> = all
        .iter()
        .enumerate()
        .flat_map(move |(index, (words, _))| {
            words
                .windows(wanted.len())
                .enumerate()
                .filter(move |(_, window)| *window == wanted)
                .filter_map(move |(at, _)| {
                    let cue = (1..at).rev().find(|&cue| {
                        SAY_CUES.contains(&words[cue].as_str())
                            && CUE_SAYERS.contains(&words[cue - 1].as_str())
                    });
                    if let Some(cue) = cue {
                        return Some(words[cue + 1..].to_vec());
                    }
                    // A comma or a colon speech to text put right after the
                    // cue ([`AFTER_CUE`], the first builder, 19:01, 24 Nov):
                    // the phrase starting the next clause is still theirs.
                    // Only then: "I say, and then pebble hello" names nothing.
                    let (before, ended) = all.get(index.checked_sub(1)?)?;
                    (at == 0
                        && ended.is_some_and(|end| AFTER_CUE.contains(&end))
                        && before.len() >= 2
                        && SAY_CUES.contains(&before[before.len() - 1].as_str())
                        && CUE_SAYERS.contains(&before[before.len() - 2].as_str()))
                    .then(|| words.clone())
                })
        })
        .collect();
    // The shortest that starts with the ask is the person's own phrase
    // (#8451, the first builder's P3 on #8469): one place said with more
    // before it ("hi pebble hello") never hides the ask said alone. Of
    // equal lengths the earliest: `min_by_key` keeps the first.
    found
        .iter()
        .filter(|whole| whole.starts_with(&phrase))
        .min_by_key(|whole| whole.len())
        .or_else(|| found.first())
        .cloned()
}

/// How many words `heard`'s own ([`own_words`]) and `name`'s differ by,
/// either way: 0 when they are the same words. For the journal alone.
pub fn words_off(heard: &str, name: &str) -> usize {
    let heard = lower_words(heard);
    let heard = own_words(&heard);
    let name = lower_words(name);
    heard
        .iter()
        .filter(|word| !name.iter().any(|n| n == *word))
        .count()
        + name.iter().filter(|n| !heard.contains(&n.as_str())).count()
}

/// Whether two ask phrases are matched as the same ([`loose_ask`]): "Take
/// a photo" and "take a photo".
pub fn same_ask(one: &str, other: &str) -> bool {
    let one = loose_ask(one);
    !one.is_empty() && one == loose_ask(other)
}

/// Whether `ask` holds the skill `name` (a function's or a skill's, loosely,
/// [`loose`]) as words in a row: "dance for me" holds `dance`, "light
/// show" `light_show`.
pub fn ask_holds_name(ask: &str, name: &str) -> bool {
    let name = loose(name);
    let words = lower_words(ask);
    !name.is_empty()
        && (1..=words.len()).any(|length| {
            words
                .windows(length)
                .any(|window| loose(&window.join("-")) == name)
        })
}
/// The skill's function a call (`name`, `args`) runs: `use_skill`'s
/// `skill`, a made skill's `make_skill` `run`, or its own name.
pub fn function_of<'a>(name: &'a str, args: &'a Value) -> &'a str {
    if name == crate::use_skill::NAME {
        args["skill"].as_str().unwrap_or_default()
    } else if name == crate::made_skill::MAKE {
        args[crate::made_run::RUN].as_str().unwrap_or_default()
    } else {
        name
    }
}

/// Whether a model's call (`name`, `args`) runs the skill the heard words
/// ran already (`ran`, a call as [`call`] makes it), however its name is
/// written.
pub fn same_skill_again(name: &str, args: &Value, ran: &(String, Value)) -> bool {
    let asked = loose(function_of(&ran.0, &ran.1));
    !asked.is_empty() && loose(function_of(name, args)) == asked
}

/// A function's name as it is said: `photo_booth` as "photo booth".
pub fn spoken(function: &str) -> String {
    function.replace(['_', '-'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    /// whole phrase holding an ask is the words after their "say" to the
    /// end of its clause; none without such a word before it.
    #[test]
    fn the_persons_whole_phrase_runs_from_their_say_to_the_end_of_its_clause() {
        let line = "Whenever I say hello there pebble, email me the note.";
        let whole = Some(vec![
            "hello".to_owned(),
            "there".to_owned(),
            "pebble".to_owned(),
        ]);
        assert_eq!(said_whole("hello there", line), whole);
        assert_eq!(said_whole("there pebble", line), whole);
        assert_eq!(said_whole("Hello there pebble", line), whole);
        assert_eq!(
            said_whole("stop the music", "when I say \"stop the music\", email me"),
            Some(vec![
                "stop".to_owned(),
                "the".to_owned(),
                "music".to_owned()
            ])
        );
        assert_eq!(said_whole("email me", line), None);
        assert_eq!(said_whole("pebble hello", line), None);
        assert_eq!(said_whole("hello there", "hello there pebble"), None);
        // Thirteen's P2 on #8469: only say, said, hear and heard name a
        // start; "says" and "saying" tell what the skill says.
        let morning = "make a skill that says good morning and plays jazz when I wake up";
        assert_eq!(said_whole("good morning", morning), None);
        assert_eq!(said_whole("good morning", "one saying good morning"), None);
        // Thirteen's P2 at 77700b81fb: a cue counts only after "I" or
        // "you"; an order to say something names no start.
        assert_eq!(said_whole("good morning", "say good morning"), None);
        assert_eq!(
            said_whole("good morning", "when I wake up, say good morning"),
            None
        );
        assert_eq!(
            said_whole("pebble chime", "when you hear pebble chime"),
            Some(vec!["pebble".to_owned(), "chime".to_owned()])
        );
        // lamp-06c1 on #8469 (run-1843): speech to text often puts a
        // comma or a colon right after the cue; it never costs the person
        // their phrase. Any other clause end still splits.
        let hello = Some(vec!["pebble".to_owned(), "hello".to_owned()]);
        for line in [
            "Lamp, make a skill that says hello whenever I say, pebble hello.",
            "when you hear: pebble hello",
            "whenever I say , pebble hello",
        ] {
            assert_eq!(said_whole("Pebble Hello", line), hello, "{line}");
        }
        assert_eq!(
            said_whole("pebble hello", "when I say, and then pebble hello"),
            None
        );
        // Named with its own trigger: its first place, the name, has no
        // cue; the one after "I say" is the person's (run-1843).
        assert_eq!(
            said_whole(
                "Pebble Hello",
                "Lamp, make a skill called pebble hello that says hello little pebble whenever I say pebble hello."
            ),
            hello
        );
        assert_eq!(
            said_whole(
                "pebble hello",
                "make a skill called pebble hello that waves"
            ),
            None
        );
        assert_eq!(said_whole("pebble hello", "when I say. Pebble hello"), None);
        assert_eq!(
            said_whole("pebble hello", "when I wake up, pebble hello"),
            None
        );
        assert_eq!(
            said_whole(
                "pebble night",
                "when I heard pebble night turn off the lights"
            ),
            Some(
                ["pebble", "night", "turn", "off", "the", "lights"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
    }

    /// #8451, the first builder's P3 on #8469: with the ask said more than
    /// once after a cue, the shortest phrase that starts with it is the
    /// person's own; with none that starts with it, the first found.
    #[test]
    fn the_persons_own_phrase_is_the_shortest_that_starts_with_the_ask() {
        let hello = Some(vec!["pebble".to_owned(), "hello".to_owned()]);
        assert_eq!(
            said_whole(
                "pebble hello",
                "make a skill that waves when I say hi pebble hello, and also when I say pebble hello"
            ),
            hello
        );
        assert_eq!(
            said_whole(
                "pebble hello",
                "when I say hi pebble hello and when I say pebble hello"
            ),
            hello
        );
        assert_eq!(
            said_whole(
                "pebble hello",
                "when I say pebble hello there, or when I say pebble hello"
            ),
            hello
        );
        assert_eq!(
            said_whole(
                "pebble hello",
                "when I say hi pebble hello, or when you hear oh pebble hello"
            ),
            Some(["hi", "pebble", "hello"].map(str::to_owned).to_vec())
        );
    }
}
