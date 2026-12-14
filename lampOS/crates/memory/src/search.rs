//! Shared text handling for the optional ranked index and its offline
//! evaluation. The journal keeps the original text; only its rebuildable
//! search representation is normalized here.

use rusqlite::{Connection, params};
use unicode_normalization::UnicodeNormalization;

const QUERY_WORDS: usize = 16;

/// Normalize only the search representation. Vietnamese d-with-stroke is
/// not a diacritic in SQLite's tokenizer, so fold it explicitly. FTS5's
/// `unicode61 remove_diacritics 2` handles the other Vietnamese accents.
pub fn text(value: &str) -> String {
    value
        .nfc()
        .flat_map(char::to_lowercase)
        .map(|character| if character == 'đ' { 'd' } else { character })
        .nfc()
        .collect()
}

/// A literal OR of the first sixteen distinct words of at least two
/// characters. A question never supplies FTS operators, columns, prefixes,
/// or phrases. Bind the returned value as a SQL parameter, not SQL text.
pub fn query(value: &str) -> Option<String> {
    query_with(value, false)
}

/// Words nearly every question has, which on their own match nearly every
/// exchange: "what is my drink order" found one on "my" alone (#2176). In
/// [`text`]'s form, accents kept: "chó" (a dog) is not "cho" (for), nor
/// "đỏ" (red) "đó" (that). No Vietnamese given name: "an" is "An".
const COMMON: &[&str] = &[
    "the", "and", "or", "but", "of", "to", "in", "on", "at", "for", "with", "from", "by", "about",
    "as", "is", "are", "was", "were", "be", "been", "am", "it", "its", "my", "me", "mine", "you",
    "your", "yours", "we", "our", "us", "he", "him", "his", "she", "her", "they", "them", "their",
    "what", "which", "who", "when", "where", "why", "how", "that", "this", "these", "those", "do",
    "does", "did", "have", "has", "had", "can", "could", "would", "should", "will", "any", "some",
    "not", "no", "so", "if", "there", "tell", "told", "remember", "please", "của", "là", "tôi",
    "và", "có", "không", "này", "đó", "thì", "mà", "những", "các", "một", "cho", "với", "được",
    "gì", "nào",
];

/// Whether this word, in [`text`]'s form, is one of [`COMMON`]. Each is
/// put in that form once, not again for every word asked about: a forget
/// checks every word of what it reads (#3871).
fn common(word: &str) -> bool {
    static FORMS: std::sync::OnceLock<std::collections::HashSet<String>> =
        std::sync::OnceLock::new();
    FORMS
        .get_or_init(|| COMMON.iter().map(|known| text(known)).collect())
        .contains(word)
}

/// A fact's distinctive words, in [`text`]'s form, each once: three
/// characters or more, none of [`COMMON`], a final `s` off, and
/// "allergic", "allergy" and "allergies" one word (lamp-06c1, 26 Oct:
/// "forget my peanut allergy" against a kept "allergic to peanuts"). No
/// sixteen-word limit. Only for which rows carry a forgotten fact
/// (`days::selective_descendants`): a lexical hint, not proof of use.
pub(crate) fn content_words(value: &str) -> Vec<String> {
    let normalized = text(value);
    let mut words = Vec::new();
    for word in normalized.split(|character: char| !character.is_alphanumeric()) {
        if word.chars().count() < 3 || common(word) {
            continue;
        }
        let word = if matches!(word, "allergic" | "allergy" | "allergies") {
            "allerg"
        } else {
            word.strip_suffix('s').unwrap_or(word)
        };
        if !words.iter().any(|known| known == word) {
            words.push(word.to_owned());
        }
    }
    words
}

