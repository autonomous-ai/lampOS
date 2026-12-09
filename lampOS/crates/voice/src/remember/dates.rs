//! A keep's relative day words given their date (#9377, `LAMP_KEEP_DATES`),
//! and a told line's as it is read back (`LAMP_TOLD_DATES`).
//!
//! "Remember I have a doctor's appointment tomorrow", kept as said, still
//! says "tomorrow" days later. With the switch on, before a keep is
//! written, each relative day word in it gets the date it meant on the
//! lamp's local day it was kept, in parentheses after the word, in the
//! word's own language: "tomorrow (Thu 3 Dec)", "ngày mai (thứ Năm 3/12)".
//! Off, the text is kept byte for byte as before.
//!
//! Every `remember`, on either memory and either route, is written through
//! `remember::request`, the one caller of [`keep_text`] at keep time.
//!
//! A told line, an exchange the journal keeps word for word ("my lab
//! refresher is next Friday"), is never rewritten in the store: with
//! `LAMP_TOLD_DATES` on, recall's answer reads its `heard` and `you_said`
//! back through [`told_text`], dated from the local day of its own
//! `at_unix_ms`, so "next Friday" said on Thursday 26 November reads
//! "next Friday (Fri 4 Dec)" on any later day.
//!
//! Only clear words are dated, matched whole and without case:
//! - English: today, tonight, tomorrow, the day after tomorrow, yesterday,
//!   the day before yesterday; "a week", "a fortnight" or N weeks
//!   followed by "tomorrow", "today", "from tomorrow", "from today" or
//!   "on" a weekday, that many weeks after the day named ("a week on
//!   Friday" is the coming Friday and 7 days more); any other week phrase
//!   ("a week yesterday", "a week last Friday", "a few weeks tomorrow")
//!   and any in a line with a past in it ("Mum had her op a week today")
//!   is left as said with the day word said against it ([`weeks_on`]);
//!   "this",
//!   "next" or "on" before a weekday; this weekend; next week. With
//!   `LAMP_TOLD_DATES` on ([`Rules::Told`]), a keep's and a told line's
//!   alike: also "last" before a weekday, "in N days" and "N days ago".
//!   N is 1 to 60 in digits or one to ten in words.
//! - Vietnamese: hôm nay, tối nay, ngày mai, a bare lower-case "mai" only
//!   in a clear time position ("sáng mai", "mai tôi ...", "mai nhé"; never
//!   "mai mốt", some day, nor a name: "chị mai", "với mai"), ngày kia, hôm
//!   qua; "thứ hai" to "thứ bảy" and "chủ nhật" followed by "tuần sau",
//!   "tuần tới", "tuần này" or "này", or after "vào" (bare, "thứ hai" is
//!   also "second"); cuối tuần này; tuần sau, tuần tới, tuần này.
//!
//! The weekday rules, with W the weekday named:
//! - "this W": the W today or within 6 days on (0 to 6).
//! - "next W", `LAMP_TOLD_DATES` off: 8 to 14 days on; said on a Friday,
//!   "next Friday" is 14 days on.
//! - "next W", `LAMP_TOLD_DATES` on: a week after "this W", 7 to 13 days
//!   on: the W
//!   after the coming one, the coming one being today when today is W.
//!   Said on Thursday 26 November, "next Friday" is Friday 4 December (8
//!   days on, not tomorrow); said on Friday 27 November, also Friday 4
//!   December (7 days on).
//! - "last W", `LAMP_TOLD_DATES` on only: a week before "this W", 1 to 7
//!   days back.
//!
//! `on::names_the_day` reads "next W" by the same switch, so a kept
//! fact's `on` is the day its text is dated with.
//! - "on W" and "vào <thứ>": 1 to 7 days on.
//!
//! A week is Monday to Sunday.
//! A line with a past word ("went", "last", "đã", "trước", ...) leaves its
//! "this", "on" and "vào" weekdays as said: "went to the dentist on
//! Friday" is no coming Friday. Unclear words ("soon", "later", "some
//! day", "sắp", "lát nữa") and a word already followed by "(" are left as
//! said. Words only, no model call.

use super::on::{PAST, VI_WEEKDAYS, WEEKDAYS};
use lamp_local_time::LocalTime;
use std::{borrow::Cow, sync::OnceLock};

/// Only the exact value `on`; off. Reaches both voice routes.
pub const ENVIRONMENT: &str = "LAMP_KEEP_DATES";
static ON: OnceLock<bool> = OnceLock::new();

/// Told lines dated as recall reads them back ([`told_text`]): only the
/// exact value `on`; off. Reaches both voice routes.
pub const TOLD_ENVIRONMENT: &str = "LAMP_TOLD_DATES";
static TOLD_ON: OnceLock<bool> = OnceLock::new();

#[cfg(test)]
thread_local! {
    /// [`TOLD_ENVIRONMENT`] for one test's own thread.
    static TOLD_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a told line read back is dated ([`TOLD_ENVIRONMENT`]).
pub fn told_on() -> bool {
    #[cfg(test)]
    if TOLD_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    TOLD_ON.get() == Some(&true)
}

/// [`told_on`] on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_told_for_test(on: bool) {
    TOLD_FOR_TEST.with(|cell| cell.set(on));
}

/// Set it once for this process, as `remember::start` does from the
/// environment; the first setting stands.
pub fn switch_told(on: bool) -> bool {
    *TOLD_ON.get_or_init(|| on)
}

