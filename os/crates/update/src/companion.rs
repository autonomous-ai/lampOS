//! A part's other units, which a round carries beside its service (#3689,
//! item 2a, updater level 7; docs/updates.md, "A part's templates, sockets
//! and timers"): its templates (`lamp-<x>@.service`), sockets
//! (`lamp-<x>.socket`) and timers (`lamp-<x>.timer`).
//!
//! Each belongs to the part it starts through that part's `current` link:
//! a template by its own `ExecStart=`, a socket or a timer by the unit it
//! starts. One that starts anything else (the keeper's template, a fixed
//! path in `/usr/local/bin`; `lamp-update-back.timer`, whose service is the
//! fixed settings writer) belongs to no part, and no round carries it.
use crate::{manifest, unit};

/// The kinds of a part's other units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `lamp-<x>@.service`: written and reloaded, never restarted. Each
    /// instance a socket starts after the reload runs the new text.
    Template,
    /// `lamp-<x>.socket`: restarted if it was listening.
    Socket,
    /// `lamp-<x>.timer`: restarted if it was waiting.
    Timer,
}

/// The kind of a unit's name, when it is one of a part's other units.
pub fn kind(name: &str) -> Option<Kind> {
    let (stem, kind) = if let Some(stem) = name.strip_suffix("@.service") {
        (stem, Kind::Template)
    } else if let Some(stem) = name.strip_suffix(".socket") {
        (stem, Kind::Socket)
    } else if let Some(stem) = name.strip_suffix(".timer") {
        (stem, Kind::Timer)
    } else {
        return None;
    };
    manifest::is_binary_name(stem).then_some(kind)
}

// The unit stem can differ from the executable's (setup-wifi runs setup).
// A trigger and its owner must still belong to the same installed graph.
fn same_graph(name: &str, target: &str) -> bool {
    name.starts_with("pai-") == target.starts_with("pai-")
}

/// The unit a socket or a timer starts, as systemd reads it: its
/// `Service=` or `Unit=`, else the template of its name for a socket that
/// accepts each connection, else the service of its name. None for a
/// template, or a name that is not one of a part's.
pub fn starts(name: &str, text: &str) -> Option<String> {
    let (stem, section, key) = match kind(name)? {
        Kind::Template => return None,
        Kind::Socket => (name.strip_suffix(".socket")?, "Socket", "Service"),
        Kind::Timer => (name.strip_suffix(".timer")?, "Timer", "Unit"),
    };
    let started = last(text, section, key).map_or_else(
        || {
            // A boolean, as systemd reads one: in any case.
            let accepts = kind(name) == Some(Kind::Socket)
                && last(text, section, "Accept").is_some_and(|value| {
                    matches!(
                        value.to_ascii_lowercase().as_str(),
                        "yes" | "true" | "on" | "1"
                    )
                });
            if accepts {
                format!("{stem}@.service")
            } else {
                format!("{stem}.service")
            }
        },
        str::to_owned,
    );
    (same_graph(name, &started)
        && (manifest::is_unit_name(&started) || kind(&started) == Some(Kind::Template)))
    .then_some(started)
}

/// The part a unit of these kinds belongs to: the folder of its builds and
/// its binary, from the `ExecStart=` of the template, or of the unit the
/// socket or timer starts (its text from `text_of`). None when that does
/// not start a part through its `current` link, and for a socket that hands
/// its listener to one service rather than to a template's instance per
/// connection: systemd refuses to start such a socket again while its
/// service runs, so a round never restarts one.
pub fn part<'a>(
    name: &str,
    text: &str,
    text_of: impl Fn(&str) -> Option<&'a str>,
) -> Option<(String, String)> {
    let kind = kind(name)?;
    let owner = if kind == Kind::Template {
        unit::linked(text)?
    } else {
        let started = starts(name, text)?;
        // A socket starts a template's instances; a timer, a service.
        if (self::kind(&started) == Some(Kind::Template)) != (kind == Kind::Socket) {
            return None;
        }
        unit::linked(text_of(&started)?)?
    };
    (owner.0 != crate::own::FOLDER && same_graph(name, &owner.1)).then_some(owner)
}

/// The last value a unit gives `key` in its `[section]` (`Unit` of
/// `[Timer]`), as systemd reads a key set twice, with or without spaces
/// around its `=`. A key of another section, or in a comment, is not it.
fn last<'t>(text: &'t str, section: &str, key: &str) -> Option<&'t str> {
    let mut within = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            within = name == section;
        } else if within
            && !line.starts_with(['#', ';'])
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            found = Some(value.trim());
        }
    }
    found
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod rename_tests {
    use super::*;

    #[test]
    fn both_socket_layouts_find_their_own_template_and_program() {
        for (prefix, root) in [("lamp", "/opt/lampOS"), ("pai", "/opt/pai")] {
            let name = format!("{prefix}-setup-wifi.socket");
            let template = format!("{prefix}-setup-wifi@.service");
            let binary = format!("{prefix}-setup");
            let owner = format!("ExecStart={root}/setup/current/{binary} wifi %i");
            let text = "[Socket]\nAccept=yes";
            let expected = Some((format!("{root}/setup/"), binary));
            assert_eq!(part(&template, &owner, |_| None), expected);
            assert_eq!(
                part(&name, text, |unit| (unit == template.as_str())
                    .then_some(owner.as_str())),
                expected
            );
            let timer = format!("{prefix}-setup-check.timer");
            let trigger = format!("[Timer]\nUnit={prefix}-setup.service");
            assert_eq!(part(&timer, &trigger, |_| Some(owner.as_str())), expected);
        }
    }

    #[test]
    fn a_companion_cannot_switch_the_other_graph_or_the_updater() {
        assert_eq!(kind("pai-update-back.timer"), None);
        assert_eq!(kind("pai-update@.service"), None);
        assert_eq!(starts("pai-a.timer", "[Timer]\nUnit=lamp-a.service"), None);
        assert_eq!(
            starts("lamp-a.socket", "[Socket]\nService=pai-a@.service"),
            None
        );
        assert_eq!(
            part(
                "pai-a@.service",
                "ExecStart=/opt/lampOS/a/current/lamp-a",
                |_| None
            ),
            None
        );
        for program in [
            "ExecStart=/opt/lampOS/update/current/lamp-update",
            "ExecStart=/opt/pai/a/current/pai-a",
        ] {
            assert_eq!(part("lamp-a.timer", "[Timer]", |_| Some(program)), None);
        }
    }
}
