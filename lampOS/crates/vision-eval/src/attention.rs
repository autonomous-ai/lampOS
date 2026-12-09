//! The attention set's score (scholes-P3, #9639's review): each replayed
//! look's speaking (`lamp-eyes-replay --attention on`, `attention.jsonl`)
//! against the script's step tags (`timeline.jsonl`), so the windows and
//! denominators can be read and checked.
//!
//! - A look counts in the step it falls in, from `settle_us` after the step's
//!   stamp: the stamp is when the instruction is shown, and the first seconds
//!   are the sitter reading it.
//! - The sitter's face is the look's tallest. In a step tagged `two` that is
//!   an assumption (the colleague sits beside them), so those steps are
//!   given apart.
//! - A step tagged `speaks` expects the sitter talking; `silent`, not.
//!   Other steps aren't counted.
//! - Each look is `yes`, `no`, `unknown` or no face; caught is `yes` in a
//!   talking step, false is `yes` in a silent one, over all looks of that
//!   kind, with `unknown` and no face counted as not `yes`.

use serde::Deserialize;

use crate::script::Event;

/// Looks this long after a step's stamp are not counted.
pub const SETTLE_US: u64 = 3_000_000;

/// One line of the replay's `attention.jsonl`: only what the score reads.
#[derive(Clone, Debug, Deserialize)]
pub struct Look {
    pub at_us: u64,
    #[serde(default)]
    pub judged_us: Option<u64>,
    pub faces: Option<Vec<Face>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Face {
    pub height: f32,
    pub speaking: Option<String>,
}

/// One step's counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub step: String,
    pub talking: bool,
    pub two: bool,
    pub looks: u64,
    pub yes: u64,
    pub unknown: u64,
    pub no_face: u64,
}

/// The steps' counts, in the timeline's order, and the totals.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub steps: Vec<Counts>,
}

impl Report {
    /// Caught (talking looks `yes`) and false (silent looks `yes`), as
    /// (numerator, denominator), with `two` steps in or out.
    pub fn totals(&self, with_two: bool) -> ((u64, u64), (u64, u64)) {
        let mut caught = (0, 0);
        let mut false_ = (0, 0);
        for counts in self.steps.iter().filter(|counts| with_two || !counts.two) {
            let into = if counts.talking {
                &mut caught
            } else {
                &mut false_
            };
            into.0 += counts.yes;
            into.1 += counts.looks;
        }
        (caught, false_)
    }
}

/// The counted steps from a timeline: name, tags, start and end (the next
/// step's or the session's end) on the looks' clock.
fn spans(events: &[Event]) -> Vec<(String, Vec<String>, u64, u64)> {
    let mut steps: Vec<(String, Vec<String>, u64)> = Vec::new();
    let mut end = u64::MAX;
    for event in events {
        match event {
            Event::Step {
                at_us, step, tags, ..
            } => steps.push((step.clone(), tags.clone(), *at_us)),
            Event::End { at_us, .. } => end = *at_us,
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (index, (step, tags, start)) in steps.iter().enumerate() {
        let until = steps.get(index + 1).map_or(end, |next| next.2);
        out.push((step.clone(), tags.clone(), *start, until));
    }
    out
}

/// The attention score of one session.
pub fn score(events: &[Event], looks: &[Look], settle_us: u64) -> Report {
    let mut report = Report::default();
    for (step, tags, start, end) in spans(events) {
        let has = |tag: &str| tags.iter().any(|t| t == tag);
        let talking = has("speaks");
        if !talking && !has("silent") {
            continue;
        }
        let mut counts = Counts {
            step,
            talking,
            two: has("two"),
            ..Counts::default()
        };
        for look in looks {
            let at = look.judged_us.unwrap_or(look.at_us);
            if at < start.saturating_add(settle_us) || at >= end {
                continue;
            }
            counts.looks += 1;
            let tallest = look
                .faces
                .as_ref()
                .and_then(|faces| faces.iter().max_by(|a, b| a.height.total_cmp(&b.height)));
            match tallest.and_then(|face| face.speaking.as_deref()) {
                Some("yes") => counts.yes += 1,
                Some("unknown") => counts.unknown += 1,
                Some(_) => {}
                None => counts.no_face += 1,
            }
        }
        report.steps.push(counts);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, tags: &[&str], at_us: u64) -> Event {
        Event::Step {
            at_unix_ms: 0,
            at_us,
            person: "PA".into(),
            step: name.into(),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
        }
    }

    fn look(at_us: u64, speaking: &[(&str, f32)]) -> Look {
        Look {
            at_us,
            judged_us: None,
            faces: Some(
                speaking
                    .iter()
                    .map(|(state, height)| Face {
                        height: *height,
                        speaking: Some(state.to_string()),
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn looks_count_in_their_step_after_its_settle() {
        let s = 1_000_000;
        let events = vec![
            step("ask", &["facing", "speaks"], 0),
            step("quiet", &["facing", "silent"], 10 * s),
            step("leave", &[], 20 * s),
        ];
        let looks = vec![
            // In the settle: not counted.
            look(s, &[("no", 0.3)]),
            look(4 * s, &[("yes", 0.3)]),
            look(5 * s, &[("unknown", 0.3)]),
            look(6 * s, &[("no", 0.3)]),
            // The quiet step: one false, one fine; the tallest face counts.
            look(14 * s, &[("yes", 0.3), ("no", 0.1)]),
            look(15 * s, &[("no", 0.3), ("yes", 0.1)]),
            // A look with no frame.
            Look {
                at_us: 16 * s,
                judged_us: None,
                faces: None,
            },
            // The uncounted step.
            look(22 * s, &[("yes", 0.3)]),
        ];
        let report = score(&events, &looks, 3 * s);
        assert_eq!(report.steps.len(), 2);
        assert_eq!(
            (
                report.steps[0].looks,
                report.steps[0].yes,
                report.steps[0].unknown
            ),
            (3, 1, 1)
        );
        assert_eq!(
            (
                report.steps[1].looks,
                report.steps[1].yes,
                report.steps[1].no_face
            ),
            (3, 1, 1)
        );
        assert_eq!(report.totals(true), ((1, 3), (1, 3)));
    }

    #[test]
    fn a_looks_judging_time_places_it_and_two_steps_can_be_left_out() {
        let s = 1_000_000;
        let events = vec![
            step("ask", &["speaks"], 0),
            step("each_other", &["speaks", "two"], 10 * s),
        ];
        // Captured in the first step, judged in the second.
        let mut late = look(9 * s, &[("yes", 0.3)]);
        late.judged_us = Some(13 * s);
        let looks = vec![look(5 * s, &[("yes", 0.3)]), late];
        let report = score(&events, &looks, 3 * s);
        assert_eq!(report.totals(true).0, (2, 2));
        assert_eq!(report.totals(false).0, (1, 1));
    }
}