/// Phrases that mark a person's line as a correction of something said
/// before ("Actually, my tea is now peppermint, no longer jasmine"), each a
/// run of whole words, put in [`text`]'s form when compared. English and
/// Vietnamese only. A bare "now" or "giờ" is none: "now I'm brewing jasmine
/// tea for mom" corrects nothing, and "7 giờ" is "7 o'clock" (the
/// Reviewer-lead's HOLD on #5049). "not … anymore" is [`NOT_ANYMORE`].
const CORRECTION_CUES: &[&[&str]] = &[
    &["actually"],
    &["no", "longer"],
    &["changed", "to"],
    &["moved", "to"],
    &["now", "it", "s"],
    &["now", "it", "is"],
    &["instead"],
    &["thật", "ra"],
    &["không", "còn"],
    &["đổi", "sang"],
    &["chuyển", "sang"],
    &["bây", "giờ", "là"],
    &["thay", "vì"],
];

/// "not … anymore" (also "n't", "any more"): a "not" or the "t" of "n't",
/// then "anymore" later in the same line.
fn not_anymore(words: &[&str]) -> bool {
    words
        .iter()
        .position(|word| matches!(*word, "not" | "t"))
        .is_some_and(|not| {
            let rest = &words[not + 1..];
            rest.contains(&"anymore") || rest.windows(2).any(|run| run == ["any", "more"])
        })
}

/// Whether `value` carries one of [`CORRECTION_CUES`] as whole words, or
/// "not … anymore".
fn corrects(value: &str) -> bool {
    static CUES: std::sync::OnceLock<Vec<Vec<String>>> = std::sync::OnceLock::new();
    let cues = CUES.get_or_init(|| {
        CORRECTION_CUES
            .iter()
            .map(|cue| cue.iter().map(|word| text(word)).collect())
            .collect()
    });
    let normalized = text(value);
    let words: Vec<&str> = normalized
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    not_anymore(&words)
        || cues
            .iter()
            .any(|cue| words.windows(cue.len()).any(|run| run == cue.as_slice()))
}

/// [`content_words`] without the words a correction says it with (the
/// cues', "now", "giờ", "anymore"), so two lines that both say "actually"
/// or "now" share nothing by it.
fn topic_words(value: &str) -> Vec<String> {
    static SAYING: std::sync::OnceLock<std::collections::HashSet<String>> =
        std::sync::OnceLock::new();
    let saying = SAYING.get_or_init(|| {
        CORRECTION_CUES
            .iter()
            .flat_map(|cue| cue.iter())
            .chain(&["now", "giờ", "anymore"])
            .map(|word| text(word))
            .collect()
    });
    content_words(value)
        .into_iter()
        .filter(|word| !saying.contains(word))
        .collect()
}

/// With `newer_first`: for each of
/// `lines` (`(at_unix_ms, id, the person's own words)`, all one person's),
/// the index of the newest later line that corrects it. A later line
/// corrects an earlier one when it carries a [`CORRECTION_CUES`] phrase and
/// is about the same fact: it shares at least two of the earlier line's
/// [`topic_words`], and every one of them but at most one, the value that
/// changed ("it is jasmine tea", then "Actually, my tea is now peppermint,
/// no longer jasmine"). Two shared words alone are cheap, a Vietnamese
/// syllable each: "Tôi uống trà nhài mỗi sáng" is not corrected by "thật
/// ra 7 giờ tôi uống trà nhài với mẹ" (two left out). Later is a larger
/// `at_unix_ms`, or the same and a larger id. Only the person's words
/// count, never the lamp's, and never the room's lines, whose speakers
/// differ ([`crate::days::Days`] asks for no room order). Adapted from
/// memory-tiers' "newer owner evidence only" supersession (Tiers,
/// `tiers/recall-adapter`, `memory-tiers.md`), rewritten as a read-time
/// order: nothing is retired.
pub(crate) fn corrected_by(lines: &[(u64, u64, &str)]) -> Vec<Option<usize>> {
    let topics: Vec<Vec<String>> = lines
        .iter()
        .map(|(_, _, words)| topic_words(words))
        .collect();
    let cued: Vec<bool> = lines.iter().map(|(_, _, words)| corrects(words)).collect();
    let same_fact = |older: usize, newer: usize| {
        let shared = topics[older]
            .iter()
            .filter(|word| topics[newer].contains(word))
            .count();
        shared >= 2 && shared + 1 >= topics[older].len()
    };
    (0..lines.len())
        .map(|older| {
            (0..lines.len())
                .filter(|&newer| {
                    cued[newer]
                        && (lines[newer].0, lines[newer].1) > (lines[older].0, lines[older].1)
                        && same_fact(older, newer)
                })
                .max_by_key(|&newer| (lines[newer].0, lines[newer].1))
        })
        .collect()
}

