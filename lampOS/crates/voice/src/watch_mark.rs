//! A watch's mark far off the live price, read at its plausible scale
//! (#10046, gap U3). "Tell me if Bitcoin Cash goes over two twenty" was made
//! a watch on $2.20 with the coin near $184 (Hermes and Kai, f18, 10 Dec):
//! the voice model wrote the spoken shorthand as dollars and cents, and
//! nothing read the mark against the price.
//!
//! With [`ENVIRONMENT`] on, a spoken `make_skill` whose request carries one
//! `$` mark, a watch's threshold by a word before it ([`COMPARED`]), is read
//! against the price a search of the same request already found
//! (`second_provider::worker::Early::answered`): the one begun from the
//! line's words once it has answered, or the model's own `web_search` that
//! took it (Kai f18). No new search is made and the make never waits. When
//! the mark is more than [`FAR`] times off that price either way and its
//! other reading ("$2.20" as 220, "$220" as 2.20) is within it, the request
//! is told that reading. A line that says its unit ("two dollars twenty",
//! "two hundred twenty", "2.2" or "$2.20" in the words heard) is never
//! changed, nor is a make with no price or no line heard. Off unless the
//! environment says exactly `on`; off, the request is as the model wrote it.

use serde_json::Value;

/// Where the second route's worker reads the switch. `on` only.
pub const ENVIRONMENT: &str = "LAMP_WATCH_MARK_SCALE";

/// Whether the switch is on in this process's environment.
pub fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = ON_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

