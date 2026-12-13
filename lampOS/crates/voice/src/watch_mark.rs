//! A watch's mark far off the live price, read at its plausible scale
//! (#10046, gap U3). "Tell me if Bitcoin Cash goes over two twenty" was made
//! a watch on $2.20 with the coin near $184 (Hermes and Kai, f18, 10 Dec):
//! the voice model wrote the spoken shorthand as dollars and cents, and
//! nothing read the mark against the price.
//!
//! With [`ENVIRONMENT`] on, a spoken `make_skill` whose request carries one
//! `$` mark, a watch's threshold by the word before it ([`THRESHOLDS`]), is read
//! against the price a search of the same request already found
//! (`second_provider::worker::Early::answered`): the one begun from the
//! line's words once it has answered, or the model's own `web_search` that
//! took it (Kai f18). No new search is made and the make never waits. When
//! the mark is more than [`FAR`] times off that price either way and its
//! other reading ("$2.20" as 220, "$220" as 2.20) is within it, the request
//! is told that reading. A line that says its unit ("two dollars twenty",
//! "two hundred twenty") is never changed, nor is a make with no price or
//! no line heard, nor one with "2.2" in it; a mark written in the line
//! ("$2.20", "2.20") only when, as written, the watch would tell at once.
//! Every spoken make with the switch on
//! journals whether it was read and, when not, why, by its reason alone.
//! Off unless the environment says exactly `on`; off, the request is as the
//! model wrote it.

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
/// A fraction ("two and a half") is a stated value too.
const UNIT_WORDS: [&str; 11] = [
    "dollar", "cent", "buck", "point", "hundred", "thousand", "grand", "half", "quarter", "third",
    "fifth",
];

/// The word just before a mark ("goes over $2.20") that makes it a watch's
/// threshold, and the way it holds: above the mark (`true`) or below it.
/// Never one crossed either way ("hits"), a change ("drops by $2.50") or a
/// sum to pay.
const THRESHOLDS: [(&str, bool); 8] = [
    ("over", true),
    ("above", true),
    ("past", true),
    ("beyond", true),
    ("exceed", true),
    ("exceeds", true),
    ("under", false),
    ("below", false),
];

/// The words before "than" that say which way it holds.
const THAN_ABOVE: [&str; 4] = ["more", "higher", "greater", "above"];
const THAN_BELOW: [&str; 4] = ["less", "lower", "cheaper", "below"];

/// Words between a threshold and the asset it is of, never the asset's.
/// No word of moving: that makes the mark a change ([`MOVES`]). One of them
/// is also the word just before the threshold, past a way of "than", or the
/// threshold is "exceed(s)": any other verb there ("declines more than",
/// "is up over") leaves the mark.
const NOT_ASSET: [&str; 11] = [
    "goes", "go", "gets", "get", "is", "trades", "trade", "price", "s", "the", "its",
];

/// Words of moving that make a mark a change's size, not a level, when one
/// is anywhere before the threshold back to the condition's word
/// ([`CONDITION`]): "moves more than $2.20" is a move of $2.20 on a $184
/// coin, never a $220 level. "Rises above $2.20" is left too: a missed
/// reading is safe.
const MOVES: &str = "\
    move moves moved moving jump jumps jumped jumping drop drops dropped dropping fall \
    falls fell fallen falling rise rises rose risen rising swing swings swung swinging \
    change changes changed changing gain gains gained gaining lose loses lost losing \
    climb climbs climbed climbing dip dips dipped dipping slide slides slid sliding sink \
    sinks sank sunk sinking spike spikes spiked spiking surge surges surged surging soar \
    soars soared soaring plunge plunges plunged plunging tank tanks tanked tanking shift \
    shifts shifted shifting rally rallies rallied rallying crash crashes crashed \
    crashing increase increases increased increasing decrease decreases decreased \
    decreasing grow grows grew grown growing shrink shrinks shrank shrunk shrinking \
    fluctuate fluctuates fluctuated fluctuating vary varies varied varying up down by \
    off difference gap spread decline declines declined declining slip slips slipped \
    slipping slump slumps slumped slumping tumble tumbles tumbled tumbling dive dives \
    dived dove diving plummet plummets plummeted plummeting retreat retreats retreated \
    retreating rebound rebounds rebounded rebounding bounce bounces bounced bouncing \
    recover recovers recovered recovering advance advances advanced advancing pop pops \
    popped popping dump dumps dumped dumping pump pumps pumped pumping edge edges edged \
    edging add adds added adding shed sheds shedding widen widens widened widening narrow \
    narrows narrowed narrowing pull pulls pulled pulling loss losses profit profits";