/// The order `newer_first` gives lines ranked as `corrected_by` came:
/// as ranked, but each line's correction (and its own, in turn) just
/// before it when it was ranked below it. A correction is strictly later
/// than what it corrects, so the walk ends.
pub(crate) fn newer_first(corrected_by: &[Option<usize>]) -> Vec<usize> {
    fn emit(
        line: usize,
        corrected_by: &[Option<usize>],
        done: &mut [bool],
        order: &mut Vec<usize>,
    ) {
        if done[line] {
            return;
        }
        if let Some(newer) = corrected_by[line] {
            emit(newer, corrected_by, done, order);
        }
        done[line] = true;
        order.push(line);
    }
    let mut done = vec![false; corrected_by.len()];
    let mut order = Vec::with_capacity(corrected_by.len());
    for line in 0..corrected_by.len() {
        emit(line, corrected_by, &mut done, &mut order);
    }
    order
}

/// `LAMP_MEMORY_CORRECTION_PULL`: whether the later line `newer` may change
/// what `older` said: it carries a [`CORRECTION_CUES`] phrase (or "not …
/// anymore") and shares at least one of `older`'s [`topic_words`], a name
/// often ("Reg says Saturday instead" after "Wednesday dinner at the Fox
/// with Reg"). Looser than [`corrected_by`]'s same fact on purpose: a
/// change is often said in few words.
pub(crate) fn follows_up(older: &str, newer: &str) -> bool {
    corrects(newer) && {
        let older = topic_words(older);
        topic_words(newer).iter().any(|word| older.contains(word))
    }
}

/// Cues a change is also said with ("scratch the curry, ...", "change of
/// plans, ..."), read only by [`changes_what`]: the correction pull's own
/// [`CORRECTION_CUES`] stay as they are.
const CHANGE_CUES: &[&[&str]] = &[
    &["scratch", "the"],
    &["change", "of", "plan"],
    &["change", "of", "plans"],
];