#[cfg(test)]
thread_local! {
    static ON_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The switch for this test's thread alone.
#[cfg(test)]
pub fn set_on_here(on: Option<bool>) {
    ON_HERE.with(|here| here.set(on));
}

/// How many times off the live price, either way, a mark is still taken as
/// the person said it.
pub const FAR: f64 = 10.0;

/// Words heard that say a spoken number's unit, so its mark is the person's
/// own and never read again.
const UNIT_WORDS: [&str; 7] = [
    "dollar", "cent", "buck", "point", "hundred", "thousand", "grand",
];

/// Words just before a mark that make it a watch's or a comparison's
/// threshold ("goes over $2.20", "drops below $50"), never a sum to pay.
const COMPARED: [&str; 26] = [
    "above", "below", "under", "over", "beneath", "past", "than", "drop", "drops", "dips", "fall",
    "falls", "rise", "rises", "climb", "climbs", "cross", "crosses", "hit", "hits", "reach",
    "reaches", "exceed", "exceeds", "beyond", "top",
];

/// How many words before a mark [`COMPARED`] is looked for in.
const COMPARED_WITHIN: usize = 3;

/// `request` with its one `$` mark told at its plausible scale, when `on`,
/// the mark is a watch's threshold ([`COMPARED`]), the `heard` line says no
/// unit, and the search's answer `told` gives a price the mark is more than
/// [`FAR`] times off while its other reading is not; `None` (the request as
/// it is) otherwise.
pub fn request_at_scale(
    on: bool,
    request: &str,
    heard: Option<&str>,
    told: Option<&Value>,
) -> Option<String> {
    if !on {
        return None;
    }
    let heard = heard?.to_lowercase();
    // "2.2" heard was said with its point.
    let pointed = heard
        .as_bytes()
        .windows(3)
        .any(|three| three[0].is_ascii_digit() && three[1] == b'.' && three[2].is_ascii_digit());
    if pointed
        || heard.contains('$')
        || heard
            .split(|c: char| !c.is_alphabetic())
            .any(|word| UNIT_WORDS.iter().any(|unit| word.starts_with(unit)))
    {
        return None;
    }
    let price = price_in(told?)?;
    let [(at, written)] = dollar_amounts(request)[..] else {
        return None;
    };
    let compared = request[..at]
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .rev()
        .take(COMPARED_WITHIN)
        .any(|word| COMPARED.contains(&word));
    if !compared {
        return None;
    }
    let (mark, other) = other_reading(written)?;
    let near = |value: f64| value >= price / FAR && value <= price * FAR;
    if near(mark) || !near(other.1) {
        return None;
    }
    Some(format!(
        "{}${}{}",
        &request[..at],
        other.0,
        &request[at + 1 + written.len()..]
    ))
}

/// A mark's value and its other reading, written and as a value: "2.20"
/// (dollars and cents) is also 220, and a 3 or 4 digit "220" also 2.20, the
/// way a spoken "two twenty" reads either way; `None` for any other shape.
fn other_reading(written: &str) -> Option<(f64, (String, f64))> {
    let mark: f64 = written.parse().ok()?;
    match written.split_once('.') {
        Some((whole, cents)) if cents.len() == 2 && !whole.is_empty() => {
            let other = format!("{whole}{cents}").trim_start_matches('0').to_owned();
            let value = other.parse().ok()?;
            Some((mark, (other, value)))
        }
        None if (3..=4).contains(&written.len()) && !written.ends_with("00") => {
            let value = mark / 100.0;
            Some((mark, (format!("{value:.2}"), value)))
        }
        _ => None,
    }
}

/// Every `$` amount in `text`: where its `$` is, and its digits as written
/// (commas left out only in [`price_in`]), never one said in thousands,
/// millions, billions or trillions: a word for it, or one letter t, b, m or
/// k with no letter after it ("$3.5T", "$3.6B.", "$45.6M,"; "$184 by" is
/// 184).
fn dollar_amounts(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('$') {
        let rest = &text[at + 1..];
        let mut end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
            .unwrap_or(rest.len());
        end = rest[..end].trim_end_matches(['.', ',']).len();
        if end == 0 {
            continue;
        }
        let after = rest[end..].trim_start().to_lowercase();
        let mut letters = after.chars();
        let scaled = ["billion", "million", "trillion", "thousand", "bn"]
            .iter()
            .any(|word| after.starts_with(word))
            || (matches!(letters.next(), Some('t' | 'b' | 'm' | 'k'))
                && !letters.next().is_some_and(char::is_alphabetic));
        if !scaled {
            found.push((at, &rest[..end]));
        }
    }
    found
}

/// The price a search's answer speaks of: the middle of the `$` amounts in
/// its results' titles and texts; `None` with none.
// ponytail: the median of every $ figure in the results, which a page full
// of other coins' prices can move; read the price beside the asset's name
// if that ever happens.
pub fn price_in(told: &Value) -> Option<f64> {
    let mut prices: Vec<f64> = told["results"]
        .as_array()?
        .iter()
        .flat_map(|result| {
            [&result["title"], &result["text"]]
                .into_iter()
                .filter_map(Value::as_str)
                .flat_map(|text| {
                    dollar_amounts(text)
                        .into_iter()
                        .filter_map(|(_, written)| written.replace(',', "").parse::<f64>().ok())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .filter(|price| *price > 0.0)
        .collect();
    if prices.is_empty() {
        return None;
    }
    prices.sort_by(f64::total_cmp);
    Some(prices[prices.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ASKED: &str = "Tell me when Bitcoin Cash goes over $2.20";
    const HEARD: &str = "Tell me if Bitcoin Cash goes over two twenty.";

    fn searched(text: &str) -> Value {
        json!({"results": [
            {"title": "Bitcoin Cash price today", "text": text},
            {"title": "BCH market", "text": "Market cap $3.6 billion."},
        ]})
    }

    #[test]
    fn two_twenty_near_184_is_read_as_220() {
        let told = searched("Bitcoin Cash trades at $184.23, up from $181.90.");
        assert_eq!(
            request_at_scale(true, ASKED, Some(HEARD), Some(&told)).as_deref(),
            Some("Tell me when Bitcoin Cash goes over $220")
        );
    }

    #[test]
    fn two_twenty_near_2_10_stays_2_20_and_220_is_read_as_2_20() {
        let told = searched("The coin trades at $2.10 today, and $2.05 yesterday.");
        assert_eq!(
            request_at_scale(true, ASKED, Some(HEARD), Some(&told)),
            None
        );
        assert_eq!(
            request_at_scale(
                true,
                "Tell me when the coin goes over $220",
                Some(HEARD),
                Some(&told)
            )
            .as_deref(),
            Some("Tell me when the coin goes over $2.20")
        );
    }

    #[test]
    fn with_no_live_price_the_mark_is_unchanged() {
        assert_eq!(request_at_scale(true, ASKED, Some(HEARD), None), None);
        let none = json!({"results": [{"title": "Bitcoin Cash", "text": "no figure here"}]});
        assert_eq!(
            request_at_scale(true, ASKED, Some(HEARD), Some(&none)),
            None
        );
        let failed = json!({"error": "the search did not answer in time"});
        assert_eq!(
            request_at_scale(true, ASKED, Some(HEARD), Some(&failed)),
            None
        );
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(request_at_scale(true, ASKED, None, Some(&told)), None);
    }

    #[test]
    fn a_mark_said_with_its_unit_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for heard in [
            "Tell me if Bitcoin Cash goes over two dollars twenty.",
            "Tell me if Bitcoin Cash goes over two point two.",
            "Tell me if Bitcoin Cash goes over $2.20.",
        ] {
            assert_eq!(
                request_at_scale(true, ASKED, Some(heard), Some(&told)),
                None,
                "{heard}"
            );
        }
    }

    #[test]
    fn with_the_switch_off_the_mark_is_unchanged() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            request_at_scale(false, ASKED, Some(HEARD), Some(&told)),
            None
        );
    }

    #[test]
    fn two_marks_or_no_other_reading_are_left_alone() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        let two = "Tell me when Bitcoin Cash goes over $2.20 or under $1.50";
        assert_eq!(request_at_scale(true, two, Some(HEARD), Some(&told)), None);
        let far = "Tell me when Bitcoin Cash goes over $90000";
        assert_eq!(request_at_scale(true, far, Some(HEARD), Some(&told)), None);
    }

    #[test]
    fn a_figure_in_thousands_to_trillions_is_never_a_price() {
        for scaled in [
            "$3.5T",
            "$1.9T.",
            "$3.6B.",
            "$45.6M,",
            "$12k",
            "$2 b",
            "$7 bn",
            "$4 million",
        ] {
            assert!(dollar_amounts(scaled).is_empty(), "{scaled}");
        }
        assert_eq!(dollar_amounts("$184 by noon"), [(0, "184")]);
        assert_eq!(dollar_amounts("$184 to $190"), [(0, "184"), (8, "190")]);
        // A market cap no longer pulls the price down to 3.5: 148 and 152 are left.
        let told = json!({"results": [
            {"title": "NVDA", "text": "Nvidia trades at $148, cap $3.5T, high $152."},
            {"title": "Cap", "text": "Worth $3.5T. Revenue $35.1B, up $1.9T. Volume $45.6M, $2k"},
        ]});
        assert_eq!(price_in(&told), Some(152.0));
        assert_eq!(
            request_at_scale(
                true,
                "Tell me when Nvidia goes over $150",
                Some("Tell me when Nvidia goes over one fifty."),
                Some(&told)
            ),
            None
        );
    }

    #[test]
    fn a_mark_no_watch_compares_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            request_at_scale(
                true,
                "Remind me to pay $2.20 rent",
                Some("Remind me to pay two twenty rent."),
                Some(&told)
            ),
            None
        );
    }

    #[test]
    fn a_mark_heard_with_its_point_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            request_at_scale(
                true,
                ASKED,
                Some("Tell me if Bitcoin Cash goes over 2.2."),
                Some(&told)
            ),
            None
        );
    }

    #[test]
    fn the_price_is_the_middle_figure_never_one_in_billions() {
        let told = searched("Bitcoin Cash trades at $184.23, up from $1,181.90 and $150.");
        assert_eq!(price_in(&told), Some(184.23));
    }
}
