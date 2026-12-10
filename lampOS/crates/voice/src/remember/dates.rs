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
//! `at_unix_ms`, so "yesterday" said on Monday 30 November reads
//! "yesterday (Sun 29 Nov)" on any later day.
//!
//! Only clear words are dated, matched whole and without case:
//! - English: today, tonight, tomorrow, the day after tomorrow, yesterday,
//!   the day before yesterday; "this", "next" or "on" before a weekday;
//!   this weekend; next week. With `LAMP_TOLD_DATES` on ([`Rules::Told`]),
//!   a keep's and a told line's alike: also "N days ago", N 1 to 60 in
//!   digits or one to ten in words (English only), left as said after an
//!   earlier day word in the line ("Yesterday Tess told me she flew in
//!   three days ago"). "in N days" and weekdays ("next W", "last W",
//!   "this W") are #9377's by either rules (#9959). A phrase of weeks ("a
//!   week tomorrow", "once a week, on Friday") has no rule of its own, and
//!   a line with a unit longer than a day (week, fortnight, month,
//!   quarter, year, decade) is read by #9377's rules alone,
//!   `LAMP_TOLD_DATES` on or off ([`says_other_unit`], #9959). With
//!   [`WEEK_AS_SAID_ENVIRONMENT`] on, by either rules, a phrase right
//!   after a count of weeks ("a week tomorrow", "two weeks on Friday", "a
//!   fortnight today") is left as said, never dated as its bare day word
//!   ([`week_led`], #9959).
//! - Vietnamese: hôm nay, tối nay, ngày mai, a bare lower-case "mai" only
//!   in a clear time position ("sáng mai", "mai tôi ...", "mai nhé"; never
//!   "mai mốt", some day, nor a name: "chị mai", "với mai"), ngày kia, hôm
//!   qua; "thứ hai" to "thứ bảy" and "chủ nhật" followed by "tuần sau",
//!   "tuần tới", "tuần này" or "này", or after "vào" (bare, "thứ hai" is
//!   also "second"); cuối tuần này; tuần sau, tuần tới, tuần này.
//!
//! The weekday rules, with W the weekday named:
//! - "this W": the W today or within 6 days on (0 to 6).
//! - "next W": 8 to 14 days on; said on a Friday, "next Friday" is 14
//!   days on, as `on::names_the_day` reads a kept fact's `on`.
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

/// A day phrase right after a count of weeks left as said ([`week_led`],
/// #9959): only the exact value `on`; off. The coordinator passes it to
/// the second route's worker alone.
pub const WEEK_AS_SAID_ENVIRONMENT: &str = "LAMP_MEMORY_WEEK_AS_SAID";
static WEEK_AS_SAID: OnceLock<bool> = OnceLock::new();