/// Whether one of [`CHANGE_CUES`] opens `value` or one of its clauses (after
/// `,` `.` `;` `:` `!` `?` `…` a dash or a line break): "Okay. Change of
/// plan, ..." does, "the cat tried to scratch the sofa" and "a change of
/// plans at work always stresses me" only mention the words.
fn change_cued(value: &str) -> bool {
    text(value)
        .split(|character: char| {
            matches!(
                character,
                ',' | '.' | ';' | ':' | '!' | '?' | '…' | '—' | '–' | '\n'
            )
        })
        .any(|clause| {
            let words: Vec<&str> = clause
                .split(|character: char| !character.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .collect();
            CHANGE_CUES.iter().any(|cue| words.starts_with(cue))
        })
}

/// [`follows_up`], or a [`CHANGE_CUES`] phrase opens `newer` or one of its
/// clauses ([`change_cued`]) and `newer` shares one of `older`'s
/// [`topic_words`] past the cue's own words: "scratch the hurdy gurdy, they
/// want synthwave" changes "I'm planning to pitch them a folk score with a
/// hurdy gurdy". The voice's `LAMP_MEMORY_TOLD_FOLLOW` (`Days::changed_by`)
/// only.
pub(crate) fn changes_what(older: &str, newer: &str) -> bool {
    if follows_up(older, newer) {
        return true;
    }
    change_cued(newer) && {
        let older = topic_words(older);
        topic_words(newer).iter().any(|word| {
            !CHANGE_CUES.iter().any(|cue| cue.contains(&word.as_str())) && older.contains(word)
        })
    }
}

#[cfg(test)]
mod changes_what_tests {
    use super::changes_what;

    #[test]
    fn a_scratch_or_change_of_plan_line_changes_the_line_it_shares_a_topic_with() {
        let older = "I'm planning to pitch them a folk score with a hurdy gurdy.";
        assert!(changes_what(
            older,
            "scratch the hurdy gurdy, Kestrel Forge want synthwave, so I'm going all analog."
        ));
        assert!(changes_what(
            "Dinner with Reg on Wednesday at the Fox",
            "change of plans, Reg can only do Thursday"
        ));
        // The cue's own words are no shared topic ("from scratch").
        assert!(!changes_what(
            "I made a ramen broth from scratch.",
            "scratch the hurdy gurdy, they want synthwave."
        ));
        assert!(!changes_what(older, "the hurdy gurdy sounds lovely today."));
    }

    #[test]
    fn a_cue_counts_only_where_it_opens_the_line_or_a_clause() {
        // The singular, opening a clause after another one.
        assert!(changes_what(
            "work is busy this week",
            "Okay. Change of plan, work is quiet now, the launch moved."
        ));
        assert!(changes_what(
            "Dinner with Reg on Wednesday at the Fox",
            "oh, scratch the Fox, Reg wants the Crown"
        ));
        // A line that only mentions the cue's words changes nothing.
        assert!(!changes_what(
            "the cat sleeps on the sofa",
            "the cat tried to scratch the sofa again"
        ));
        assert!(!changes_what(
            "work is busy this week",
            "a change of plans at work always stresses me"
        ));
        assert!(!changes_what(
            "work is busy this week",
            "I hate a change of plan at work"
        ));
    }
}

/// Whether `value`, in [`text`]'s form, may have a character the search
/// index keeps inside a word where [`content_words`] ends one: a combining
/// mark that is no letter ("İ" lower-cased is "i" and a dot above, so the
/// index holds "istanbul" where the words say "stanbul": Fourteen on
/// #3902), or a private-use character. The index may not find such a
/// row's words, so a forget reads it whole. Asked of each character of
/// `value` on its own, each kind once: what [`text`] makes of a whole
/// line only joins marks, never adds one no character has. Plain ASCII
/// never has one.
pub(crate) fn splits_unlike_index(value: &str) -> bool {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<char, bool>> =
            std::cell::RefCell::default();
    }
    let unlike = |character: char| {
        !character.is_alphanumeric()
            && (unicode_normalization::char::is_combining_mark(character)
                || matches!(u32::from(character), 0xe000..=0xf8ff | 0xf0000..=0x10ffff))
    };
    !value.is_ascii()
        && SEEN.with_borrow_mut(|seen| {
            value.chars().filter(|c| !c.is_ascii()).any(|character| {
                *seen.entry(character).or_insert_with(|| {
                    unlike(character)
                        || text(character.encode_utf8(&mut [0; 4])).chars().any(unlike)
                })
            })
        })
}

/// [`query`], or with `skip_common` the same OR without [`COMMON`] words,
/// the first sixteen of the rest: a question of only those searches
/// nothing.
pub fn query_with(value: &str, skip_common: bool) -> Option<String> {
    let normalized = text(value);
    let words = collect_words_with(&normalized, skip_common);
    if words.is_empty() {
        return None;
    }
    Some(
        words
            .iter()
            .map(|word| format!("\"{word}\""))
            .collect::<Vec<_>>()
            .join(" OR "),
    )
}

/// [`query_with`], each word also matched by its stem as a prefix (the
/// voice's `LAMP_MEMORY_RECALL_STEM`, #9390 F2): `"kids"` is
/// `"kids" OR "kid"*`, so "kid" and "kids", "running" and "run" find each
/// other in the unicode61 index without a second, porter-tokenized one. A
/// stem shorter than three characters is not a prefix: the word alone.
pub fn query_stemmed(value: &str, skip_common: bool) -> Option<String> {
    query_words(value, skip_common, |word| {
        let stem = stem(word);
        (stem.chars().count() >= 3).then(|| format!("\"{word}\" OR \"{stem}\"*"))
    })
}

