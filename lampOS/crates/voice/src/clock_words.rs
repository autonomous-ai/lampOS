//! The clock's words, one list for every reader of a spoken time (#10680):
//! `unfinished_words` holds a line's end after a clock opener, and
//! `tools::make_skill_asked` reads a standing clock ask. English only.

/// The words a clock phrase may open with
/// (`unfinished_words::only_a_clock`).
pub const OPENS: &[&str] = &[
    "every",
    "everyday",
    "each",
    "at",
    "daily",
    "weekday",
    "weekdays",
    "weekends",
    "mondays",
    "tuesdays",
    "wednesdays",
    "thursdays",
    "fridays",
    "saturdays",
    "sundays",
];

/// The words a clock phrase may go on with, besides [`OPENS`] and
/// numbers ("8", "6:30", "3pm").
pub const WORDS: &[&str] = &[
    "the",
    "around",
    "other",
    "on",
    "in",
    "day",
    "days",
    "morning",
    "mornings",
    "afternoon",
    "afternoons",
    "evening",
    "evenings",
    "night",
    "nights",
    "noon",
    "midnight",
    "hour",
    "hours",
    "minute",
    "minutes",
    "week",
    "weekday",
    "weekend",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "am",
    "pm",
    "a.m",
    "p.m",
    "o'clock",
    "oclock",
    "half",
    "past",
    "quarter",
    "oh",
    "and",
    "hundred",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
];

/// Whether `word` (bare) is a number the service wrote for a time: "8",
/// "6:30", "3pm".
pub fn is_a_time(word: &str) -> bool {
    let number = word
        .strip_suffix("am")
        .or_else(|| word.strip_suffix("pm"))
        .unwrap_or(word);
    number.starts_with(|c: char| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_digit() || c == ':')
}

/// Whether `word` (bare, lower case) is a clock word: one of [`OPENS`],
/// [`WORDS`] or a time's number ([`is_a_time`]), a hyphened one ("forty-five")
/// part by part.
pub fn clock_word(word: &str) -> bool {
    word.split('-')
        .all(|part| OPENS.contains(&part) || WORDS.contains(&part) || is_a_time(part))
}

/// A repeat on its own: "everyday", "daily", "hourly", "weekday mornings",
/// "Sundays".
const REPEAT: &[&str] = &[
    "everyday",
    "daily",
    "hourly",
    "nightly",
    "weekly",
    "weekday",
    "weekdays",
    "weekends",
    "mornings",
    "afternoons",
    "evenings",
    "nights",
    "mondays",
    "tuesdays",
    "wednesdays",
    "thursdays",
    "fridays",
    "saturdays",
    "sundays",
];
/// What "every" or "each" repeats: "every morning", "every other day",
/// "every two hours", "every 30 minutes", "each Sunday".
const PERIODS: &[&str] = &[
    "day",
    "days",
    "morning",
    "afternoon",
    "evening",
    "night",
    "hour",
    "hours",
    "minute",
    "minutes",
    "week",
    "weekday",
    "weekend",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Whether `word` (lower case) is a word of [`REPEAT`] or [`PERIODS`]
/// ("hourly", "nightly", "hours"), which [`clock_word`] does not all hold.
pub fn repeat_word(word: &str) -> bool {
    REPEAT.contains(&word) || PERIODS.contains(&word)
}

/// Whether `words` (lower case) say a time again and again: a word of
/// [`REPEAT`], or "every"/"each" with a word of [`PERIODS`]. "Every one" or
/// "at five" alone does not.
pub fn repeats(words: &[String]) -> bool {
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    has(REPEAT) || (has(&["every", "each"]) && has(PERIODS))
}
