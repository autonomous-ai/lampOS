//! Per-turn facts. The owner-scoped sources are resolved by the caller
//! under its current lease. Nothing here is cached between speakers.
use super::*;

#[derive(Default)]
pub(super) struct Snapshot {
    room: Option<String>,
    light: Option<String>,
    pub linked: Option<String>,
    pub skills: Option<String>,
    pub desk: Option<String>,
    pub care: Option<&'static str>,
    pub interrupted: Option<&'static str>,
}

impl Snapshot {
    pub fn read(bus: Option<&lamp_bus::Bus>) -> Self {
        Self {
            room: bus.and_then(crate::world_told::now),
            light: bus.and_then(crate::light_told::now),
            ..Self::default()
        }
    }

    /// Only counts leave the skill records. A named skill still needs
    /// the authorized lookup for its details.
    pub fn skill_counts() -> Option<String> {
        use crate::skill_about::{PRESENT_ENVIRONMENT, Places, skills};
        let present = std::env::var(PRESENT_ENVIRONMENT).as_deref() == Ok("on");
        let current = skills(&Places::product(None), lamp_ipc::monotonic_us(), present).ok()?;
        let mut counts = std::collections::BTreeMap::new();
        for skill in current {
            *counts.entry(skill.state.short()).or_insert(0usize) += 1;
        }
        let items: Vec<_> = counts
            .into_iter()
            .map(|(label, count)| format!("{count} {label}"))
            .collect();
        (!items.is_empty())
            .then(|| format!("Skills on this lamp (totals only): {}.", items.join(", ")))
    }

    pub fn note(self) -> Option<String> {
        let lines = [
            self.room.as_deref(),
            self.light.as_deref(),
            self.linked.as_deref(),
            self.skills.as_deref(),
            self.desk.as_deref(),
            self.care,
            self.interrupted,
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    pub fn care(&mut self, care: &crate::care_line::Care, request: u64, text: &str, caught: bool) {
        let now = Instant::now();
        let asks = care.holds(now) && crate::care_line::asks_who_to_call(text);
        self.care = if caught || asks {
            care.mark(now, asks);
            care.turn(request);
            crate::remember::keep_out(request);
            crate::care_line::hold_from_summary(request);
            Some(if care.owes(now) {
                crate::care_line::NOTE
            } else {
                crate::care_line::NOTE_SAID
            })
        } else {
            care.owes(now).then_some(crate::care_line::OWED_NOTE)
        };
    }

    // Keep visual evidence with the actual image, never in remembered
    // exchanges or on the next text-only round.
    pub fn without_picture(text: &str) -> &str {
        [false, true]
            .into_iter()
            .find_map(|told| {
                text.strip_suffix(crate::look_told::cant_tell_note(told))?
                    .strip_suffix("\n\n")
            })
            .unwrap_or(text)
    }

    pub fn picture(text: String, own: bool, picture: bool, told: bool) -> String {
        if own && picture {
            format!("{text}\n\n{}", crate::look_told::cant_tell_note(told))
        } else {
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_note_includes_only_the_current_speakers_facts() {
        let state = Snapshot {
            room: Some("quiet".into()),
            light: Some("blue".into()),
            linked: Some("mail".into()),
            skills: Some("resting".into()),
            desk: None,
            care: Some("support"),
            interrupted: Some("cut"),
        };
        assert_eq!(
            state.note().as_deref(),
            Some("quiet\nblue\nmail\nresting\nsupport\ncut")
        );
        assert_eq!(Snapshot::read(None).note(), None);
    }
    #[test]
    fn evidence_is_limited_to_the_current_look() {
        for (own, picture) in [(false, true), (true, false), (false, false)] {
            assert_eq!(Snapshot::picture("ask".into(), own, picture, false), "ask");
        }
        for told in [true, false] {
            let image = Snapshot::picture("ask".into(), true, true, told);
            assert_eq!(Snapshot::without_picture(&image), "ask");
            assert!(
                Snapshot::picture("ask".into(), true, true, told)
                    .ends_with(crate::look_told::cant_tell_note(told))
            );
        }
    }
}
