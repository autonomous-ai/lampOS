//! What `lamp-skills` writes to its journal about the skills that read
//! `humans/doing_more` (#6543, the privacy read on #8375): their names say
//! what was seen (a drink, eating, a yawn or a stretch, celebrating), and
//! the journal stays on the lamp across reboots, past a forget and the
//! opt-in going off. So unless [`LABELS`] is `on` in `lamp-skills`'
//! environment, a journal line that names one says [`NEUTRAL`] in its
//! place, and the readings that name a kind ([`READINGS`]) say [`READING`],
//! as `lamp-seen`'s own journal keeps to counts (docs/seen.md, "The
//! journal"). The skills hidden are [`crate::SEEN_PRODUCT`] always, every
//! skill an engine loads that names the topic, and every name kept in
//! [`crate::SEEN_MORE_FILE`]. Only the journal changes: what goes on the
//! bus is as before.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

/// `lamp-seen`'s diagnostics switch (`lamp_seen::JOURNAL_LABELS`), read
/// here too, once: `on` exactly names them. In no unit.
pub const LABELS: &str = "LAMP_SEEN_JOURNAL_LABELS";
/// Said in a hidden skill's place.
pub const NEUTRAL: &str = "a seen reaction";
/// Said in a reading's place.
pub const READING: &str = "a reading";
/// The words that name a kind seen, on a line that names a hidden skill or
/// `humans/doing_more`: its fields (`lamp_msgs::HumanDoingMore`), longest
/// first, and Seen tired's two trigger names.
pub const READINGS: [&str; 14] = [
    "desk_work_s_ago",
    "celebrate_seen",
    "stretch_s_ago",
    "stretch_seen",
    "tired_s_ago",
    "tired_seen",
    "drank_seen",
    "yawn_s_ago",
    "yawn_seen",
    "desk_work",
    "ate_seen",
    "desk_s",
    "stretch",
    "yawn",
];

/// Whether [`LABELS`] is on: read once, at the first line.
pub fn labels() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(LABELS).is_ok_and(|value| value == "on"))
}

fn hidden() -> &'static Mutex<BTreeSet<String>> {
    static HIDDEN: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    HIDDEN.get_or_init(|| {
        Mutex::new(
            crate::SEEN_PRODUCT
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
    })
}

/// `names` kept out of the journal from now on, while this process runs.
pub fn hide<'a>(names: impl IntoIterator<Item = &'a str>) {
    let mut hidden = hidden()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for name in names {
        if !hidden.contains(name) {
            hidden.insert(name.to_owned());
        }
    }
}

/// The skills kept out of the journal now.
pub fn hidden_now() -> BTreeSet<String> {
    hidden()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn tools() -> &'static Mutex<BTreeMap<String, Vec<String>>> {
    static TOOLS: OnceLock<Mutex<BTreeMap<String, Vec<String>>>> = OnceLock::new();
    TOOLS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// The functions each skill loaded is called by (its own `tool` and its
/// stop's), kept for [`line`]: a line naming the function of a skill
/// hidden at that time (`seen_remarks`) is redacted as one naming the
/// skill, whenever and by whomever the skill was hidden (the pre-review
/// on #10750: lamp-skills loads its skills by `Engine::replace`, after the
/// start, and a `seen_more` yes hides a name later still).
pub fn know_tools<'a>(skills: impl IntoIterator<Item = (&'a str, Vec<String>)>) {
    let mut tools = tools()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for (name, functions) in skills {
        tools.insert(name.to_owned(), functions);
    }
}

/// The functions of the skills of `hidden` known by [`know_tools`].
pub fn functions_of(hidden: &BTreeSet<String>) -> BTreeSet<String> {
    let tools = tools()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    hidden
        .iter()
        .filter_map(|name| tools.get(name))
        .flatten()
        .cloned()
        .collect()
}

/// Said in place of a kind on a line that names a hidden skill or its
/// function.
pub const KIND: &str = "\"<kind>\"";
/// Said in place of any other value given on such a line.
pub const VALUE: &str = "\"<value>\"";
/// The ways a stop's `how` is said as it is.
const HOWS: [&str; 3] = ["snooze", "off", "on"];
/// What a stop's refusal of a kind none of them is says before it
/// (`none of these is "tired"`).
const NONE_OF_THESE: &str = "none of these is ";

