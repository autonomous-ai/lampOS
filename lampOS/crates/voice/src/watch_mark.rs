//! A spoken watch's mark at the scale the person meant (#10680, f18).
//!
//! Speech to text (Deepgram's `smart_format`) writes a spoken "two twenty"
//! as "$2.20": in all 19 f18 tries (10 to 15 Dec, five lamps) "Tell me if
//! Bitcoin Cash goes over two twenty" was heard as 8 words, and the early
//! search begun from them was 53 characters, which only "…goes over $2.20"
//! plus the month and year fits. 17 of 19 made a watch on $2.20, 14 of them
//! told at once with the coin at 177 to 188 USD
//! (~/lamp-rows/skill-builder/kit-10046-report/f18-cause-10680.md). The words alone cannot say which scale was
//! meant ("XRP over two twenty" is $2.20), so the price a search of the
//! same request found decides: the mark is read as 220 only when a figure
//! in the results is near 220, none is near 2.20, and at 220 the watch
//! would not tell at once. Every doubt leaves the mark as asked.

use serde_json::Value;

/// How many times off a figure, either way, a mark is still near it.
pub const FAR: f64 = 10.0;

/// The word just before a mark that makes it a level the watch holds at,
/// and which way: above it (`true`) or below it.
const THRESHOLDS: [(&str, bool); 8] = [
    ("over", true),
    ("above", true),
    ("past", true),
    ("exceeds", true),
    ("exceed", true),
    ("beyond", true),
    ("under", false),
    ("below", false),
];

/// Words just after a mark that make it a change, not a level ("over $2.20
/// in a day", "more than $2.20 higher").
const CHANGE_AFTER: [&str; 11] = [
    "in", "per", "within", "from", "since", "higher", "lower", "up", "down", "more", "less",
];

/// A mark speech to text wrote as dollars and cents, as the model's request
/// carries it.
#[derive(Debug, PartialEq)]
pub struct Mark {
    /// Where its `$` is in the request.
    at: usize,
    /// Its digits as written: "2.20".
    written: String,
    /// Its other reading: "220".
    other: String,
    /// Whether the watch holds above it.
    above: bool,
}

/// The one `$` mark of `request` that speech to text wrote as dollars and
/// cents in the line `heard` ("$2.20", two digits after the point), just
/// after a threshold word ([`THRESHOLDS`]) and with no change word after it;
/// `None` otherwise. Reads no search, so a make with none is never held.
pub fn spoken_mark(request: &str, heard: &str) -> Option<Mark> {
    let [(at, written)] = dollar_amounts(request)[..] else {
        return None;
    };
    let (whole, cents) = written.split_once('.')?;
    // "$0.45" has no other reading: a spoken "zero forty five" says its cents.
    if cents.len() != 2
        || whole.is_empty()
        || whole.len() > 2
        || whole == "0"
        || whole.contains(',')
    {
        return None;
    }
    if !dollar_amounts(heard)
        .iter()
        .any(|(_, said)| *said == written)
    {
        return None;
    }
    let words = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let before = words(&request[..at]);
    let after = words(&request[at + 1 + written.len()..]);
    let (threshold, rest) = before.split_last()?;
    let above = THRESHOLDS
        .iter()
        .find(|(word, _)| word == threshold)
        .map(|(_, above)| *above)?;
    // "goes up by over $2.20" is a change's size.
    if rest.last().is_some_and(|word| word == "by")
        || after
            .first()
            .is_some_and(|word| CHANGE_AFTER.contains(&word.as_str()))
    {
        return None;
    }
    let other = format!("{whole}{cents}").trim_start_matches('0').to_owned();
    (!other.is_empty()).then(|| Mark {
        at,
        written: written.to_owned(),
        other,
        above,
    })
}

/// The words of a request that begin its condition ("tell me if ...").
const CONDITION: [&str; 4] = ["if", "when", "once", "whenever"];

/// Words between the asset and its threshold, never the asset's.
const NOT_ASSET: [&str; 14] = [
    "goes", "go", "gets", "get", "is", "trades", "trade", "price", "the", "its", "drops", "falls",
    "rises", "climbs",
];

/// What a search of the asset is asked when none was begun from the line:
/// the request's words after its condition's word and before its threshold
/// ("Bitcoin Cash"), "price", and the month and year as the early search
/// asks (`second_provider::worker::early_query`).
pub fn query(request: &str, mark: &Mark, month_and_year: Option<String>) -> String {
    let words: Vec<&str> = request[..mark.at]
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect();
    let from = words
        .iter()
        .rposition(|word| CONDITION.contains(&word.to_lowercase().as_str()))
        .map_or(0, |at| at + 1);
    let asset: Vec<&str> = words[from..words.len().saturating_sub(1)]
        .iter()
        .copied()
        .filter(|word| !NOT_ASSET.contains(&word.to_lowercase().as_str()))
        .collect();
    let mut query = format!("{} price", asset.join(" "));
    if let Some(when) = month_and_year {
        query = format!("{query} {when}");
    }
    query.trim().to_owned()
}

/// `request` with `mark` told at its other reading when the search's answer
/// `told` has a figure near it and none near the mark as written, and at it
/// the watch would not tell at once; `Err` with which of these did not hold,
/// fixed words for the journal, otherwise.
pub fn at_scale(request: &str, mark: &Mark, told: &Value) -> Result<String, &'static str> {
    let figures = figures_in(told);
    if figures.is_empty() {
        return Err("no price in the search answer");
    }
    let near = |value: f64| move |figure: &&f64| **figure >= value / FAR && **figure <= value * FAR;
    let written: f64 = mark.written.parse().map_err(|_| "the mark is no number")?;
    let other: f64 = mark.other.parse().map_err(|_| "the mark is no number")?;
    if figures.iter().any(|figure| near(written)(&figure)) {
        return Err("a figure in the search answer is near the mark as asked");
    }
    let close: Vec<f64> = figures.iter().filter(near(other)).copied().collect();
    let Some(price) = close.get(close.len() / 2) else {
        return Err("no figure in the search answer is near its other reading");
    };
    if (*price >= other) == mark.above {
        return Err("at its other reading the watch would tell at once too");
    }
    Ok(format!(
        "{}${}{}",
        &request[..mark.at],
        mark.other,
        &request[mark.at + 1 + mark.written.len()..]
    ))
}