/// The fallback of [`query_stemmed`] when it found nothing (#9390 F2):
/// each word of five characters or more as its first four, a prefix
/// ("photographs" finds "photos"); a shorter word alone.
pub fn query_prefix(value: &str, skip_common: bool) -> Option<String> {
    query_words(value, skip_common, |word| {
        (word.chars().count() >= 5).then(|| {
            let head: String = word.chars().take(4).collect();
            format!("\"{word}\" OR \"{head}\"*")
        })
    })
}

fn query_words(
    value: &str,
    skip_common: bool,
    wider: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let words = collect_words_with(&text(value), skip_common);
    if words.is_empty() {
        return None;
    }
    Some(
        words
            .iter()
            .map(|word| wider(word).unwrap_or_else(|| format!("\"{word}\"")))
            .collect::<Vec<_>>()
            .join(" OR "),
    )
}

/// A word's light English stem: one common ending off ("ings", "ing",
/// "ied", "ies", "ers", "er", "ed", "es", "ly", "s", "e"), at least three
/// characters left, and a doubled last consonant made single ("running"
/// is "run"). ponytail: suffix rules, not porter; an irregular form
/// ("ran", "went") still misses, add a word table if a corpus shows it.
fn stem(word: &str) -> String {
    const ENDS: &[&str] = &[
        "ings", "ing", "ied", "ies", "ers", "er", "ed", "es", "ly", "s", "e",
    ];
    let Some(base) = ENDS.iter().find_map(|end| {
        word.strip_suffix(end)
            .filter(|base| base.chars().count() >= 3)
    }) else {
        return word.to_owned();
    };
    let mut chars: Vec<char> = base.chars().collect();
    let n = chars.len();
    if n >= 4 && chars[n - 1] == chars[n - 2] && !"aeioulsz".contains(chars[n - 1]) {
        chars.pop();
    }
    chars.into_iter().collect()
}

/// The names and places a query names (#9681): its capitalised words of
/// two letters or more, each once, none of [`COMMON`] ("What", "The").
/// ponytail: a sentence's first word counts too ("Cooking dinner"); a
/// list of known people and places if that adds noise in a corpus.
pub fn names(query: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for word in query.split(|character: char| !character.is_alphanumeric()) {
        if word.chars().next().is_some_and(char::is_uppercase)
            && word.chars().count() >= 2
            && !common(&text(word))
            && !names.iter().any(|known| known == word)
        {
            names.push(word.to_owned());
        }
    }
    names
}

/// How many of `names` occur in `line` as whole words, capitalised as
/// asked.
pub fn names_in(names: &[String], line: &str) -> usize {
    let words: Vec<&str> = line
        .split(|character: char| !character.is_alphanumeric())
        .collect();
    names
        .iter()
        .filter(|name| words.contains(&name.as_str()))
        .count()
}

/// Reciprocal-rank fusion (k = 60) of ranked id lists, best first: each id
/// scores the sum of 1/(60 + its rank) over the lists that hold it. Ties
/// keep the order first seen, the first list's first.
pub fn fused(lists: &[&[u64]]) -> Vec<u64> {
    let mut scored: Vec<(u64, f64)> = Vec::new();
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            let score = 1.0 / (60.0 + rank as f64 + 1.0);
            match scored.iter_mut().find(|(known, _)| known == id) {
                Some((_, total)) => *total += score,
                None => scored.push((*id, score)),
            }
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().map(|(id, _)| id).collect()
}

/// Animals a person may keep: "pet" asks for the one name of these.
const PETS: &[&str] = &[
    "dog", "cat", "gecko", "puppy", "kitten", "rabbit", "hamster", "parrot", "budgie", "tortoise",
    "turtle", "lizard", "snake", "horse", "pony", "fish", "bird", "ferret", "pig",
];

/// Words before a name that are no name ("my advisor Doctor Brandt").
const TITLES: &[&str] = &[
    "doctor",
    "dr",
    "mr",
    "mrs",
    "ms",
    "miss",
    "professor",
    "prof",
];

