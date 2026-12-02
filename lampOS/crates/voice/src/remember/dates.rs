//! A keep's relative day words given their date (#9377, `LAMP_KEEP_DATES`).
//!
//! "Remember I have a doctor's appointment tomorrow", kept as said, still
//! says "tomorrow" days later. With the switch on, before a keep is
//! written, each relative day word in it gets the date it meant on the
//! lamp's local day it was kept, in parentheses after the word, in the
//! word's own language: "tomorrow (Thu 3 Dec)", "ngày mai (thứ Năm 3/12)".
//! Off, the text is kept byte for byte as before.

use lamp_local_time::LocalTime;
use std::borrow::Cow;

/// Only the exact value `on`; off. Reaches both voice routes.
pub const ENVIRONMENT: &str = "LAMP_KEEP_DATES";

/// `text` as it is kept: with `on`, each relative day word followed by its
/// date from the lamp's local day of `now_unix_ms` in `zone`; off, `text`.
pub fn keep_text<'a>(
    text: &'a str,
    on: bool,
    now_unix_ms: u64,
    zone: Option<&LocalTime>,
) -> Cow<'a, str> {
    let _ = (on, now_unix_ms, zone);
    Cow::Borrowed(text)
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
        ("mai đi Đà Lạt", "mai (thứ Năm 3/12) đi Đà Lạt"),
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
        // "the second child is called Bin": "thứ hai" as an ordinal.
        "Con thứ hai tên Bin",
        "Went to the dentist on Friday",
        "Doctor's appointment tomorrow (Thu 3 Dec).",
    ];

    #[test]
    fn relative_day_words_get_their_date_in_the_keeps_own_language() {
        let zone = zone();
        for (said, kept) in TABLE {
            assert_eq!(keep_text(said, true, now(), Some(&zone)), *kept, "{said}");
        }
    }

    #[test]
    fn a_keep_with_no_clear_relative_day_word_is_byte_identical() {
        let zone = zone();
        for said in UNCHANGED {
            assert!(
                matches!(keep_text(said, true, now(), Some(&zone)), Cow::Borrowed(kept) if kept == *said),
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
                matches!(keep_text(said, false, now(), Some(&zone)), Cow::Borrowed(kept) if kept == *said),
                "{said}"
            );
        }
    }

    /// The day is the lamp's local one: 20:00 UTC on 2 December is already
    /// 3 December at UTC+7.
    #[test]
    fn the_day_is_the_lamps_local_day() {
        let late = now() + 17 * 3_600 * 1_000;
        assert_eq!(
            keep_text("Dentist tomorrow", true, late, Some(&zone())),
            "Dentist tomorrow (Fri 4 Dec)"
        );
        assert_eq!(
            keep_text("Dentist tomorrow", true, late, None),
            "Dentist tomorrow (Thu 3 Dec)"
        );
    }
}