/// A told line's text (an exchange's `heard` or `said`) as recall reads it
/// back: with `on`, its relative day words dated from the lamp's local day
/// it was said, `at_unix_ms`, as [`keep_text`] dates a keep; off, `text`.
pub fn told_text<'a>(
    text: &'a str,
    on: bool,
    at_unix_ms: u64,
    zone: Option<&LocalTime>,
) -> Cow<'a, str> {
    if !on {
        return Cow::Borrowed(text);
    }
    dated(text, at_unix_ms, zone, Rules::Told)
}

/// A told line's text with the dates [`told_text`] put in taken out again:
/// each " (...)" holding a digit and no other parenthesis. For words
/// compared with the line (`remember::found_words`), which are the
/// stored line's, not the date's ("fri", "dec", "4").
pub fn undated(text: &str) -> Cow<'_, str> {
    let mut left = String::new();
    let mut rest = text;
    while let Some(open) = rest.find(" (") {
        let inner = &rest[open + 2..];
        let Some(close) = inner.find(')') else {
            break;
        };
        let date = &inner[..close];
        left.push_str(&rest[..open]);
        if !date.contains(|c: char| c.is_ascii_digit()) || date.contains('(') {
            left.push_str(&rest[open..open + 2 + close + 1]);
        }
        rest = &inner[close + 1..];
    }
    if left.is_empty() && rest.len() == text.len() {
        return Cow::Borrowed(text);
    }
    left.push_str(rest);
    Cow::Owned(left)
}

/// Which words a text is dated by. With `LAMP_TOLD_DATES` off, #9377's,
/// unchanged, so `LAMP_KEEP_DATES` and `on::names_the_day`
/// (`LAMP_MEMORY_EVENTS`) read a keep exactly as before ([`rules`]).
#[derive(Clone, Copy, PartialEq)]
pub enum Rules {
    /// #9377's: "next W" 8 to 14 days on; no "last W", "in N days" or "N
    /// days ago".
    Keep,
    /// The keep's, with "next W" 7 to 13 days on and those words dated.
    Told,
}

/// The rules a keep is dated by: [`Rules::Told`] with `LAMP_TOLD_DATES` on.
pub fn rules() -> Rules {
    if told_on() { Rules::Told } else { Rules::Keep }
}

/// Whether a keep's relative day words are dated ([`ENVIRONMENT`]).
pub fn on() -> bool {
    ON.get() == Some(&true)
}

/// Set it once for this process, as `remember::start` does from the
/// environment; the first setting stands.
pub fn switch(on: bool) -> bool {
    *ON.get_or_init(|| on)
}

/// Vietnamese past words beside [`PAST`]: "already", "done", "before".
const VI_PAST: &[&str] = &["đã", "rồi", "trước"];

/// Vietnamese weekday names, Monday first.
const VI_DAYS: [&str; 7] = [
    "thứ Hai",
    "thứ Ba",
    "thứ Tư",
    "thứ Năm",
    "thứ Sáu",
    "thứ Bảy",
    "Chủ nhật",
];

/// What a phrase means: one day, or a first and last day, as days since
/// 1970-01-01; or a phrase left as said, none of its words dated.
enum Meant {
    Day(i64),
    Span(i64, i64),
    AsSaid,
}

/// `text` as it is kept: with `on`, each relative day word by `rules`
/// followed by its date from the lamp's local day of `now_unix_ms` in
/// `zone`; off, `text`.
pub fn keep_text<'a>(
    text: &'a str,
    on: bool,
    now_unix_ms: u64,
    zone: Option<&LocalTime>,
    rules: Rules,
) -> Cow<'a, str> {
    if !on {
        return Cow::Borrowed(text);
    }
    dated(text, now_unix_ms, zone, rules)
}

/// `text` with each relative day word, by `rules`, followed by its date
/// from the lamp's local day of `now_unix_ms` in `zone`.
fn dated<'a>(
    text: &'a str,
    now_unix_ms: u64,
    zone: Option<&LocalTime>,
    rules: Rules,
) -> Cow<'a, str> {
    let told = rules == Rules::Told;
    let today = super::local_day(now_unix_ms, zone);
    let mut spans = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                spans.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    spans.extend(start.map(|from| (from, text.len())));
    let raw: Vec<&str> = spans.iter().map(|&(from, to)| &text[from..to]).collect();
    let words: Vec<String> = raw.iter().map(|word| word.to_lowercase()).collect();
    let past = words
        .iter()
        .any(|word| PAST.contains(&word.as_str()) || VI_PAST.contains(&word.as_str()));
    let mut kept = String::new();
    let mut copied = 0;
    let mut at = 0;
    while at < words.len() {
        let Some((last, meant, vi)) = read(&words, &raw, at, today, past, told) else {
            at += 1;
            continue;
        };
        let told = match meant {
            Meant::Day(day) => day_told(day, vi),
            Meant::Span(from, to) => {
                format!("{}–{}", day_told(from, vi), day_told(to, vi))
            }
            // Its words are skipped, none dated alone.
            Meant::AsSaid => {
                at = last + 1;
                continue;
            }
        };
        let end = spans[last].1;
        if !text[end..].trim_start().starts_with('(') {
            kept.push_str(&text[copied..end]);
            kept.push_str(&format!(" ({told})"));
            copied = end;
        }
        at = last + 1;
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    kept.push_str(&text[copied..]);
    Cow::Owned(kept)
}