/// `line` as the journal says it: as it is with `labels`, else with each of
/// `hidden` as [`NEUTRAL`] and, on a line that named one, names one of
/// `functions` or names `humans/doing_more`, each of [`READINGS`] as a
/// whole word as [`READING`], each kind given as [`KIND`] and every other
/// value given (`"key":` and a string, list or object) as [`VALUE`], but a
/// `how` of [`HOWS`]: a kind in another form than a hidden name ("seen
/// drink", "Seen-Eat", "tired"), or the person's words in any field, still
/// say what was seen (the RL HOLD and the pre-review on #10750).
pub fn redact(
    line: &str,
    hidden: &BTreeSet<String>,
    functions: &BTreeSet<String>,
    labels: bool,
) -> String {
    if labels {
        return line.to_owned();
    }
    let named = hidden
        .iter()
        .chain(functions)
        .any(|name| line.contains(name.as_str()));
    if !named && !line.contains(crate::SEEN_MORE_TOPIC) {
        return line.to_owned();
    }
    let mut names: Vec<&String> = hidden.iter().collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut out = line.to_owned();
    for name in names {
        out = out.replace(name.as_str(), NEUTRAL);
    }
    for word in READINGS {
        out = whole_words(&out, word, READING);
    }
    values_blanked(&out)
}

/// `text` with the value of each `"key":` (a string, a list or an object;
/// a number or a yes-or-no is left) as [`KIND`] for `kind`, as it is for a
/// `how` of [`HOWS`], else as [`VALUE`]; and the word after
/// [`NONE_OF_THESE`] as [`KIND`].
fn values_blanked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // Where the next NONE_OF_THESE is in `text`, searched again only once
    // passed, so a long line is read once, not once a key.
    let mut next_none = text.find(NONE_OF_THESE);
    loop {
        let read = text.len() - rest.len();
        if next_none.is_some_and(|at| at < read) {
            next_none = text[read..].find(NONE_OF_THESE).map(|at| read + at);
        }
        let key = rest.find("\":").map(|at| (at, at + 2));
        let none = next_none.map(|at| (at - read, at - read + NONE_OF_THESE.len()));
        let Some((at, after)) = [key, none].into_iter().flatten().min() else {
            break;
        };
        let name = if Some((at, after)) == key {
            rest[..at].rsplit('"').next().unwrap_or("")
        } else {
            "kind"
        };
        out.push_str(&rest[..after]);
        let value = &rest[after..];
        let gap = value.len() - value.trim_start().len();
        let end = match value[gap..].chars().next() {
            Some('"' | '[' | '{') => value_end(&value[gap..]).map(|end| gap + end),
            _ => None,
        };
        let Some(end) = end else {
            rest = value;
            continue;
        };
        let given = &value[gap..end];
        if name == "how" && HOWS.iter().any(|how| given == format!("\"{how}\"")) {
            out.push_str(&value[..end]);
        } else {
            out.push_str(if name == "kind" { KIND } else { VALUE });
        }
        rest = &value[end..];
    }
    out.push_str(rest);
    out
}