#[cfg(test)]
thread_local! {
    /// [`WEEK_AS_SAID_ENVIRONMENT`] for one test's own thread.
    static WEEK_AS_SAID_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether [`WEEK_AS_SAID_ENVIRONMENT`] is on in this process.
pub fn week_as_said_on() -> bool {
    #[cfg(test)]
    if WEEK_AS_SAID_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    *WEEK_AS_SAID
        .get_or_init(|| std::env::var(WEEK_AS_SAID_ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// [`week_as_said_on`] on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_week_as_said_for_test(on: bool) {
    WEEK_AS_SAID_FOR_TEST.with(|cell| cell.set(on));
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
/// unchanged, so `LAMP_KEEP_DATES` reads a keep exactly as before
/// ([`rules`]).
#[derive(Clone, Copy, PartialEq)]
pub enum Rules {
    /// #9377's: no "N days ago". "in N days", weekdays and a phrase of
    /// weeks as #9377 reads them, by either rules (#9959).
    Keep,
    /// The keep's, with "N days ago" dated.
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
/// 1970-01-01.
enum Meant {
    Day(i64),
    Span(i64, i64),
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
    let today = super::local_day(now_unix_ms, zone);
    let spans = spans(text);
    let week_as_said = week_as_said_on();
    let raw: Vec<&str> = spans.iter().map(|&(from, to)| &text[from..to]).collect();
    let words: Vec<String> = raw.iter().map(|word| word.to_lowercase()).collect();
    // A line with a unit longer than a day is read by #9377's rules alone
    // (#9959).
    let told = rules == Rules::Told && !says_other_unit(&words);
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
        let end = spans[last].1;
        // Already dated, or a phrase after a count of weeks (#9959): as said.
        let as_said = text[end..].trim_start().starts_with('(')
            || (week_as_said && week_led(text, &spans, at));
        if !as_said {
            let told = match meant {
                Meant::Day(day) => day_told(day, vi),
                Meant::Span(from, to) => {
                    format!("{}–{}", day_told(from, vi), day_told(to, vi))
                }
            };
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

/// Each word of `text`, a run of letters and digits, as its byte span.
pub(super) fn spans(text: &str) -> Vec<(usize, usize)> {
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
    spans
}

/// Whether the phrase starting at word `at` of `text` (each word's bytes
/// in `spans`) comes right after a count of weeks, only spaces between
/// the three: "a week tomorrow", "two weeks on Friday", "a fortnight
/// today", "twelve weeks next Monday" (#9959). The count is "a", a number
/// (digits to 60, one to twelve), "few", "couple" or "several". Such a
/// phrase mostly counts whole weeks from its day word, so its day word's
/// date is a week or more off; with [`WEEK_AS_SAID_ENVIRONMENT`] it is
/// left as said, which is never a wrong day (a duration from the day,
/// "off for a week tomorrow", loses its date too). Anything else is read as
/// before: a rate phrase across a comma ("once a week, tomorrow ..."), a
/// week not after a count ("a whole week tomorrow", "the week after
/// tomorrow"), "a week from tomorrow" and "tomorrow week".
pub(super) fn week_led(text: &str, spans: &[(usize, usize)], at: usize) -> bool {
    let word = |k: usize| text[spans[k].0..spans[k].1].to_lowercase();
    let spaced = |k: usize| {
        text[spans[k - 1].1..spans[k].0]
            .chars()
            .all(char::is_whitespace)
    };
    at >= 2
        && at < spans.len()
        && matches!(
            word(at - 1).as_str(),
            "week" | "weeks" | "fortnight" | "fortnights"
        )
        && spaced(at)
        && spaced(at - 1)
        && {
            let count = word(at - 2);
            number(&count).is_some()
                || matches!(
                    count.as_str(),
                    "a" | "eleven" | "twelve" | "few" | "couple" | "several"
                )
        }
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
    // "N days ago" after an earlier day word is someone else's day
    // ("Yesterday Tess told me she flew in three days ago"): as said.
    let earlier = words[..at].iter().any(|word| {
        matches!(word.as_str(), "yesterday" | "ago" | "last") || WEEKDAYS.contains(&word.as_str())
    });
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
            (count, Some("day" | "days"), Some("ago"), _) if told && !earlier => {
                (at + 2, ahead(-number(count)?), false)
            }
            ("next", ..) => {
                let day = english(at + 1)?;
                (at + 1, ahead((day - weekday - 1).rem_euclid(7) + 8), false)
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

/// Whether a line says a time unit longer than a day ([`OTHER_UNITS`]:
/// week, fortnight, month, quarter, year, decade, in either number,
/// hyphened or not: "week-long" is "week" and "long"; "of the month" says
/// "month"). Such a line is read by #9377's rules even with
/// `LAMP_TOLD_DATES` on: the told rules read days, and would date a phrase
/// of a longer unit by its tail ("a month and two days ago" as two days
/// ago), so it is read exactly as before #9390 (#9959). Hours and minutes
/// are no such unit: no told rule reads them.
fn says_other_unit<S: AsRef<str>>(words: &[S]) -> bool {
    words
        .iter()
        .any(|word| OTHER_UNITS.contains(&word.as_ref()))
}

/// Time units longer than a day, singular and plural.
const OTHER_UNITS: &[&str] = &[
    "week",
    "weeks",
    "fortnight",
    "fortnights",
    "month",
    "months",
    "quarter",
    "quarters",
    "year",
    "years",
    "decade",
    "decades",
];

/// A count of days as said: 1 to 60 in digits, or one to ten in words.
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
mod tests {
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

    /// A told line's words beyond a keep's ("N days ago"),
    /// and the day before yesterday, said on Wednesday 2 December 2026 at
    /// the lamp (UTC+7). Weekdays are #9377's ("next Wednesday" said on a
    /// Wednesday is 14 days on).
    const TOLD_TABLE: &[(&str, &str)] = &[
        (
            "Team call next Wednesday",
            "Team call next Wednesday (Wed 16 Dec)",
        ),
        (
            "Met Lan the day before yesterday",
            "Met Lan the day before yesterday (Mon 30 Nov)",
        ),
        (
            "Started the course two days ago",
            "Started the course two days ago (Mon 30 Nov)",
        ),
        ("Dentist next Friday", "Dentist next Friday (Fri 11 Dec)"),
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
    /// it: "next W" said on a W stays 14 days on, by either rules, and the
    /// told rules' words stay as said. "The day before yesterday" is two
    /// days back by either rules; "a week tomorrow" dates its "tomorrow",
    /// as #9377 does.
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
            "Dentist next Friday (Fri 11 Dec)"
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
            "Eye test a week tomorrow (Thu 3 Dec)"
        );
    }

    /// A keep's "the day before yesterday", with or without "the", is two
    /// days back by either rules, never "yesterday"'s one day.
    #[test]
    fn a_keep_dates_the_day_before_yesterday_two_days_back() {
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
            ] {
                assert_eq!(keep_text(said, true, now(), Some(&zone), rules), kept);
            }
        }
    }

    /// Every week phrasing, said Wednesday 2 December 2026 at UTC+7, as
    /// lamp-voice at 5743dcbaa7 (before #9390) dates it and the days from
    /// that day `on::names_the_day` names for it: the Reviewer-lead's 43 on
    /// #9630, rate phrases ("once a week, tomorrow ...") and the forms
    /// tried there. #9390 reads every one the same, by either rules; dating
    /// a phrase of weeks is #9959.
    const AS_LAMP_VOICE: &[(&str, &str, &[i64])] = &[
        (
            "Eye test a week tomorrow",
            "Eye test a week tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Review a week today",
            "Review a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Party a week on Friday",
            "Party a week on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "Gig a fortnight on Friday",
            "Gig a fortnight on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "Visa ready 3 weeks tomorrow",
            "Visa ready 3 weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Dentist a week yesterday",
            "Dentist a week yesterday (Tue 1 Dec)",
            &[],
        ),
        (
            "See you a week tonight",
            "See you a week tonight (Wed 2 Dec)",
            &[0],
        ),
        ("Dentist a week Monday", "Dentist a week Monday", &[5]),
        (
            "Dentist a week next Tuesday",
            "Dentist a week next Tuesday (Tue 15 Dec)",
            &[13],
        ),
        ("See you in a week or so", "See you in a week or so", &[]),
        (
            "Dentist a week from Friday",
            "Dentist a week from Friday",
            &[2],
        ),
        ("See you a week back", "See you a week back", &[]),
        (
            "Party a week before Christmas",
            "Party a week before Christmas",
            &[],
        ),
        (
            "Moved in a week last Friday",
            "Moved in a week last Friday",
            &[2],
        ),
        (
            "Dinner a week this Saturday",
            "Dinner a week this Saturday (Sat 5 Dec)",
            &[3],
        ),
        (
            "We went to Leeds a week today",
            "We went to Leeds a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "It was a week today",
            "It was a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Mum had her op a week today",
            "Mum had her op a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Did it a week today",
            "Did it a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "She left a week on Friday",
            "She left a week on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "Dad fell a week today",
            "Dad fell a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Results a week today, booked it ages ago",
            "Results a week today (Wed 2 Dec), booked it ages ago",
            &[0],
        ),
        (
            "We met weeks ago today",
            "We met weeks ago today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Party a week after we get back on Friday",
            "Party a week after we get back on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "Exam in two weeks, see you tomorrow",
            "Exam in two weeks, see you tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "I've booked the eye test for a week tomorrow",
            "I've booked the eye test for a week tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Eye test tomorrow week",
            "Eye test tomorrow (Thu 3 Dec) week",
            &[1],
        ),
        (
            "Party is on Friday week",
            "Party is on Friday (Fri 4 Dec) week",
            &[2],
        ),
        (
            "Results tomorrow fortnight",
            "Results tomorrow (Thu 3 Dec) fortnight",
            &[1],
        ),
        ("Party is Friday week", "Party is Friday week", &[2]),
        ("Gig Tuesday fortnight", "Gig Tuesday fortnight", &[6]),
        (
            "Due date twelve weeks tomorrow",
            "Due date twelve weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Scan eleven weeks today",
            "Scan eleven weeks today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Results couple weeks tomorrow",
            "Results couple weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Dad hurt his back a week today",
            "Dad hurt his back a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "We won the quiz a week on Friday",
            "We won the quiz a week on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "I put the deposit down a week today",
            "I put the deposit down a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Mum rang a week today",
            "Mum rang a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "We sold the car a week today",
            "We sold the car a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "I cut my hand a week today",
            "I cut my hand a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Swimming once a week, tomorrow is the first one",
            "Swimming once a week, tomorrow (Thu 3 Dec) is the first one",
            &[1],
        ),
        (
            "I take the pill once a week, today is the day",
            "I take the pill once a week, today (Wed 2 Dec) is the day",
            &[0],
        ),
        (
            "Gym twice a week, on Friday it starts",
            "Gym twice a week, on Friday (Fri 4 Dec) it starts",
            &[2],
        ),
        (
            "Two lessons a week, on Monday the first",
            "Two lessons a week, on Monday (Mon 7 Dec) the first",
            &[5],
        ),
        (
            "Party on Friday, a week tomorrow is the wedding",
            "Party on Friday (Fri 4 Dec), a week tomorrow (Thu 3 Dec) is the wedding",
            &[1, 2],
        ),
        (
            "The week after tomorrow",
            "The week after tomorrow (Thu 3 Dec)",
            &[2],
        ),
        (
            "Piano three times a week, tomorrow too",
            "Piano three times a week, tomorrow (Thu 3 Dec) too",
            &[1],
        ),
        (
            "Bins go out once a week, on Monday",
            "Bins go out once a week, on Monday (Mon 7 Dec)",
            &[5],
        ),
        (
            "Yoga every week, this Friday is the first",
            "Yoga every week, this Friday (Fri 4 Dec) is the first",
            &[2],
        ),
        (
            "Eye test a week from tomorrow",
            "Eye test a week from tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Review a week from today",
            "Review a week from today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Visa two weeks tomorrow",
            "Visa two weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Exam two weeks today",
            "Exam two weeks today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Move two weeks on Monday",
            "Move two weeks on Monday (Mon 7 Dec)",
            &[5],
        ),
        (
            "Choir a week on Wednesday",
            "Choir a week on Wednesday (Wed 9 Dec)",
            &[0, 7],
        ),
        (
            "Results a fortnight today",
            "Results a fortnight today (Wed 2 Dec)",
            &[0],
        ),
        (
            "Results a fortnight from tomorrow",
            "Results a fortnight from tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Dinner a fortnight tonight",
            "Dinner a fortnight tonight (Wed 2 Dec)",
            &[0],
        ),
        (
            "Gig a fortnight next Friday",
            "Gig a fortnight next Friday (Fri 11 Dec)",
            &[9],
        ),
        ("See you a week later", "See you a week later", &[]),
        ("See you a week from now", "See you a week from now", &[]),
        (
            "Results a few weeks tomorrow",
            "Results a few weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Results a couple of weeks tomorrow",
            "Results a couple of weeks tomorrow (Thu 3 Dec)",
            &[1],
        ),
        (
            "Results several weeks on Friday",
            "Results several weeks on Friday (Fri 4 Dec)",
            &[2],
        ),
        (
            "It's been a week today",
            "It's been a week today (Wed 2 Dec)",
            &[0],
        ),
        (
            "It's a week today since we met",
            "It's a week today (Wed 2 Dec) since we met",
            &[0],
        ),
        (
            "A week ago today we moved",
            "A week ago today (Wed 2 Dec) we moved",
            &[0],
        ),
        (
            "A week today I started the new job",
            "A week today (Wed 2 Dec) I started the new job",
            &[0],
        ),
        (
            "Dentist a week this weekend",
            "Dentist a week this weekend (Sat 5 Dec–Sun 6 Dec)",
            &[3, 4, 10, 11],
        ),
        (
            "Exams next week, dentist tomorrow",
            "Exams next week (Mon 7 Dec–Sun 13 Dec), dentist tomorrow (Thu 3 Dec)",
            &[1, 5, 6, 7, 8, 9, 10, 11],
        ),
        (
            "Off for two weeks from Monday",
            "Off for two weeks from Monday",
            &[5],
        ),
    ];

    /// Week phrasings the told rules would date by their tail: kept as said
    /// by either rules.
    const WEEKS_TOLD_AS_SAID: &[&str] = &[
        "A week and two days ago",
        "Two weeks ago Tuesday",
        "In a week and a half",
        "Back in a fortnight and 3 days",
        "Saw him a week last Friday",
        "Week-long course in 3 days",
    ];

    /// Every pattern a told rule could read (N days ago; in N days, which it
    /// leaves to #9377) with each
    /// modifier it could misread (a unit longer than a day, "of the month",
    /// a past verb, "and a half", "before", "after"), and every weekday
    /// form (last, next, this W, which the told rules leave to #9377). The
    /// told rules read each exactly as #9377's do.
    const TOLD_AS_BASE: &[&str] = &[
        // in N days, said ahead or not: #9377's (#9959).
        "Flight in 3 days",
        "Flight in 3 days' time",
        "Need it in 3 days",
        "The car will be fixed in 3 days",
        "Booked it, gonna fly in 3 days",
        "Finished packing, going to leave in 2 days",
        "Moved out, I'll be back in 3 days",
        "Be back refreshed in 3 days",
        "Shall be finished in 3 days",
        "Red car in 3 days",
        "Parcels usually arrive in 3 days",
        "I hurt my back in 3 days",
        // N days ago after an earlier day word: someone else's day.
        "Yesterday Tess told me she flew in three days ago",
        "On Monday she said she left two days ago",
        "I did the course in 3 days",
        "Finished the book in 2 days",
        "Built the shed in 3 days",
        "Mum got better in 3 days",
        "Back in a month and 3 days",
        "Due in a year and 2 days",
        "Results in a quarter and 5 days",
        "Done in 3 and a half days",
        "In 3 days, it was booked",
        // "booked" with no future marker in its clause: as said.
        "I'm booked in 3 days",
        "I'm booked in 3 days, I'll be there",
        // A past or not-done word anywhere outweighs a future marker.
        "I did the course in 3 days, I'll do the next one in January",
        "I learned it in 3 days, I'll teach you",
        "Did it in 3 days, shall I do it again?",
        "Finished the book in 2 days, it's time for a new one",
        "Finished it in 3 days. Time to rest",
        "Finished it in 3 days' time",
        "I'm going to bed. Did 20k steps in 2 days",
        "We were going to Da Lat and got there in 2 days",
        "Will built the shed in 3 days",
        "Yesterday the vet said she'll be fine in 3 days",
        "Grandpa hasn't eaten in two days",
        "I haven't eaten in two days",
        "Haven't slept in 3 days",
        "I hadn\u{2019}t slept in 3 days",
        "Haven't heard from Tess in 5 days",
        "Havent seen him in 4 days",
        "Not seen her in 10 days",
        "No rain in 10 days",
        "Best night in 3 days",
        "First good sleep in 5 days",
        "Packed in 3 days",
        "In 61 days",
        "Đã xong in 3 days",
        // N days ago with a longer unit.
        "Moved a month and two days ago",
        "Started a year and 3 days ago",
        "Paid 3 months 2 days ago",
        "Married a decade and two days ago",
        "Back 3 days before the move",
        "Home 3 days after the op",
        // last W, next W, this W: #9377's, by either rules, ordinal or not.
        "My last Friday at work is 18 December",
        "Last Monday in January is a holiday",
        "Saw Tess last Friday",
        "Team call next Wednesday",
        "Dentist this Friday",
        "Rent is due the last Friday of the month",
        "Bins go out the last Monday of the year",
        "Party the last Friday before Christmas",
        "Choir every last Friday",
        "Market each last Saturday",
        "Saw her last Friday of the month",
        // next W, this W with a longer unit.
        "Gym next Friday for a month",
        "Exam next Monday, results in a year",
        "Dentist this Friday for a month",
        "Next Friday of the month",
    ];

    #[test]
    fn a_week_phrase_reads_as_lamp_voice_reads_it() {
        let zone = zone();
        let today = crate::local_time::day_of("2026-12-02").unwrap();
        for &(said, kept, named) in AS_LAMP_VOICE {
            assert_eq!(
                keep_text(said, true, now(), Some(&zone), Rules::Keep),
                kept,
                "{said}"
            );
            assert_eq!(
                keep_text(said, true, now(), Some(&zone), Rules::Told),
                kept,
                "{said}"
            );
            assert_eq!(told_text(said, true, now(), Some(&zone)), kept, "{said}");
            let days: Vec<i64> = (today - 7..=today + 60)
                .filter(|day| super::super::on::names_the_day(said, *day, today))
                .map(|day| day - today)
                .collect();
            assert_eq!(days, named, "{said}");
        }
        // Said on each day Monday 30 November to Sunday 6 December, every
        // enumerated line reads the same by the told rules as by #9377's.
        for date in [
            "2026-11-30",
            "2026-12-01",
            "2026-12-02",
            "2026-12-03",
            "2026-12-04",
            "2026-12-05",
            "2026-12-06",
        ] {
            let at = said_on(date);
            let lines = AS_LAMP_VOICE.iter().map(|row| row.0);
            let others = WEEKS_TOLD_AS_SAID.iter().chain(TOLD_AS_BASE).copied();
            for said in lines.chain(others) {
                let kept = keep_text(said, true, at, Some(&zone), Rules::Keep);
                assert_eq!(
                    keep_text(said, true, at, Some(&zone), Rules::Told),
                    kept,
                    "{said} {date}"
                );
                assert_eq!(
                    told_text(said, true, at, Some(&zone)),
                    kept,
                    "{said} {date}"
                );
            }
        }
        // The told rules' own words a week word leaves as said: no "N days
        // ago" read off a phrase of weeks's tail.
        for &said in WEEKS_TOLD_AS_SAID {
            for rules in [Rules::Keep, Rules::Told] {
                assert!(
                    matches!(keep_text(said, true, now(), Some(&zone), rules), Cow::Borrowed(kept) if kept == said),
                    "{said}"
                );
            }
        }
        // "a week next Friday" said on a Friday: #9377's 14 days on.
        let friday = said_on("2026-12-04");
        for rules in [Rules::Keep, Rules::Told] {
            assert_eq!(
                keep_text("Party a week next Friday", true, friday, Some(&zone), rules),
                "Party a week next Friday (Fri 18 Dec)"
            );
        }
        let friday_day = crate::local_time::day_of("2026-12-04").unwrap();
        let named: Vec<i64> = (friday_day..=friday_day + 60)
            .filter(|on| {
                super::super::on::names_the_day("party a week next friday", *on, friday_day)
            })
            .map(|on| on - friday_day)
            .collect();
        assert_eq!(named, [14]);
        // A told "N days ago" on another weekday: said Sunday 29 November.
        assert_eq!(
            told_text(
                "Started two days ago",
                true,
                said_on("2026-11-29"),
                Some(&zone)
            ),
            "Started two days ago (Fri 27 Nov)"
        );
        // The one intended change: two days back, where lamp-voice dated
        // the day before yesterday as yesterday.
        for (said, lamp_voice, kept) in [
            (
                "Met Lan the day before yesterday",
                "Met Lan the day before yesterday (Tue 1 Dec)",
                "Met Lan the day before yesterday (Mon 30 Nov)",
            ),
            (
                "Paid the rent day before yesterday.",
                "Paid the rent day before yesterday (Tue 1 Dec).",
                "Paid the rent day before yesterday (Mon 30 Nov).",
            ),
        ] {
            assert_ne!(lamp_voice, kept);
            for rules in [Rules::Keep, Rules::Told] {
                assert_eq!(keep_text(said, true, now(), Some(&zone), rules), kept);
            }
            assert_eq!(told_text(said, true, now(), Some(&zone)), kept);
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

    /// The rows of [`AS_LAMP_VOICE`] whose day phrase comes right after a
    /// count of weeks: with `LAMP_MEMORY_WEEK_AS_SAID` each is left as said,
    /// by either rules, and names no day (#9959).
    const WEEK_LED_AS_SAID: &[&str] = &[
        "Eye test a week tomorrow",
        "Review a week today",
        "Party a week on Friday",
        "Gig a fortnight on Friday",
        "Visa ready 3 weeks tomorrow",
        "Dentist a week yesterday",
        "See you a week tonight",
        "Dentist a week Monday",
        "Dentist a week next Tuesday",
        "Dinner a week this Saturday",
        "We went to Leeds a week today",
        "It was a week today",
        "Mum had her op a week today",
        "Did it a week today",
        "She left a week on Friday",
        "Dad fell a week today",
        "Results a week today, booked it ages ago",
        "I've booked the eye test for a week tomorrow",
        "Due date twelve weeks tomorrow",
        "Scan eleven weeks today",
        "Results couple weeks tomorrow",
        "Dad hurt his back a week today",
        "We won the quiz a week on Friday",
        "I put the deposit down a week today",
        "Mum rang a week today",
        "We sold the car a week today",
        "I cut my hand a week today",
        "Visa two weeks tomorrow",
        "Exam two weeks today",
        "Move two weeks on Monday",
        "Choir a week on Wednesday",
        "Results a fortnight today",
        "Dinner a fortnight tonight",
        "Gig a fortnight next Friday",
        "Results a few weeks tomorrow",
        "Results several weeks on Friday",
        "It's been a week today",
        "It's a week today since we met",
        "A week today I started the new job",
        "Dentist a week this weekend",
    ];

    /// `LAMP_MEMORY_WEEK_AS_SAID` (#9959): a day phrase right after a count
    /// of weeks is left as said and names no day; every other row of
    /// [`AS_LAMP_VOICE`] reads exactly as lamp-voice reads it, rate phrases
    /// across a comma, "a whole week tomorrow" and "a week from tomorrow"
    /// among them. Off, the table as it is
    /// ([`a_week_phrase_reads_as_lamp_voice_reads_it`]).
    #[test]
    fn a_phrase_after_a_count_of_weeks_is_left_as_said_only_with_the_switch() {
        let zone = zone();
        let today = crate::local_time::day_of("2026-12-02").unwrap();
        let named = |said: &str| -> Vec<i64> {
            (today - 7..=today + 60)
                .filter(|day| super::super::on::names_the_day(said, *day, today))
                .map(|day| day - today)
                .collect()
        };
        let mut extra = vec![
            // One phrase of a line led by weeks, the other dated as before.
            (
                "Party on Friday, a week tomorrow is the wedding",
                "Party on Friday (Fri 4 Dec), a week tomorrow is the wedding",
                vec![2],
            ),
            // A week after no count: dated as before.
            (
                "Off to the coast for a whole week tomorrow",
                "Off to the coast for a whole week tomorrow (Thu 3 Dec)",
                vec![1],
            ),
        ];
        set_week_as_said_for_test(true);
        for &(said, kept, days) in AS_LAMP_VOICE {
            let (kept, days) = if WEEK_LED_AS_SAID.contains(&said) {
                (said, vec![])
            } else if let Some(at) = extra.iter().position(|row| row.0 == said) {
                let (_, kept, days) = extra.remove(at);
                (kept, days)
            } else {
                (kept, days.to_vec())
            };
            for rules in [Rules::Keep, Rules::Told] {
                assert_eq!(
                    keep_text(said, true, now(), Some(&zone), rules),
                    kept,
                    "{said}"
                );
            }
            assert_eq!(told_text(said, true, now(), Some(&zone)), kept, "{said}");
            assert_eq!(named(said), days, "{said}");
        }
        for (said, kept, days) in extra {
            assert_eq!(
                keep_text(said, true, now(), Some(&zone), Rules::Keep),
                kept,
                "{said}"
            );
            assert_eq!(named(said), days, "{said}");
        }
        set_week_as_said_for_test(false);
        // Every listed line is a row of the table, and off it is dated.
        for said in WEEK_LED_AS_SAID {
            assert!(AS_LAMP_VOICE.iter().any(|row| row.0 == *said), "{said}");
        }
        assert_eq!(
            keep_text(
                "Eye test a week tomorrow",
                true,
                now(),
                Some(&zone),
                Rules::Keep
            ),
            "Eye test a week tomorrow (Thu 3 Dec)"
        );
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
            // Friday 27 November: #9377's "next Friday", 14 days on (the
            // told rules leave weekdays to #9377, #9959).
            (
                "my lab refresher is next Friday at nine",
                "2026-11-27",
                "my lab refresher is next Friday (Fri 11 Dec) at nine",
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