/// The names `lines` (a person's own words) give the roles `query` names,
/// each once, at most three: a role word, or for an animal one ending in
/// it ("dog" in "sheepdog"), after "my" or "our" within three words ("my old boss
/// Darla") or before "named" or "called" ("a gecko named Noodle"), then a
/// capitalised word, past a comma or a title ("my eldest, Isla"; "my
/// advisor Doctor Brandt"). "pet" stands for any of [`PETS`] when they
/// name one animal only. ponytail: English word order only; "Rory's the
/// baby" or "she" are not read, add a pass over them if a corpus shows the
/// need.
pub(crate) fn alias_names(query: &str, lines: &[String]) -> Vec<String> {
    let asked: Vec<String> = text(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3 && !common(word))
        .flat_map(|word| {
            let one = word
                .strip_suffix('s')
                .filter(|one| one.len() >= 3 && !one.ends_with('s'));
            std::iter::once(word.to_owned()).chain(one.map(str::to_owned))
        })
        .collect();
    let pet = asked.iter().any(|word| word == "pet");
    let mut names: Vec<String> = Vec::new();
    let mut pets: Vec<String> = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let bare = |word: &str| -> String {
            let word =
                word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '\u{2019}');
            let word = word
                .strip_suffix("'s")
                .or_else(|| word.strip_suffix("\u{2019}s"))
                .unwrap_or(word);
            word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
        };
        for (at, word) in words.iter().enumerate() {
            let role = bare(word).to_lowercase();
            if role.len() < 3 {
                continue;
            }
            // An animal's kind may end a longer word: "dog" in "sheepdog".
            let fits =
                |asked: &str| role == asked || (PETS.contains(&asked) && role.ends_with(asked));
            let wanted = asked.iter().any(|asked| fits(asked));
            let animal = pet && PETS.iter().any(|kind| fits(kind));
            if !wanted && !animal {
                continue;
            }
            let owned = words[at.saturating_sub(3)..at]
                .iter()
                .any(|before| matches!(bare(before).to_lowercase().as_str(), "my" | "our"));
            let mut next = at + 1;
            let named = words.get(next).is_some_and(|after| {
                matches!(bare(after).to_lowercase().as_str(), "named" | "called")
            });
            if named {
                next += 1;
            } else if !owned {
                continue;
            }
            while words
                .get(next)
                .is_some_and(|after| TITLES.contains(&bare(after).to_lowercase().as_str()))
            {
                next += 1;
            }
            let Some(name) = words.get(next).map(|after| bare(after)) else {
                continue;
            };
            if !name.chars().next().is_some_and(char::is_uppercase) || name.chars().count() < 2 {
                continue;
            }
            let into = if wanted { &mut names } else { &mut pets };
            if !into.contains(&name) {
                into.push(name);
            }
        }
    }
    if pets.len() == 1 && !names.contains(&pets[0]) {
        names.push(pets.remove(0));
    }
    names.truncate(3);
    names
}

/// The legacy query tokenizer, deliberately without Unicode normalization
/// or accent folding. Keep this separate so the baseline stays unchanged.
pub fn words(value: &str) -> Vec<String> {
    collect_words(&value.to_lowercase())
}

fn collect_words(value: &str) -> Vec<String> {
    collect_words_with(value, false)
}

fn collect_words_with(value: &str, skip_common: bool) -> Vec<String> {
    let mut words = Vec::new();
    for word in value.split(|character: char| !character.is_alphanumeric()) {
        if word.chars().count() >= 2
            && !words.iter().any(|known| known == word)
            && !(skip_common && common(word))
        {
            words.push(word.to_owned());
            if words.len() == QUERY_WORDS {
                break;
            }
        }
    }
    words
}

/// The legacy score: how many distinct query words occur in any supplied
/// text, irrespective of term frequency. `words` supplies at most sixteen
/// words; ignore extras even if another caller supplies a longer slice.
pub fn matched(query_words: &[String], texts: &[&str]) -> u32 {
    let mut seen = 0_u32;
    for text in texts {
        for word in text
            .to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
        {
            if let Some(position) = query_words
                .iter()
                .take(QUERY_WORDS)
                .position(|candidate| candidate == word)
            {
                seen |= 1 << position;
            }
        }
    }
    seen.count_ones()
}