/// Words that name no asset: "if it's over $2.20" may be any title's "It".
const PRONOUNS: [&str; 7] = ["it", "this", "that", "they", "them", "these", "those"];

/// The only words before an "of" that ends the asset's name, back to the
/// condition's word: "the price of Bitcoin Cash", never "the dividend of
/// Coca Cola", whose figure is no price.
const OF_PRICE: [&str; 6] = ["the", "price", "value", "cost", "a", "share"];

/// The words that begin a watch's condition ("tell me if ..."); [`MOVES`]
/// are looked for after the last of them.
const CONDITION: [&str; 4] = ["if", "when", "once", "whenever"];

/// Words that end the asset's name, read back from the threshold.
const BEFORE_ASSET: [&str; 10] = [
    "if", "when", "once", "whenever", "me", "and", "tell", "let", "know", "of",
];

/// Words just after a mark that make it a change, not a level ("$2.50 in a
/// day", "more than $2.20 higher", "more than $2.20 over yesterday's close",
/// "more than $2.20 away").
const CHANGE_AFTER: [&str; 29] = [
    "in", "per", "within", "a", "higher", "lower", "cheaper", "up", "down", "above", "below",
    "more", "less", "from", "since", "off", "over", "under", "past", "beyond", "on", "versus",
    "vs", "against", "compared", "between", "relative", "away", "apart",
];