/// Where the quoted string, list or object `value` begins with ends (just
/// past it), or none when it never closes.
fn value_end(value: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in value.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '[' | '{' => depth += 1,
            ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` with each `word` that stands alone (no letter, digit or `_` on
/// either side) as `with`.
fn whole_words(text: &str, word: &str, with: &str) -> String {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut before: Option<char> = None;
    while let Some(at) = rest.find(word) {
        let (head, tail) = rest.split_at(at);
        let last = head.chars().next_back().or(before);
        let after = tail[word.len()..].chars().next();
        out.push_str(head);
        if part(last) || part(after) {
            out.push_str(word);
        } else {
            out.push_str(with);
        }
        before = word.chars().next_back();
        rest = &tail[word.len()..];
    }
    out.push_str(rest);
    out
}

/// One journal line, to standard error: [`redact`]ed by [`hidden_now`]
/// unless [`labels`].
pub fn line(text: String) {
    let said = if labels() {
        text
    } else {
        let hidden = hidden()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let functions = functions_of(&hidden);
        redact(&text, &hidden, &functions, false)
    };
    std::eprintln!("{said}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four() -> BTreeSet<String> {
        crate::SEEN_PRODUCT
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    /// The RL HOLD on #10750: a kind sent in another form than a hidden
    /// name, or a plain word, is blanked on a line naming a hidden skill
    /// or its function, in a call's args and in a refusal.
    #[test]
    fn a_kind_in_any_form_is_never_named_with_the_switch_off() {
        let functions: BTreeSet<String> = ["seen_remarks".to_owned()].into();
        for kind in ["seen drink", "seen_tired", "Seen-Eat", "tired", "drinking"] {
            let args = format!(r#"{{"how":"off","kind":"{kind}"}}"#);
            let list = format!(r#"{{"how":"off","kind":["{kind}", "seen-celebrate"]}}"#);
            let lines = [
                format!(
                    "lamp-skills: seen-tired Triggered: the model called seen_remarks with {args}, for [\"seen-tired\"]"
                ),
                format!(
                    "lamp-skills: seen_remarks with {args} not run: Nothing changed: none of these is {kind:?}. The kinds are seen-celebrate, seen-drink; or leave the kind out."
                ),
                format!(
                    "lamp-skills: seen_remarks with {args} not run: Say how: snooze, off or on."
                ),
                format!("lamp-skills: seen_remarks with {list} not run: Say how."),
            ];
            for line in &lines {
                let said = redact(line, &four(), &functions, false);
                for word in ["drink", "eat", "tired", "celebrat"] {
                    assert!(!said.contains(word), "{word}: {said}");
                }
                assert!(said.contains(KIND), "{said}");
                assert_eq!(redact(line, &four(), &functions, true), *line);
            }
        }
        // Every other value the person's words could be in is blanked too,
        // and a `how` not one of the three (the pre-review on #10750).
        for args in [
            r#"{"how":"off","kind":{"name":"tired"}}"#,
            r#"{"how":"off","kind":"seen-drink","why":"stop saying I look tired"}"#,
            r#"{"how":"no more tired remarks"}"#,
        ] {
            let line = format!(
                "lamp-skills: seen_remarks with {args} not run: Say how: snooze, off or on."
            );
            let said = redact(&line, &four(), &functions, false);
            for word in ["drink", "eat", "tired", "celebrat"] {
                assert!(!said.contains(word), "{word}: {said}");
            }
        }
        assert_eq!(
            redact(
                r#"lamp-skills: seen_remarks with {"how":"off","all":true,"kind":"x"} not run"#,
                &four(),
                &functions,
                false
            ),
            r#"lamp-skills: seen_remarks with {"how":"off","all":true,"kind":"<kind>"} not run"#
        );
        // Another skill's kind is as it was.
        let other =
            r#"lamp-skills: wellbeing_nudges with {"how":"off","kind":"water"} not run: Say how."#;
        assert_eq!(redact(other, &four(), &functions, false), other);
        // A long line is read once (the re-review on #10750: the refusal's
        // words were searched for again at every key).
        let many: String = (0..20_000)
            .map(|at| format!(r#""k{at}":"tired","#))
            .collect();
        let long = format!(
            "lamp-skills: seen_remarks with {{{many}\"how\":\"off\"}} not run: none of these is \"tired\"."
        );
        let said = values_blanked(&long);
        assert!(!said.contains("tired"));
        assert_eq!(said.matches(VALUE).count(), 20_000);
        assert!(
            said.ends_with(r#""how":"off"} not run: none of these is "<kind>"."#),
            "{}",
            &said[said.len() - 80..]
        );
        // A value that never closes is left as it is.
        assert_eq!(
            values_blanked(r#"seen_remarks "kind":"wat"#),
            r#"seen_remarks "kind":"wat"#
        );
    }

    #[test]
    fn a_seen_reaction_is_never_named_with_the_switch_off() {
        let lines = [
            "lamp-skills: seen-drink Triggered: humans/doing_more has held for 0 s",
            "lamp-skills: seen-eat Done: look at the face: told the body; say: spoken",
            "lamp-skills: skill:seen-tired: humans/doing_more not given to it",
            "lamp-skills: seen-tired Triggered: yawn (humans/doing_more yawn_seen above 0)",
            "lamp-skills: seen-celebrate Asked: celebrate_seen rose",
        ];
        for line in lines {
            let said = redact(line, &four(), &none(), false);
            for word in crate::SEEN_PRODUCT
                .iter()
                .chain(["yawn", "yawn_seen", "celebrate_seen"].iter())
            {
                assert!(!said.contains(word), "{word} in {said}");
            }
            assert!(said.contains(NEUTRAL), "{said}");
            // On, as it was.
            assert_eq!(redact(line, &four(), &none(), true), line);
        }
        assert_eq!(
            redact(lines[0], &four(), &none(), false),
            "lamp-skills: a seen reaction Triggered: humans/doing_more has held for 0 s"
        );
        // Another skill's line is as it was, readings and all.
        let other = "lamp-skills: comfort-break Triggered: drank_seen above 1; yawn";
        assert_eq!(redact(other, &four(), &none(), false), other);
        // A word that only holds a reading's is left.
        assert_eq!(
            whole_words("yawning yawn_seen_x yawn.", "yawn", READING),
            "yawning yawn_seen_x a reading."
        );
    }

    #[test]
    fn the_four_and_any_name_hidden_stay_out() {
        hide(["tired-glow"]);
        let hidden = hidden_now();
        for name in crate::SEEN_PRODUCT.iter().chain(["tired-glow"].iter()) {
            assert!(hidden.contains(*name), "{name}");
        }
        let said = redact(
            "lamp-skills: tired-glow Done: light: shown",
            &hidden,
            &none(),
            false,
        );
        assert_eq!(said, "lamp-skills: a seen reaction Done: light: shown");
    }
}