/// Every `$` amount in `text`: where its `$` is and its digits as written,
/// never one said in thousands, millions or more ("$3.6B", "$45 million").
fn dollar_amounts(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('$') {
        let rest = &text[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
            .unwrap_or(rest.len());
        let end = rest[..end].trim_end_matches(['.', ',']).len();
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

/// Every `$` figure above 0 in a search answer's results, sorted.
// ponytail: every result's figures, not only the asset's: a figure near
// the mark as written leaves it, so another coin's price only misses a
// reading. Read the figure beside the asset's name if a wrong one is seen.
fn figures_in(told: &Value) -> Vec<f64> {
    let mut figures: Vec<f64> = told["results"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|result| [&result["title"], &result["text"]])
        .filter_map(Value::as_str)
        .flat_map(|text| {
            dollar_amounts(text)
                .into_iter()
                .filter_map(|(_, written)| written.replace(',', "").parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .filter(|figure| *figure > 0.0)
        .collect();
    figures.sort_by(f64::total_cmp);
    figures
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// f18 as the lamp heard it (11 to 15 Dec): speech to text's "$2.20".
    const HEARD: &str = "Tell me if Bitcoin Cash goes over $2.20.";
    const ASKED: &str = "Tell me if Bitcoin Cash goes over $2.20";

    fn told(text: &str) -> Value {
        json!({"results": [
            {"title": "Bitcoin Cash price today", "text": text},
            {"title": "BCH market", "text": "Market cap $3.6 billion, Bitcoin at $91,204."},
        ]})
    }

    fn read(asked: &str, heard: &str, text: &str) -> Option<String> {
        at_scale(asked, &spoken_mark(asked, heard)?, &told(text)).ok()
    }

    #[test]
    fn f18_two_twenty_near_180_is_a_watch_over_220() {
        assert_eq!(
            read(ASKED, HEARD, "BCH trades at $179.91, up from $176.40.").as_deref(),
            Some("Tell me if Bitcoin Cash goes over $220")
        );
        // Below: "under one twenty" with the coin near $140.
        assert_eq!(
            read(
                "Tell me if Solana drops below $1.20",
                "Tell me if Solana drops below $1.20.",
                "SOL is at $140.12."
            )
            .as_deref(),
            Some("Tell me if Solana drops below $120")
        );
    }

    #[test]
    fn a_coin_near_the_mark_as_asked_keeps_it() {
        // "XRP over two twenty" with XRP near $2.10 is $2.20.
        assert_eq!(
            read(
                "Tell me if XRP goes over $2.20",
                "Tell me if XRP goes over $2.20.",
                "XRP trades at $2.10."
            ),
            None
        );
    }

    #[test]
    fn doubt_leaves_the_mark_as_asked() {
        let price = "BCH trades at $179.91.";
        // The line heard said its digits, not dollars and cents.
        assert_eq!(
            read(ASKED, "Tell me if Bitcoin Cash goes over 220.", price),
            None
        );
        // No figure near either reading.
        assert_eq!(read(ASKED, HEARD, "No price here."), None);
        // At 220 an "under" watch would tell at once too.
        let under = "Tell me if Bitcoin Cash goes under $2.20";
        assert_eq!(
            read(under, "Tell me if Bitcoin Cash goes under $2.20.", price),
            None
        );
        // A change, not a level.
        let change = "Tell me if Bitcoin Cash goes up by over $2.20";
        assert_eq!(read(change, HEARD, price), None);
        let day = "Tell me if Bitcoin Cash goes over $2.20 in a day";
        assert_eq!(read(day, HEARD, price), None);
        // Two marks, or one no threshold word names.
        let two = "Tell me if Bitcoin Cash goes over $2.20 or under $1.50";
        assert_eq!(read(two, HEARD, price), None);
        assert_eq!(
            read("Tell me if Bitcoin Cash hits $2.20", HEARD, price),
            None
        );
    }

    #[test]
    fn the_query_names_the_asset_before_its_mark() {
        let mark = spoken_mark(ASKED, HEARD).unwrap();
        assert_eq!(
            query(ASKED, &mark, Some("December 2026".into())),
            "Bitcoin Cash price December 2026"
        );
        let alert = "Alert me when Solana drops below $1.20";
        let mark = spoken_mark(alert, "Alert me when Solana drops below $1.20.").unwrap();
        assert_eq!(query(alert, &mark, None), "Solana price");
    }

    #[test]
    fn a_mark_not_written_as_dollars_and_cents_is_left_alone() {
        let price = "BCH trades at $179.91.";
        // The model's "$2.2", "2.20 USD", or a real cents mark "$0.45".
        assert_eq!(
            read("Tell me if Bitcoin Cash goes over $2.2", HEARD, price),
            None
        );
        assert_eq!(
            read("Tell me if Bitcoin Cash goes over 2.20 USD", HEARD, price),
            None
        );
        let cents = "Tell me if Dogecoin goes over $0.45";
        assert_eq!(
            read(
                cents,
                "Tell me if Dogecoin goes over $0.45.",
                "DOGE is $4.50."
            ),
            None
        );
    }
}