/// A disposable, in-memory index used by the offline evaluator. It has no
/// persistence or access to memory's files, and receives bodies without
/// benchmark labels. The live store owns its own index lifecycle.
pub struct SearchIndex {
    connection: Connection,
}

impl SearchIndex {
    pub fn new() -> rusqlite::Result<Self> {
        let connection = Connection::open_in_memory()?;
        connection.execute_batch(
            "PRAGMA temp_store = MEMORY;
             CREATE VIRTUAL TABLE search USING fts5(
                 body, tokenize='unicode61 remove_diacritics 2'
             );",
        )?;
        Ok(Self { connection })
    }

    pub fn add(&self, id: i64, body: &str) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT INTO search(rowid, body) VALUES (?1, ?2)",
            params![id, text(body)],
        )?;
        Ok(())
    }

    /// Best matches first; a larger id breaks equal scores. The evaluator
    /// assigns increasing ids in chronological order, as the legacy search
    /// prefers newer entries on a tie. An empty query returns no results.
    pub fn rank(&self, value: &str, limit: usize) -> rusqlite::Result<Vec<i64>> {
        let Some(query) = query(value) else {
            return Ok(Vec::new());
        };
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.connection.prepare_cached(
            "SELECT rowid FROM search WHERE search MATCH ?1
             ORDER BY rank, rowid DESC LIMIT ?2",
        )?;
        statement
            .query_map(params![query, limit], |row| row.get(0))?
            .collect()
    }
}

#[cfg(test)]
mod newer_first_tests {
    use super::{corrected_by, corrects, newer_first};

    #[test]
    fn cues_are_whole_words() {
        assert!(corrects("Actually, my tea is now peppermint"));
        assert!(corrects("I no longer drink jasmine"));
        assert!(corrects("my tea changed to peppermint"));
        assert!(corrects("the meeting moved to Monday"));
        assert!(corrects("now it's peppermint"));
        assert!(corrects("peppermint instead"));
        assert!(corrects("I don't drink jasmine anymore"));
        assert!(corrects("I do not drink jasmine any more"));
        assert!(corrects("Thật ra tôi uống trà bạc hà"));
        assert!(corrects("tôi không còn uống trà nhài"));
        assert!(corrects("tôi đổi sang trà bạc hà"));
        assert!(corrects("tôi chuyển sang trà bạc hà"));
        assert!(corrects("trà của tôi bây giờ là bạc hà"));
        assert!(corrects("trà bạc hà thay vì trà nhài"));
        assert!(!corrects("I know my tea is jasmine"));
        assert!(!corrects("a longer walk, then home"));
        assert!(!corrects("an unchanged order"));
        // A bare "now" or "giờ" is no cue (the HOLD on #5049).
        assert!(!corrects("now I'm brewing jasmine tea for mom"));
        assert!(!corrects("7 giờ tôi uống trà nhài với mẹ"));
        assert!(!corrects("Giờ tôi uống trà bạc hà"));
        assert!(!corrects("I changed my mind"));
        assert!(!corrects("anymore, not now"));
    }

    /// The Reviewer-lead's two scenarios on #5049: neither earlier line is
    /// marked, by the cue alone; nor with a real cue put in, by the fact.
    #[test]
    fn bare_now_or_gio_marks_nothing() {
        for lines in [
            [
                (10, 1, "I drink jasmine tea"),
                (20, 2, "now I'm brewing jasmine tea for mom"),
            ],
            [
                (10, 1, "Tôi uống trà nhài mỗi sáng"),
                (20, 2, "7 giờ tôi uống trà nhài với mẹ"),
            ],
            [
                (10, 1, "Tôi uống trà nhài mỗi sáng"),
                (20, 2, "thật ra 7 giờ tôi uống trà nhài với mẹ"),
            ],
        ] {
            assert_eq!(corrected_by(&lines), [None, None], "{lines:?}");
        }
    }