/// `request` with its one `$` mark told at its plausible scale, when `on`,
/// the mark is a threshold the word just before it names ([`THRESHOLDS`])
/// of an asset its words name, the `heard` line is English words with no
/// unit, and the search's answer `told` gives that asset's price
/// ([`price_in`]) the mark is more than [`FAR`] times off while its other
/// reading is within it and not already held; `Err` with which of these
/// did not hold (the request as it is) otherwise, for the journal: no
/// words of the line or the request in it. A missed reading is safe, a
/// wrong one is not, so every doubt leaves it.
///
/// A mark written in the line heard ("$2.20", "2.20") is read again only
/// when, as written, the watch would tell at once: speech to text writes a
/// spoken "two twenty" as "$2.20" (Nova and Finn f18, 10 and 11 Dec: the
/// early search's query of the line was 53 characters, 8 words split on
/// spaces and 9 on every other mark), so it no longer says the person
/// said a unit.
pub fn request_at_scale(
    on: bool,
    request: &str,
    heard: Option<&str>,
    told: Option<&Value>,
) -> Result<String, &'static str> {
    if !on {
        return Err("the switch is off");
    }
    let heard = heard.ok_or("no line heard")?.to_lowercase();
    if heard.chars().any(|c| c.is_alphabetic() && !c.is_ascii()) {
        return Err("the line heard has a letter outside ASCII");
    }
    if heard
        .split(|c: char| !c.is_alphabetic())
        .any(|word| UNIT_WORDS.iter().any(|unit| word.starts_with(unit)))
    {
        return Err("the line heard says a unit");
    }
    // How many digits follow each number's point or comma: "2.20" or
    // "2,20" (2) may be speech to text's "two twenty", as a `$` may; "2.2"
    // is "two point two" with its "point" dropped, a stated value.
    let bytes = heard.as_bytes();
    let after_points: Vec<usize> = (1..bytes.len())
        .filter(|&at| bytes[at - 1].is_ascii_digit() && matches!(bytes[at], b'.' | b','))
        .map(|at| {
            bytes[at + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count()
        })
        .filter(|&digits| digits > 0)
        .collect();
    if after_points.iter().any(|&digits| digits != 2) {
        return Err("the line heard has a number written with its point");
    }
    let written_heard = heard.contains('$') || !after_points.is_empty();
    let [(at, written)] = dollar_amounts(request)[..] else {
        return Err("the request has no single $ mark");
    };
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    // Each slice of `request` lowercased on its own: a lowercase copy's
    // byte offsets are not the request's ("\u{212A}" is 3 bytes, "k" 1).
    let before = words(&request[..at].to_lowercase());
    let after = words(&request[at + 1 + written.len()..].to_lowercase());
    // The mark's digits run together in the line ("over 220"): speech to
    // text already chose its scale.
    let digits: String = written.chars().filter(char::is_ascii_digit).collect();
    if heard.split(|c: char| !c.is_ascii_digit()).any(|number| {
        !number.is_empty() && number.trim_start_matches('0') == digits.trim_start_matches('0')
    }) {
        return Err("the mark's digits run together in the line heard");
    }
    if after
        .iter()
        .take(2)
        .any(|word| CHANGE_AFTER.contains(&word.as_str()))
    {
        return Err("the mark is a change");
    }
    let (threshold, rest) = before.split_last().ok_or("no word before the mark")?;
    let above = if threshold == "than" {
        let way = rest.last().map(String::as_str);
        if way.is_some_and(|way| THAN_ABOVE.contains(&way)) {
            true
        } else if way.is_some_and(|way| THAN_BELOW.contains(&way)) {
            false
        } else {
            return Err("no way before \"than\"");
        }
    } else {
        THRESHOLDS
            .iter()
            .find(|(word, _)| word == threshold)
            .map(|(_, above)| *above)
            .ok_or("no threshold word before the mark")?
    };
    if rest
        .iter()
        .rev()
        .take_while(|word| !CONDITION.contains(&word.as_str()))
        .any(|word| MOVES.split(' ').any(|moving| moving == word))
    {
        return Err("the mark is a change");
    }
    let way = |word: &&str| THAN_ABOVE.contains(word) || THAN_BELOW.contains(word);
    let verb = rest
        .iter()
        .rev()
        .map(String::as_str)
        .find(|word| !way(word));
    if !threshold.starts_with("exceed") && !verb.is_some_and(|verb| NOT_ASSET.contains(&verb)) {
        return Err("no verb of a level just before the threshold");
    }
    let named: Vec<&str> = rest
        .iter()
        .rev()
        .map(String::as_str)
        .skip_while(|word| NOT_ASSET.contains(word) || way(word))
        .collect();
    let end = named
        .iter()
        .position(|word| BEFORE_ASSET.contains(word))
        .unwrap_or(named.len());
    let asset: Vec<String> = named[..end]
        .iter()
        .take(3)
        .map(|word| (*word).to_owned())
        .collect();
    if asset.is_empty() {
        return Err("no asset named before the threshold");
    }
    if asset.iter().any(|word| PRONOUNS.contains(&word.as_str())) {
        return Err("the asset is named by a pronoun");
    }
    // "Coca Cola's dividend": a word after the asset's "s" names a figure of it.
    if asset.iter().any(|word| word == "s") {
        return Err("the watch is of something other than the asset's price");
    }
    // "XRP and Bitcoin Cash go over $2.20": one price for two assets.
    if named.get(end) == Some(&"and") {
        return Err("the mark is of more than one asset");
    }
    if named.get(end) == Some(&"of")
        && !named[end + 1..]
            .iter()
            .take_while(|word| !CONDITION.contains(word))
            .all(|word| OF_PRICE.contains(word))
    {
        return Err("the watch is of something other than the asset's price");
    }
    let figures = figures_in(told.ok_or("no search answer of the request yet")?, &asset)
        .ok_or("no price of the asset in the search answer")?;
    let price = figures[figures.len() / 2];
    let (mark, other) = other_reading(written).ok_or("the mark has no other reading")?;
    let near_to = |price: f64, value: f64| value >= price / FAR && value <= price * FAR;
    let near = |value: f64| near_to(price, value);
    if near(mark) {
        return Err("the mark is near the price");
    }
    // Any figure of the results near the mark as written may be the one
    // watched: the asset's own price on a page of other coins' ("XRP $2.10"
    // beside "Solana $184.10"), or its dividend ("$2.04").
    if figures.iter().any(|&figure| near_to(figure, mark)) {
        return Err("a figure in the asset's results is near the mark");
    }
    if !near(other.1) {
        return Err("its other reading is far off the price too");
    }
    // A watch its new mark would tell at once is no reading to trust.
    if (price >= other.1) == above {
        return Err("its other reading would tell at once");
    }
    if written_heard && (price >= mark) != above {
        return Err("written in the line heard, and as written it would not tell at once");
    }
    Ok(format!(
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

/// The price of `asset` (its words, lowercase) a search's answer speaks
/// of: the middle of [`figures_in`]; `None` with none.
// ponytail: the median of every $ figure in the results, which a page full
// of other coins' prices can move; a figure near the mark as written leaves
// it (`request_at_scale`), so a moved median only misses a reading. Read
// the price beside the asset's name if that ever happens.
pub fn price_in(told: &Value, asset: &[String]) -> Option<f64> {
    let figures = figures_in(told, asset)?;
    Some(figures[figures.len() / 2])
}

/// Every `$` amount above 0, in order, in the results whose title names
/// every word of `asset`; `None` with none.
fn figures_in(told: &Value, asset: &[String]) -> Option<Vec<f64>> {
    let names = |title: &str| {
        let title: Vec<String> = title
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_owned)
            .collect();
        asset.iter().all(|word| title.contains(word))
    };
    let mut prices: Vec<f64> = told["results"]
        .as_array()?
        .iter()
        .filter(|result| result["title"].as_str().is_some_and(names))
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
    Some(prices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// [`super::request_at_scale`]'s reading, its reason for none left out.
    fn request_at_scale(
        on: bool,
        request: &str,
        heard: Option<&str>,
        told: Option<&Value>,
    ) -> Option<String> {
        super::request_at_scale(on, request, heard, told).ok()
    }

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
                "Tell me when Bitcoin Cash goes over $220",
                Some(HEARD),
                Some(&told)
            )
            .as_deref(),
            Some("Tell me when Bitcoin Cash goes over $2.20")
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
        assert_eq!(price_in(&told, &["nvda".into()]), Some(152.0));
        assert_eq!(
            request_at_scale(
                true,
                "Tell me when NVDA goes over $150",
                Some("Tell me when NVDA goes over one fifty."),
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

    /// Nova f18, 11 Dec: "Tell me if Bitcoin Cash goes over two twenty."
    /// was written "$2.20" by speech to text, the model's request kept it,
    /// and the coin was at $180.59.
    #[test]
    fn f18_two_twenty_written_by_speech_to_text_near_180_is_read_as_220() {
        let told = searched("Bitcoin Cash trades at $180.59.");
        assert_eq!(
            super::request_at_scale(
                true,
                "Tell me if Bitcoin Cash goes over $2.20",
                Some("Tell me if Bitcoin Cash goes over $2.20."),
                Some(&told)
            ),
            Ok("Tell me if Bitcoin Cash goes over $220".to_owned())
        );
    }

    #[test]
    fn a_mark_written_in_the_line_is_read_only_when_it_would_tell_at_once() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for heard in [
            "Tell me if Bitcoin Cash goes over $2.20.",
            "Tell me if Bitcoin Cash goes over 2.20.",
            "Tell me if Bitcoin Cash goes over 2,20.",
        ] {
            assert_eq!(
                request_at_scale(true, ASKED, Some(heard), Some(&told)).as_deref(),
                Some("Tell me when Bitcoin Cash goes over $220"),
                "{heard}"
            );
        }
        // "Two point two" with its "point" dropped is a stated value.
        assert_eq!(
            super::request_at_scale(
                true,
                ASKED,
                Some("Tell me if Bitcoin Cash goes over 2.2."),
                Some(&told)
            ),
            Err("the line heard has a number written with its point")
        );
        // "Under $1.50" at $300 holds as written: never read as $150.
        let told = searched("Bitcoin Cash trades at $300.10.");
        let under = "Tell me if Bitcoin Cash goes under $1.50";
        assert_eq!(
            super::request_at_scale(
                true,
                under,
                Some("Tell me if Bitcoin Cash goes under $1.50."),
                Some(&told)
            ),
            Err("written in the line heard, and as written it would not tell at once")
        );
        assert_eq!(
            request_at_scale(
                true,
                under,
                Some("Tell me if Bitcoin Cash goes under one fifty."),
                Some(&told)
            )
            .as_deref(),
            Some("Tell me if Bitcoin Cash goes under $150")
        );
    }

    #[test]
    fn each_mark_left_says_why_by_its_reason_alone() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        let why = |request: &str, heard: Option<&str>, told: Option<&Value>| {
            super::request_at_scale(true, request, heard, told).unwrap_err()
        };
        assert_eq!(
            super::request_at_scale(false, ASKED, Some(HEARD), Some(&told)),
            Err("the switch is off")
        );
        assert_eq!(why(ASKED, None, Some(&told)), "no line heard");
        assert_eq!(
            why(ASKED, Some(HEARD), None),
            "no search answer of the request yet"
        );
        assert_eq!(
            why(
                "Tell me when Bitcoin Cash goes over 2.20",
                Some(HEARD),
                Some(&told)
            ),
            "the request has no single $ mark"
        );
        assert_eq!(
            why(ASKED, Some(HEARD), Some(&searched("no figure here"))),
            "no price of the asset in the search answer"
        );
        assert_eq!(
            why(ASKED, Some(HEARD), Some(&searched("It trades at $2.10."))),
            "the mark is near the price"
        );
        assert_eq!(
            why(
                ASKED,
                Some("Tell me if Bitcoin Cash goes over 220."),
                Some(&told)
            ),
            "the mark's digits run together in the line heard"
        );
    }

    #[test]
    fn the_price_is_the_middle_figure_never_one_in_billions() {
        let told = searched("Bitcoin Cash trades at $184.23, up from $1,181.90 and $150.");
        assert_eq!(
            price_in(&told, &["bitcoin".into(), "cash".into()]),
            Some(184.23)
        );
    }

    #[test]
    fn a_change_or_a_word_no_threshold_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for asked in [
            "Tell me if Bitcoin Cash drops by $2.50",
            "Tell me if Bitcoin Cash drops $2.50",
            "Tell me if Bitcoin Cash rises $2.50",
            "Tell me if Bitcoin Cash goes over $2.50 in a day",
        ] {
            assert_eq!(
                request_at_scale(
                    true,
                    asked,
                    Some("Tell me if Bitcoin Cash drops by two fifty."),
                    Some(&told)
                ),
                None,
                "{asked}"
            );
        }
        assert_eq!(
            request_at_scale(
                true,
                "Tell me if Bitcoin Cash is more than $2.20",
                Some(HEARD),
                Some(&told)
            )
            .as_deref(),
            Some("Tell me if Bitcoin Cash is more than $220")
        );
    }

    /// The Reviewer-lead's HOLD on #10309: "moves" was skipped as no word of
    /// the asset, so "moves more than $2.20" became a $220 level at $184.
    #[test]
    fn a_word_of_moving_before_the_threshold_is_a_change() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for word in MOVES.split(' ') {
            for heard in [
                format!("Tell me if Bitcoin Cash {word} more than two twenty."),
                format!("Tell me if Bitcoin Cash {word} more than $2.20."),
            ] {
                assert_eq!(
                    super::request_at_scale(
                        true,
                        &format!("Tell me if Bitcoin Cash {word} more than $2.20"),
                        Some(&heard),
                        Some(&told)
                    ),
                    Err("the mark is a change"),
                    "{heard}"
                );
            }
        }
        for asked in [
            "Tell me if the price of Bitcoin Cash moves more than $2.20",
            "Tell me if Bitcoin Cash's price moves more than $2.20 today",
            "Tell me if Bitcoin Cash moves over $2.20",
            "Tell me if Bitcoin Cash drops by over $2.20",
            "Tell me if Bitcoin Cash goes up more than $2.20",
            "Tell me if Bitcoin Cash is down less than $2.20",
            "Tell me if the daily change of Bitcoin Cash is more than $2.20",
            "Tell me if Bitcoin Cash rises above $2.20",
        ] {
            assert_eq!(
                super::request_at_scale(true, asked, Some(HEARD), Some(&told)),
                Err("the mark is a change"),
                "{asked}"
            );
        }
        // A word of moving before the condition is not the watch's.
        assert_eq!(
            request_at_scale(
                true,
                "When it drops, tell me if Bitcoin Cash goes over $2.20",
                Some(HEARD),
                Some(&told)
            )
            .as_deref(),
            Some("When it drops, tell me if Bitcoin Cash goes over $220")
        );
    }

    #[test]
    fn a_way_after_the_mark_is_a_change() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for asked in [
            "Tell me if Bitcoin Cash is more than $2.20 higher than yesterday",
            "Tell me if Bitcoin Cash gets more than $2.20 cheaper",
            "Tell me if Bitcoin Cash goes over $2.20 from here",
            "Tell me if Bitcoin Cash goes over $2.20 per day",
            "Tell me if Bitcoin Cash goes over $2.20 within the week",
            "Tell me if Bitcoin Cash is more than $2.20 over yesterday's close",
            "Tell me if Bitcoin Cash is more than $2.20 under its high",
            "Tell me if Bitcoin Cash is more than $2.20 versus Litecoin",
            "Tell me if Bitcoin Cash gets more than $2.20 away",
            "Tell me if Bitcoin Cash's losses exceed $2.20",
        ] {
            assert_eq!(
                super::request_at_scale(true, asked, Some(HEARD), Some(&told)),
                Err("the mark is a change"),
                "{asked}"
            );
        }
    }

    /// Pre-review of the HOLD fix: a verb no list knows lands in the asset's
    /// words, and a news title of the line's own search may echo it.
    #[test]
    fn only_a_verb_of_a_level_before_the_threshold_is_read() {
        for (word, reason) in [
            ("declines", "the mark is a change"),
            ("wobbles", "no verb of a level just before the threshold"),
        ] {
            let told = json!({"results": [
                {"title": format!("Solana {word} 4% as traders sell"),
                 "text": "SOL fell to $148.30 from $154.50."},
            ]});
            assert_eq!(
                super::request_at_scale(
                    true,
                    &format!("Tell me if Solana {word} more than $2.20"),
                    Some(&format!("Tell me if Solana {word} more than two twenty.")),
                    Some(&told)
                ),
                Err(reason),
                "{word}"
            );
        }
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            super::request_at_scale(
                true,
                "Tell me if Bitcoin Cash closes over $2.20",
                Some(HEARD),
                Some(&told)
            ),
            Err("no verb of a level just before the threshold")
        );
    }

    #[test]
    fn a_watch_of_another_figure_or_a_pronoun_is_never_read() {
        let told = json!({"results": [
            {"title": "Coca-Cola (KO) Stock Price", "text": "KO trades at $70.12."},
        ]});
        assert_eq!(
            super::request_at_scale(
                true,
                "Tell me if the annual dividend of Coca Cola goes over $2.20",
                Some("Tell me if the annual dividend of Coca-Cola goes over two twenty."),
                Some(&told)
            ),
            Err("the watch is of something other than the asset's price")
        );
        let told = json!({"results": [
            {"title": "Is It Time to Buy Bitcoin Cash?", "text": "It trades at $184.23."},
        ]});
        assert_eq!(
            super::request_at_scale(
                true,
                "Watch Bitcoin Cash's daily move and tell me if it's over $2.20",
                Some("Watch Bitcoin Cash's daily move and tell me if it's over two twenty."),
                Some(&told)
            ),
            Err("the asset is named by a pronoun")
        );
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            request_at_scale(
                true,
                "Tell me if the price of Bitcoin Cash goes over $2.20",
                Some(HEARD),
                Some(&told)
            )
            .as_deref(),
            Some("Tell me if the price of Bitcoin Cash goes over $220")
        );
        for (asked, why) in [
            (
                "Tell me if Coca Cola's dividend goes over $2.20",
                "the watch is of something other than the asset's price",
            ),
            (
                "Tell me if Apple's EPS is over $2.20",
                "the watch is of something other than the asset's price",
            ),
            (
                "Tell me if XRP and Bitcoin Cash go over $2.20",
                "the mark is of more than one asset",
            ),
        ] {
            assert_eq!(
                super::request_at_scale(true, asked, Some(HEARD), Some(&told)),
                Err(why),
                "{asked}"
            );
        }
    }

    /// Pre-review 2 of the HOLD fix: the median of a page's figures may be
    /// another coin's price, or the share price beside a dividend.
    #[test]
    fn a_figure_of_the_results_near_the_mark_leaves_it() {
        for (asked, title, text) in [
            (
                "Tell me if Coca Cola dividend goes over $2.20",
                "Coca-Cola Dividend History & Yield",
                "KO stock price $70.12. Annual dividend $2.04, yield 2.9%.",
            ),
            (
                "Tell me if XRP goes over $2.20",
                "Bitcoin, Ethereum, XRP price today",
                "Bitcoin $91,200, Solana $184.10, XRP $2.10.",
            ),
        ] {
            let told = json!({"results": [{"title": title, "text": text}]});
            assert_eq!(
                super::request_at_scale(true, asked, Some(HEARD), Some(&told)),
                Err("a figure in the asset's results is near the mark"),
                "{asked}"
            );
        }
    }

    #[test]
    fn every_threshold_word_holds_its_way() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for (asked, read) in [
            ("goes above $2.20", "goes above $220"),
            ("goes past $2.20", "goes past $220"),
            ("goes beyond $2.20", "goes beyond $220"),
            ("exceed $2.20", "exceed $220"),
            ("exceeds $2.20", "exceeds $220"),
            ("is higher than $2.20", "is higher than $220"),
            ("is greater than $2.20", "is greater than $220"),
            ("is above than $2.20", "is above than $220"),
            ("'s price goes over $2.20", "'s price goes over $220"),
        ] {
            assert_eq!(
                request_at_scale(
                    true,
                    &format!("Tell me if Bitcoin Cash {asked}"),
                    Some(HEARD),
                    Some(&told)
                ),
                Some(format!("Tell me if Bitcoin Cash {read}")),
                "{asked}"
            );
        }
        let told = searched("Bitcoin Cash trades at $300.10.");
        for way in ["less", "lower", "cheaper", "below"] {
            assert_eq!(
                request_at_scale(
                    true,
                    &format!("Tell me if Bitcoin Cash is {way} than $1.50"),
                    Some("Tell me if Bitcoin Cash is under one fifty."),
                    Some(&told)
                ),
                Some(format!("Tell me if Bitcoin Cash is {way} than $150")),
                "{way}"
            );
        }
    }

    #[test]
    fn every_unit_word_heard_keeps_the_mark() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for heard in [
            "Tell me if Bitcoin Cash goes over two bucks twenty.",
            "Tell me if Bitcoin Cash goes over two twenty cents.",
            "Tell me if Bitcoin Cash goes over two hundred twenty.",
            "Tell me if Bitcoin Cash goes over two thousand.",
            "Tell me if Bitcoin Cash goes over two grand.",
        ] {
            assert_eq!(
                super::request_at_scale(true, ASKED, Some(heard), Some(&told)),
                Err("the line heard says a unit"),
                "{heard}"
            );
        }
    }

    #[test]
    fn a_line_in_another_language_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        // Vietnamese on purpose: a line not in English is never read again.
        let heard = "Báo tôi khi Bitcoin Cash vượt hai hai mươi.";
        assert_eq!(
            request_at_scale(true, ASKED, Some(heard), Some(&told)),
            None
        );
    }

    #[test]
    fn a_letter_whose_lowercase_is_shorter_never_panics() {
        // U+212A KELVIN SIGN lowercases to a one-byte "k".
        let told = json!({"results": [
            {"title": "\u{212A}-coin price", "text": "It trades at $184.23."},
        ]});
        let _ = request_at_scale(
            true,
            "Tell me when \u{212A}-coin goes over $2.20",
            Some("Tell me when k coin goes over two twenty."),
            Some(&told),
        );
        let _ = request_at_scale(
            true,
            "Tell me when \u{130}-coin goes over $2.20 or so",
            Some(HEARD),
            Some(&told),
        );
    }

    #[test]
    fn a_mark_said_as_a_fraction_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for heard in [
            "Tell me if Bitcoin Cash goes over two and a half.",
            "Tell me if Bitcoin Cash goes over two and a quarter.",
            "Tell me if Bitcoin Cash goes over two and two thirds.",
            "Tell me if Bitcoin Cash goes over two and three fifths.",
        ] {
            assert_eq!(
                request_at_scale(
                    true,
                    "Tell me if Bitcoin Cash goes over $2.50",
                    Some(heard),
                    Some(&told)
                ),
                None,
                "{heard}"
            );
        }
    }

    #[test]
    fn a_mark_crossed_either_way_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        for asked in [
            "Tell me if Bitcoin Cash hits $2.20",
            "Tell me if Bitcoin Cash reaches $2.20",
        ] {
            assert_eq!(
                super::request_at_scale(true, asked, Some(HEARD), Some(&told)),
                Err("no threshold word before the mark"),
                "{asked}"
            );
        }
    }

    #[test]
    fn a_mark_heard_as_its_digits_is_never_changed() {
        let told = searched("Bitcoin Cash trades at $184.23.");
        assert_eq!(
            request_at_scale(
                true,
                ASKED,
                Some("Tell me if Bitcoin Cash goes over 220."),
                Some(&told)
            ),
            None
        );
    }

    #[test]
    fn a_price_of_another_asset_is_never_read() {
        let told = json!({"results": [
            {"title": "Solana price today", "text": "SOL trades at $184.23."},
        ]});
        assert_eq!(
            request_at_scale(
                true,
                "Tell me if XRP goes over $2.20",
                Some("What's Solana at, and tell me if XRP goes over two twenty."),
                Some(&told)
            ),
            None
        );
    }

    #[test]
    fn a_reading_the_watch_would_tell_at_once_is_never_taken() {
        let told = searched("Bitcoin Cash trades at $25.10.");
        assert_eq!(
            request_at_scale(
                true,
                "Tell me if Bitcoin Cash goes below $2.20",
                Some("Tell me if Bitcoin Cash goes below two twenty."),
                Some(&told)
            ),
            None
        );
    }
}