/// The phrase starting at word `at`, if one is dated: its last word's
/// index, what it means said on `today`, and whether it is Vietnamese.
fn read(
    words: &[String],
    raw: &[&str],
    at: usize,
    today: i64,
    past: bool,
    told: bool,
) -> Option<(usize, Meant, bool)> {
    let word = |k: usize| words.get(k).map(String::as_str);
    // Days after Monday; 1970-01-01 was a Thursday.
    let weekday = (today + 3).rem_euclid(7);
    let monday = today - weekday;
    let ahead = |days: i64| Meant::Day(today + days);
    // A weekday 1 to 7 days on.
    let coming = |day: i64| ahead((day - weekday - 1).rem_euclid(7) + 1);
    let english = |k: usize| {
        let named = word(k)?;
        WEEKDAYS
            .iter()
            .position(|name| *name == named)
            .map(|day| day as i64)
    };
    // "a week tomorrow" and its kin, by either rules, before "tomorrow",
    // "today" and "on W" alone ([`weeks_on`]).
    if let Some((last, day)) = weeks_on(words, at, today) {
        return Some((last, day.map_or(Meant::AsSaid, Meant::Day), false));
    }
    Some(
        match (word(at)?, word(at + 1), word(at + 2), word(at + 3)) {
            ("the", Some("day"), Some("after"), Some("tomorrow")) => (at + 3, ahead(2), false),
            ("day", Some("after"), Some("tomorrow"), _) => (at + 2, ahead(2), false),
            // Before "yesterday", by either rules: two days back, never one.
            ("the", Some("day"), Some("before"), Some("yesterday")) => (at + 3, ahead(-2), false),
            ("day", Some("before"), Some("yesterday"), _) => (at + 2, ahead(-2), false),
            ("tomorrow", ..) => (at, ahead(1), false),
            ("today" | "tonight", ..) => (at, ahead(0), false),
            ("yesterday", ..) => (at, ahead(-1), false),
            ("this", Some("weekend"), ..) => (at + 1, Meant::Span(monday + 5, monday + 6), false),
            ("next", Some("week"), ..) => (at + 1, Meant::Span(monday + 7, monday + 13), false),
            ("in", Some(count), Some("day" | "days"), _) if told => {
                (at + 2, ahead(number(count)?), false)
            }
            (count, Some("day" | "days"), Some("ago"), _) if told => {
                (at + 2, ahead(-number(count)?), false)
            }
            ("next", ..) => {
                let day = english(at + 1)?;
                let days = if told {
                    (day - weekday).rem_euclid(7) + 7
                } else {
                    (day - weekday - 1).rem_euclid(7) + 8
                };
                (at + 1, ahead(days), false)
            }
            ("last", ..) if told => {
                let day = english(at + 1)?;
                (at + 1, ahead((day - weekday).rem_euclid(7) - 7), false)
            }
            ("this", ..) if !past => {
                let day = english(at + 1)?;
                (at + 1, ahead((day - weekday).rem_euclid(7)), false)
            }
            ("on", ..) if !past => (at + 1, coming(english(at + 1)?), false),
            ("ngày", Some("mai"), ..) => (at + 1, ahead(1), true),
            ("ngày", Some("kia"), ..) => (at + 1, ahead(2), true),
            ("hôm" | "tối", Some("nay"), ..) => (at + 1, ahead(0), true),
            ("hôm", Some("qua"), ..) => (at + 1, ahead(-1), true),
            ("mai", ..) if raw[at] == "mai" && mai_is_tomorrow(words, at) => (at, ahead(1), true),
            ("cuối", Some("tuần"), Some("này"), _) => {
                (at + 2, Meant::Span(monday + 5, monday + 6), true)
            }
            ("tuần", Some("sau" | "tới"), ..) => {
                (at + 1, Meant::Span(monday + 7, monday + 13), true)
            }
            ("tuần", Some("này"), ..) => (at + 1, Meant::Span(monday, monday + 6), true),
            ("thứ", Some(named), ..) | ("chủ", Some(named), ..) => {
                let day = if word(at) == Some("chủ") {
                    (named == "nhật").then_some(6)?
                } else {
                    VI_WEEKDAYS.iter().find(|(name, _)| *name == named)?.1
                };
                match (word(at + 2), word(at + 3)) {
                    (Some("tuần"), Some("sau" | "tới")) => {
                        (at + 3, Meant::Day(monday + 7 + day), true)
                    }
                    (Some("tuần"), Some("này")) => (at + 3, Meant::Day(monday + day), true),
                    (Some("này"), _) => (at + 2, Meant::Day(monday + day), true),
                    _ if !past && at.checked_sub(1).and_then(word) == Some("vào") => {
                        (at + 1, coming(day), true)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        },
    )
}

/// British "a week tomorrow", "a fortnight from today", "two weeks on
/// Friday" starting at word `at` of lower-cased `words`, said on `today`.
/// The weeks: "a week", "a fortnight" (two weeks), N weeks ([`number`]);
/// and, never dated, "a few", "a couple of", "few", "several" or "many"
/// weeks. Dated only when followed by exactly "tomorrow", "today", "from
/// tomorrow", "from today" or "on" a weekday (1 to 7 days on, as "on W"),
/// that many weeks after the day named, in a line with no past in it
/// ([`said_as_past`]). Anything else, a word not in that set after the
/// weeks ("a week yesterday", "a week last Friday", "a week from now", "a
/// week later") or a past line ("Mum had her op a week today"), leaves the
/// phrase as said, no day, with the day word that follows it within
/// [`WEEKS_REACH`] words ("a week before Friday"), so no later rule dates
/// that day word alone. Its last word's index and the day, if dated. The
/// one reading of these words for a keep's and a told line's dates
/// ([`read`]) and a kept fact's day (`on::names_the_day`), so `on` is the
/// day the text is dated with.
pub(super) fn weeks_on<S: AsRef<str>>(
    words: &[S],
    at: usize,
    today: i64,
) -> Option<(usize, Option<i64>)> {
    let word = |k: usize| words.get(k).map(AsRef::as_ref);
    let (weeks, head) = match (word(at)?, word(at + 1), word(at + 2), word(at + 3)) {
        ("a", Some("week"), ..) => (Some(1), at + 1),
        ("a", Some("fortnight"), ..) => (Some(2), at + 1),
        ("a", Some("few" | "couple"), Some("weeks"), _) => (None, at + 2),
        ("a", Some("couple"), Some("of"), Some("weeks")) => (None, at + 3),
        ("few" | "several" | "many", Some("weeks"), ..) => (None, at + 1),
        (count, Some("week" | "weeks"), ..) => (Some(number(count)?), at + 1),
        _ => return None,
    };
    let weekday = (today + 3).rem_euclid(7);
    let named = match (weeks, word(head + 1), word(head + 2)) {
        (Some(_), Some("tomorrow"), _) => Some((head + 1, today + 1)),
        (Some(_), Some("today"), _) => Some((head + 1, today)),
        (Some(_), Some("from"), Some("tomorrow")) => Some((head + 2, today + 1)),
        (Some(_), Some("from"), Some("today")) => Some((head + 2, today)),
        (Some(_), Some("on"), Some(day)) => {
            WEEKDAYS.iter().position(|name| *name == day).map(|day| {
                (
                    head + 2,
                    today + (day as i64 - weekday - 1).rem_euclid(7) + 1,
                )
            })
        }
        _ => None,
    };
    match (named, weeks) {
        (Some((last, day)), Some(weeks)) if !said_as_past(words) => {
            Some((last, Some(day + 7 * weeks)))
        }
        (Some((last, _)), _) => Some((last, None)),
        // As said, with the day word it is said against.
        (None, _) => {
            let last = (head + 1..=head + WEEKS_REACH)
                .rev()
                .find(|&k| word(k).is_some_and(is_day_word))
                .unwrap_or(head);
            Some((last, None))
        }
    }
}

/// How many words after an undated "a week" its day word may come and
/// still be left as said with it ("a week after the dinner on Friday").
/// ponytail: a fixed reach, not a clause parse; a day word further on is
/// read on its own.
const WEEKS_REACH: usize = 5;

/// A word that names a day on its own: today, tonight, tomorrow,
/// yesterday, weekend, or a weekday (or its plural).
fn is_day_word(word: &str) -> bool {
    matches!(
        word,
        "today" | "tonight" | "tomorrow" | "yesterday" | "weekend"
    ) || WEEKDAYS
        .iter()
        .any(|name| word == *name || word.strip_suffix('s') == Some(*name))
}

/// Whether a line speaks of a time gone by, anywhere in it: a past word
/// ([`PAST`]: last, ago, yesterday, was, had, did, went, ...), one of
/// [`WEEKS_PAST`] (been, since, a past verb heard), or a word ending in
/// "ed" ("moved", "booked") that is not one of [`NOT_PAST_ED`].
/// ponytail: word lists and the "-ed" ending, no grammar; a line it
/// wrongly calls past only goes undated.
fn said_as_past<S: AsRef<str>>(words: &[S]) -> bool {
    words.iter().map(AsRef::as_ref).any(|word| {
        PAST.contains(&word)
            || WEEKS_PAST.contains(&word)
            || (word.len() >= 4 && word.ends_with("ed") && !NOT_PAST_ED.contains(&word))
    })
}

/// Past words beside [`PAST`] that leave a week phrase as said: "since",
/// "been", common irregular past verbs, and the halves "didn", "wasn",
/// "weren", "hadn" of "didn't" and the like.
const WEEKS_PAST: &[&str] = &[
    "since", "been", "came", "got", "told", "said", "left", "took", "gave", "made", "found",
    "felt", "heard", "knew", "thought", "bought", "brought", "caught", "ran", "sat", "slept",
    "spent", "sent", "began", "broke", "fell", "flew", "forgot", "kept", "lost", "paid", "wrote",
    "ate", "drove", "spoke", "stood", "woke", "became", "held", "didn", "wasn", "weren", "hadn",
];

/// Words ending in "ed" that are no past verb: "need", "speed", names.
const NOT_PAST_ED: &[&str] = &[
    "need", "feed", "seed", "speed", "weed", "bleed", "breed", "proceed", "exceed", "succeed",
    "indeed", "hundred", "fred", "ahmed", "mohammed",
];

/// A count of days or weeks as said: 1 to 60 in digits, or one to ten in
/// words.
fn number(word: &str) -> Option<i64> {
    const WORDS: [&str; 10] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    match word.parse::<i64>() {
        Ok(count) => (1..=60).contains(&count).then_some(count),
        Err(_) => WORDS
            .iter()
            .position(|named| *named == word)
            .map(|at| at as i64 + 1),
    }
}

/// Whether a bare lower-case "mai" (not after "ngày") means tomorrow.
/// Speech-to-text writes a name in lower case too, and "mai mốt" is "some
/// day", so only a clear time position counts: after a time of day ("sáng
/// mai", tomorrow morning), or before a speaker's pronoun or "nhé"/"nha"
/// ("mai tôi đi khám", tomorrow I see the doctor; "mai nhé", tomorrow,
/// okay), and never after a name marker ("chị mai", "với mai", sister Mai,
/// with Mai). Anything else, "mai mốt" and "mai đi" included, is left as
/// said.
fn mai_is_tomorrow(words: &[String], at: usize) -> bool {
    let before = at.checked_sub(1).map(|k| words[k].as_str());
    let after = words.get(at + 1).map(String::as_str);
    let any = |word: Option<&str>, list: &[&str]| word.is_some_and(|word| list.contains(&word));
    !any(before, MAI_NAMED) && (any(before, MAI_TIME_OF_DAY) || any(after, MAI_FOLLOWED))
}

/// Words before a name ("chị mai", "với mai"): older sister, older
/// brother, younger sibling, friend, aunt, uncle, grandparents, little
/// one, grandchild, child; with, of, for; meet, call, ask, message;
/// named, is.
const MAI_NAMED: &[&str] = &[
    "chị", "anh", "em", "bạn", "cô", "chú", "bác", "bà", "ông", "bé", "cháu", "con", "với", "của",
    "cho", "gặp", "gọi", "hỏi", "nhắn", "tên", "là",
];

/// Times of day before "mai": morning, noon, afternoon, evening, night.
const MAI_TIME_OF_DAY: &[&str] = &["sáng", "trưa", "chiều", "tối", "đêm"];

/// Words after "mai": a speaker's pronoun (I, we, younger one, older
/// sister, child) or "okay". "anh" is left out: "Mai Anh" is a common
/// given name.
const MAI_FOLLOWED: &[&str] = &[
    "tôi", "mình", "tớ", "tao", "em", "chị", "con", "chúng", "bọn", "nhé", "nha", "nhá",
];

/// A day as the keep's language writes it: "Thu 3 Dec", "thứ Năm 3/12".
fn day_told(day: i64, vi: bool) -> String {
    let (_, month, date) = crate::local_time::civil(day);
    if vi {
        return format!(
            "{} {date}/{month}",
            VI_DAYS[(day + 3).rem_euclid(7) as usize]
        );
    }
    // "Thursday 3 December", shortened.
    let said = crate::local_time::day_said(day);
    let (weekday, month) = (
        crate::local_time::weekday(day),
        said.rsplit(' ').next().unwrap_or_default(),
    );
    format!(
        "{} {date} {}",
        weekday.get(..3).unwrap_or(weekday),
        month.get(..3).unwrap_or(month)
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Wednesday 2 December 2026, 10:00 at UTC+7 (03:00 UTC).
    fn now() -> u64 {
        let day = crate::local_time::day_of("2026-12-02").unwrap() as u64;
        (day * 86_400 + 3 * 3_600) * 1_000
    }

    fn zone() -> LocalTime {
        LocalTime::Offset(7 * 60)
    }

    /// Said on Wednesday 2 December 2026 at the lamp (UTC+7): this week is
    /// Monday 30 November to Sunday 6 December, next week 7 to 13 December.
    const TABLE: &[(&str, &str)] = &[
        // English.
        (
            "Doctor's appointment tomorrow.",
            "Doctor's appointment tomorrow (Thu 3 Dec).",
        ),
        (
            "Tomorrow I fly to Hanoi",
            "Tomorrow (Thu 3 Dec) I fly to Hanoi",
        ),
        ("Pay the rent today", "Pay the rent today (Wed 2 Dec)"),
        ("Call mum tonight", "Call mum tonight (Wed 2 Dec)"),
        (
            "Flies out the day after tomorrow",
            "Flies out the day after tomorrow (Fri 4 Dec)",
        ),
        (
            "Met Lan yesterday at the cafe",
            "Met Lan yesterday (Tue 1 Dec) at the cafe",
        ),
        ("Dentist this Friday", "Dentist this Friday (Fri 4 Dec)"),
        ("Dentist next Friday", "Dentist next Friday (Fri 11 Dec)"),
        (
            "Sister's wedding is on Saturday",
            "Sister's wedding is on Saturday (Sat 5 Dec)",
        ),
        // A weekday named on that very day is the next one.
        (
            "Team meeting is on Wednesday",
            "Team meeting is on Wednesday (Wed 9 Dec)",
        ),
        (
            "Hiking this weekend",
            "Hiking this weekend (Sat 5 Dec–Sun 6 Dec)",
        ),
        ("Exams next week", "Exams next week (Mon 7 Dec–Sun 13 Dec)"),
        // Vietnamese, an intentional non-ASCII case: "dental check-up
        // tomorrow", "tomorrow (I) go to Da Lat", "meeting today",
        // "dinner with mum tonight", "flying the day after tomorrow", "met
        // Lan yesterday", "meeting Friday next week", "hand in the essay
        // Monday this week", "go to the market on Sunday", "outing this
        // weekend", "exams next week".
        ("Khám răng ngày mai", "Khám răng ngày mai (thứ Năm 3/12)"),
        ("Họp hôm nay", "Họp hôm nay (thứ Tư 2/12)"),
        (
            "Ăn tối với mẹ tối nay",
            "Ăn tối với mẹ tối nay (thứ Tư 2/12)",
        ),
        ("Bay ngày kia", "Bay ngày kia (thứ Sáu 4/12)"),
        ("Gặp Lan hôm qua", "Gặp Lan hôm qua (thứ Ba 1/12)"),
        (
            "Họp thứ sáu tuần sau",
            "Họp thứ sáu tuần sau (thứ Sáu 11/12)",
        ),
        (
            "Nộp bài thứ hai tuần này",
            "Nộp bài thứ hai tuần này (thứ Hai 30/11)",
        ),
        ("Đi chợ vào chủ nhật", "Đi chợ vào chủ nhật (Chủ nhật 6/12)"),
        (
            "Đi chơi cuối tuần này",
            "Đi chơi cuối tuần này (thứ Bảy 5/12–Chủ nhật 6/12)",
        ),
        ("Thi tuần sau", "Thi tuần sau (thứ Hai 7/12–Chủ nhật 13/12)"),
        // A bare lower-case "mai" in a clear time position: "meeting
        // tomorrow morning", "tomorrow I go to the doctor", "call back
        // tomorrow, okay".
        ("sáng mai họp", "sáng mai (thứ Năm 3/12) họp"),
        ("mai tôi đi khám", "mai (thứ Năm 3/12) tôi đi khám"),
        ("gọi lại mai nhé", "gọi lại mai (thứ Năm 3/12) nhé"),
    ];

    /// Left exactly as said: no relative day word, an unclear one, a name
    /// or an ordinal that only looks like one, a weekday in a past line,
    /// and one already dated.
    const UNCHANGED: &[&str] = &[
        "Her favourite colour is violet.",
        "Call the plumber soon",
        "Will do it later",
        "Wants to visit Japan some day",
        // "about to go to Hue", "call back in a moment" (unclear).
        "Sắp đi Huế",
        "Lát nữa gọi lại",
        // "Mai likes tea": Mai is a name, not "tomorrow".
        "Mai thích trà",
        // "some day (I'll) go to Da Lat": "mai mốt" is "some day", not
        // "tomorrow".
        "mai mốt đi Đà Lạt",
        // A name the speech-to-text wrote in lower case: "call (older
        // sister) Mai", "go eat with Mai", "Mai said (she) is busy", "Mai
        // goes to Da Lat" (unsure, so left as said).
        "gọi cho chị mai",
        "đi ăn với mai",
        "mai nói là bận",
        "mai đi Đà Lạt",
        // "the second child is called Bin": "thứ hai" as an ordinal.
        "Con thứ hai tên Bin",
        "Went to the dentist on Friday",
        "Doctor's appointment tomorrow (Thu 3 Dec).",
        // "next" and "last" before no weekday, and a count of days that is
        // no clear number.
        "See you next time",
        "Next up is the quiz",
        "The last time we spoke",
        "Back in a few days",
        "In the days ago of old",
    ];

    #[test]
    fn relative_day_words_get_their_date_in_the_keeps_own_language() {
        let zone = zone();
        for (said, kept) in TABLE {
            assert_eq!(
                keep_text(said, true, now(), Some(&zone), Rules::Keep),
                *kept,
                "{said}"
            );
        }
    }

    #[test]
    fn a_keep_with_no_clear_relative_day_word_is_byte_identical() {
        let zone = zone();
        for said in UNCHANGED {
            assert!(
                matches!(keep_text(said, true, now(), Some(&zone), Rules::Keep), Cow::Borrowed(kept) if kept == *said),
                "{said}"
            );
        }
    }

    #[test]
    fn off_every_keep_is_byte_identical() {
        let zone = zone();
        for said in TABLE
            .iter()
            .map(|(said, _)| *said)
            .chain(UNCHANGED.iter().copied())
        {
            assert!(
                matches!(keep_text(said, false, now(), Some(&zone), Rules::Keep), Cow::Borrowed(kept) if kept == said),
                "{said}"
            );
        }
    }

    /// A told line's words beyond a keep's, said on Wednesday 2 December
    /// 2026 at the lamp (UTC+7), with "next W" said on a W a week on.
    const TOLD_TABLE: &[(&str, &str)] = &[
        (
            "Team call next Wednesday",
            "Team call next Wednesday (Wed 9 Dec)",
        ),
        ("Saw Tess last Friday", "Saw Tess last Friday (Fri 27 Nov)"),
        ("Swam last Wednesday", "Swam last Wednesday (Wed 25 Nov)"),
        (
            "Met Lan the day before yesterday",
            "Met Lan the day before yesterday (Mon 30 Nov)",
        ),
        (
            "Eye test a week tomorrow",
            "Eye test a week tomorrow (Thu 10 Dec)",
        ),
        ("Flight in 3 days", "Flight in 3 days (Sat 5 Dec)"),
        (
            "Started the course two days ago",
            "Started the course two days ago (Mon 30 Nov)",
        ),
        ("Dentist next Friday", "Dentist next Friday (Fri 11 Dec)"),
        (
            "Team call next Wednesday",
            "Team call next Wednesday (Wed 9 Dec)",
        ),
    ];

    #[test]
    fn a_told_line_gets_its_own_words_dated_too() {
        let zone = zone();
        for (said, read) in TOLD_TABLE {
            assert_eq!(told_text(said, true, now(), Some(&zone)), *read, "{said}");
        }
        // Every keep's dating reads a told line the same way.
        for (said, kept) in TABLE {
            assert_eq!(told_text(said, true, now(), Some(&zone)), *kept, "{said}");
        }
        for said in UNCHANGED {
            assert!(
                matches!(told_text(said, true, now(), Some(&zone)), Cow::Borrowed(read) if read == *said),
                "{said}"
            );
        }
    }

    /// With `LAMP_TOLD_DATES` off a keep is dated exactly as #9377 dated
    /// it: "next W" said on a W stays 14 days on, and "last W", "in N days"
    /// and "N days ago" stay as said. "The day before yesterday" and "a
    /// week tomorrow" are dated by either rules (they were dated as
    /// "yesterday" and "tomorrow"). On, a keep reads "next W" as a told
    /// line does.
    #[test]
    fn with_the_told_switch_off_a_keep_keeps_the_9377_rules() {
        let zone = zone();
        let friday = said_on("2026-11-27");
        assert_eq!(
            keep_text(
                "Dentist next Friday",
                true,
                friday,
                Some(&zone),
                Rules::Told
            ),
            "Dentist next Friday (Fri 4 Dec)"
        );
        assert_eq!(
            keep_text(
                "Dentist next Friday",
                true,
                friday,
                Some(&zone),
                Rules::Keep
            ),
            "Dentist next Friday (Fri 11 Dec)"
        );
        assert_eq!(
            keep_text(
                "Team call next Wednesday",
                true,
                now(),
                Some(&zone),
                Rules::Keep
            ),
            "Team call next Wednesday (Wed 16 Dec)"
        );
        for said in [
            "Saw Tess last Friday",
            "Swam last Wednesday",
            "Eye test a week",
            "Flight in 3 days",
            "Started the course two days ago",
        ] {
            assert!(
                matches!(keep_text(said, true, now(), Some(&zone), Rules::Keep), Cow::Borrowed(kept) if kept == said),
                "{said}"
            );
        }
        assert_eq!(
            keep_text(
                "Met Lan the day before yesterday",
                true,
                now(),
                Some(&zone),
                Rules::Keep
            ),
            "Met Lan the day before yesterday (Mon 30 Nov)"
        );
        assert_eq!(
            keep_text(
                "Eye test a week tomorrow",
                true,
                now(),
                Some(&zone),
                Rules::Keep
            ),
            "Eye test a week tomorrow (Thu 10 Dec)"
        );
    }

    /// A keep's "the day before yesterday", with or without "the", is two
    /// days back, and "a week tomorrow" and its kin N weeks after the day
    /// named, by either rules: never "yesterday"'s, "tomorrow"'s, "today"'s
    /// or "on W"'s day alone.
    #[test]
    fn a_keep_dates_day_before_yesterday_and_a_week_tomorrow_by_either_rules() {
        let zone = zone();
        for rules in [Rules::Keep, Rules::Told] {
            for (said, kept) in [
                (
                    "Met Lan the day before yesterday",
                    "Met Lan the day before yesterday (Mon 30 Nov)",
                ),
                (
                    "Paid the rent day before yesterday.",
                    "Paid the rent day before yesterday (Mon 30 Nov).",
                ),
                (
                    "Eye test a week tomorrow",
                    "Eye test a week tomorrow (Thu 10 Dec)",
                ),
                ("Review a week today", "Review a week today (Wed 9 Dec)"),
                (
                    "Eye test a week from tomorrow",
                    "Eye test a week from tomorrow (Thu 10 Dec)",
                ),
                (
                    "Review a week from today",
                    "Review a week from today (Wed 9 Dec)",
                ),
                (
                    "Visa ready two weeks tomorrow",
                    "Visa ready two weeks tomorrow (Thu 17 Dec)",
                ),
                ("Exam two weeks today", "Exam two weeks today (Wed 16 Dec)"),
                (
                    "Party a week on Friday",
                    "Party a week on Friday (Fri 11 Dec)",
                ),
                // Said on a Wednesday, "on Wednesday" is the next one.
                (
                    "Choir a week on Wednesday",
                    "Choir a week on Wednesday (Wed 16 Dec)",
                ),
                (
                    "Move two weeks on Monday",
                    "Move two weeks on Monday (Mon 21 Dec)",
                ),
                // A fortnight is two weeks.
                (
                    "Results a fortnight today",
                    "Results a fortnight today (Wed 16 Dec)",
                ),
                (
                    "Results a fortnight tomorrow",
                    "Results a fortnight tomorrow (Thu 17 Dec)",
                ),
                (
                    "Results a fortnight from today",
                    "Results a fortnight from today (Wed 16 Dec)",
                ),
                (
                    "Results a fortnight from tomorrow",
                    "Results a fortnight from tomorrow (Thu 17 Dec)",
                ),
                (
                    "Gig a fortnight on Friday",
                    "Gig a fortnight on Friday (Fri 18 Dec)",
                ),
            ] {
                assert_eq!(keep_text(said, true, now(), Some(&zone), rules), kept);
            }
        }
    }

    /// A week phrase it cannot date is left as said, with the day word said
    /// against it, by either rules and read back alike: any word after the
    /// weeks but "tomorrow", "today", "from tomorrow", "from today" or "on"
    /// a weekday, a count that is no number ("a few", "a couple of",
    /// "several"), and any line with a past in it, before or after the
    /// phrase ("Mum had her op a week today"). Never dated a week on, nor
    /// as its day word alone.
    pub(crate) const WEEKS_AS_SAID: &[&str] = &[
        // Any other word after the weeks.
        "Dentist a week yesterday",
        "Dinner a week tonight",
        "Dentist a week last Friday",
        "Dentist a week this Friday",
        "Dentist a week next Monday",
        "Dentist a week Monday",
        "Dentist a week this weekend",
        "See you a week later",
        "See you a week back",
        "See you a week from now",
        "Dentist a week after Friday",
        "Dentist a week before Saturday",
        "Dentist a week after tomorrow",
        "Dentist a week from Monday",
        "Dentist a week on the Friday",
        "Visa two weeks yesterday",
        "Dinner a fortnight tonight",
        "Gig a fortnight next Friday",
        // A count that is no number.
        "Results a few weeks tomorrow",
        "Results a couple of weeks tomorrow",
        "Results a couple weeks today",
        "Results several weeks on Friday",
        // A past in the line, before or after.
        "It's been a week today",
        "It was two weeks on Friday",
        "Last saw him a week tomorrow",
        "It's a week today since we met",
        "It'll be a week tomorrow since the op",
        "It's a fortnight today since the move",
        "A week ago today we moved",
        "Two weeks ago tomorrow",
        "Mum had her op a week today",
        "We moved in a week on Friday",
        "A week today I started the new job",
        "A fortnight on Friday we went to Rome",
        "She didn't ring a week tomorrow",
    ];

    #[test]
    fn a_week_phrase_it_cannot_date_is_left_as_said() {
        let zone = zone();
        for said in WEEKS_AS_SAID {
            for rules in [Rules::Keep, Rules::Told] {
                assert!(
                    matches!(keep_text(said, true, now(), Some(&zone), rules), Cow::Borrowed(kept) if kept == *said),
                    "{said}"
                );
            }
            assert!(
                matches!(told_text(said, true, now(), Some(&zone)), Cow::Borrowed(read) if read == *said),
                "{said}"
            );
        }
    }

    /// The words a told line is compared by are the stored line's: the
    /// dates put in are taken out again, other text is left.
    #[test]
    fn undated_takes_out_only_the_dates_put_in() {
        let zone = zone();
        for said in [
            "my lab refresher is next Friday at nine",
            "Hiking this weekend, then exams next week",
            "Họp thứ sáu tuần sau",
            "See you (maybe) next time",
            "No dates here",
        ] {
            let read = told_text(said, true, now(), Some(&zone));
            assert_eq!(undated(&read), said, "{read}");
        }
    }

    /// 10:00 at UTC+7 on `date`.
    fn said_on(date: &str) -> u64 {
        let day = crate::local_time::day_of(date).unwrap() as u64;
        (day * 86_400 + 3 * 3_600) * 1_000
    }

    /// A told line read back is dated from the day it was said, not the
    /// day it is read: the corpus misses of 5 Dec, where "next Friday" was
    /// read back a week late and "yesterday" as the day it was told.
    #[test]
    fn a_told_line_is_dated_from_the_day_it_was_said() {
        let zone = zone();
        for (said, on, read) in [
            // Thursday 26 November: the coming Friday is tomorrow, so
            // "next Friday" is the one after it.
            (
                "my lab refresher is next Friday at nine",
                "2026-11-26",
                "my lab refresher is next Friday (Fri 4 Dec) at nine",
            ),
            // Friday 27 November: the coming Friday is today, so "next
            // Friday" is a week on.
            (
                "my lab refresher is next Friday at nine",
                "2026-11-27",
                "my lab refresher is next Friday (Fri 4 Dec) at nine",
            ),
            (
                "I bumped into Tess at the market yesterday.",
                "2026-11-30",
                "I bumped into Tess at the market yesterday (Sun 29 Nov).",
            ),
        ] {
            assert_eq!(
                told_text(said, true, said_on(on), Some(&zone)),
                read,
                "{said} on {on}"
            );
        }
        let next_time = "Let's pick it up next time.";
        assert!(matches!(
            told_text(next_time, true, said_on("2026-11-26"), Some(&zone)),
            Cow::Borrowed(read) if read == next_time
        ));
        // Off, as the store has it.
        let said = "my lab refresher is next Friday at nine";
        assert!(matches!(
            told_text(said, false, said_on("2026-11-26"), Some(&zone)),
            Cow::Borrowed(read) if read == said
        ));
    }

    /// The day is the lamp's local one: 20:00 UTC on 2 December is already
    /// 3 December at UTC+7.
    #[test]
    fn the_day_is_the_lamps_local_day() {
        let late = now() + 17 * 3_600 * 1_000;
        assert_eq!(
            keep_text("Dentist tomorrow", true, late, Some(&zone()), Rules::Keep),
            "Dentist tomorrow (Fri 4 Dec)"
        );
        assert_eq!(
            keep_text("Dentist tomorrow", true, late, None, Rules::Keep),
            "Dentist tomorrow (Thu 3 Dec)"
        );
    }
}