    #[test]
    fn a_vietnamese_correction_is_one() {
        let lines = [
            (10, 1, "Tôi uống trà nhài"),
            (20, 2, "Thật ra tôi uống trà bạc hà, không còn trà nhài"),
        ];
        assert_eq!(corrected_by(&lines), [Some(1), None]);
    }

    #[test]
    fn a_correction_goes_before_what_it_corrects() {
        let lines = [
            (10, 1, "it is jasmine tea"),
            (
                20,
                2,
                "Actually, my tea is now peppermint, no longer jasmine",
            ),
            (15, 3, "the dentist is on Friday"),
        ];
        let corrected = corrected_by(&lines);
        assert_eq!(corrected, [Some(1), None, None]);
        assert_eq!(newer_first(&corrected), [1, 0, 2]);
    }

    #[test]
    fn one_word_shared_or_an_older_cue_changes_nothing() {
        // One topic word only ("tea"), and a cue on the older line.
        let lines = [(10, 1, "Actually my jasmine tea"), (20, 2, "my tea now")];
        assert_eq!(corrected_by(&lines), [None, None]);
        assert_eq!(newer_first(&[None, None]), [0, 1]);
    }

    #[test]
    fn a_chain_goes_newest_first() {
        let lines = [
            (10, 1, "my bike is a red bicycle"),
            (20, 2, "actually my bike is now a blue bicycle"),
            (30, 3, "actually my bike is now a green bicycle"),
        ];
        let corrected = corrected_by(&lines);
        assert_eq!(corrected, [Some(2), Some(2), None]);
        assert_eq!(newer_first(&corrected), [2, 0, 1]);
    }
}

#[cfg(test)]
mod alias_tests {
    use super::alias_names;

    #[test]
    fn a_role_asks_for_the_name_the_person_gave_it() {
        let lines: Vec<String> = [
            "my brother Soren helps them out on the farm.",
            "our sheepdog Bramble is getting on.",
            "my advisor Doctor Brandt wants a draft by Friday.",
            "my eldest, Isla, is away at university.",
            "I've got a leopard gecko named Noodle, she lives on my desk.",
            "my old boss Darla called today.",
            "a brother of a friend came by.",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(alias_names("what did my brother share", &lines), ["Soren"]);
        assert_eq!(
            alias_names("why is my dog off her food", &lines),
            ["Bramble"]
        );
        assert_eq!(alias_names("news from my advisor", &lines), ["Brandt"]);
        assert_eq!(alias_names("what is my eldest studying", &lines), ["Isla"]);
        assert_eq!(alias_names("my gecko's tank", &lines), ["Noodle"]);
        assert_eq!(alias_names("did my boss call", &lines), ["Darla"]);
        // "pet": the one animal they named; of two, neither.
        assert!(alias_names("what should I feed my pet", &lines).is_empty());
        let one = vec!["I've got a leopard gecko named Noodle.".to_owned()];
        assert_eq!(alias_names("what should I feed my pet", &one), ["Noodle"]);
        // A word ending in a person's role is not that role.
        let jason = vec!["my friend Jason Smith visited.".to_owned()];
        assert!(alias_names("my son", &jason).is_empty());
        assert!(alias_names("my roommate", &lines).is_empty());
        assert!(alias_names("the farm", &lines).is_empty());
    }
}

#[cfg(test)]
mod stem_tests {
    use super::*;

    #[test]
    fn a_word_is_matched_by_its_stem_and_falls_back_to_its_head() {
        assert_eq!(
            query_stemmed("kids running", false).unwrap(),
            "\"kids\" OR \"kid\"* OR \"running\" OR \"run\"*"
        );
        assert_eq!(stem("studied"), "stud");
        assert_eq!(stem("calling"), "call");
        // Too short for a prefix: the word alone.
        assert_eq!(query_stemmed("go to", false).unwrap(), "\"go\" OR \"to\"");
        assert_eq!(
            query_prefix("photographs of a cat", false).unwrap(),
            "\"photographs\" OR \"phot\"* OR \"of\" OR \"cat\""
        );
        assert_eq!(query_stemmed("the", true), None);
    }
}
