//! Score bands: how alike the seated person's print is to their own prints,
//! and how alike it is to everyone else's, read from the eyes' recognition
//! checks against the labels. The match bar is set from these bands on the
//! lamp's own frames, as V1 did (#299, #433), not from LFW's 0.363.

use crate::{labels::Labels, looks::Look};

/// The two bands, one value per check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bands {
    /// A known person seated: their print's likeness to their own prints.
    pub same: Vec<f32>,
    /// Anyone seated: the highest likeness to someone they are not. A
    /// stranger's every likeness is someone they are not.
    pub impostor: Vec<f32>,
}

impl Bands {
    /// Add another session's bands.
    pub fn add(&mut self, other: &Self) {
        self.same.extend_from_slice(&other.same);
        self.impostor.extend_from_slice(&other.impostor);
    }

    /// The share of the same-person band at or over `bar` (true accepts),
    /// and of the impostor band (false accepts).
    pub fn at(&self, bar: f32) -> (Option<f64>, Option<f64>) {
        let share = |values: &[f32]| {
            (!values.is_empty()).then(|| {
                values.iter().filter(|value| **value >= bar).count() as f64 / values.len() as f64
            })
        };
        (share(&self.same), share(&self.impostor))
    }
}

/// Read one session's bands: every check with a print between the session's
/// begin and end (a recording goes on after a session stopped early),
/// outside the grace after a change of the seat, while nobody was being
/// remembered.
pub fn bands(labels: &Labels, looks: &[Look]) -> Bands {
    let mut bands = Bands::default();
    for look in looks {
        let Some(check) = look
            .check
            .as_ref()
            .filter(|check| !check.likeness.is_empty())
        else {
            continue;
        };
        let within = (labels.start_ms..labels.end_ms).contains(&look.at_unix_ms);
        if !within || look.taking || labels.in_grace(look.at_unix_ms) {
            continue;
        }
        let Some(seated) = labels.seat_at(look.at_unix_ms) else {
            continue;
        };
        if labels.enrolled(seated)
            && let Some((_, own)) = check.likeness.iter().find(|(name, _)| name == seated)
        {
            bands.same.push(*own);
        }
        if let Some(highest) = check
            .likeness
            .iter()
            .filter(|(name, _)| name != seated)
            .map(|(_, how)| *how)
            .max_by(f32::total_cmp)
        {
            bands.impostor.push(highest);
        }
    }
    bands
}

/// Nearest-rank quantiles of a band: least, 5th, 50th, 95th, most.
pub fn quantiles(values: &[f32]) -> Option<[f32; 5]> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = |rank: f64| {
        let index = ((rank * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index]
    };
    Some([
        sorted[0],
        at(0.05),
        at(0.5),
        at(0.95),
        sorted[sorted.len() - 1],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        labels::tests::{begin, end, person, seat},
        looks::{Check, tests::look},
    };

    fn checked(at: u64, likeness: &[(&str, f32)]) -> Look {
        let mut look = look(at, None, Some("found"));
        look.check = Some(Check {
            print_ms: Some(150),
            likeness: likeness
                .iter()
                .map(|(name, how)| ((*name).to_owned(), *how))
                .collect(),
        });
        look
    }

    #[test]
    fn same_and_impostor_bands_follow_the_seat() {
        let labels = Labels::from_events(&[
            begin(
                0,
                1,
                vec![person("P1", true), person("P2", true), person("S1", false)],
            ),
            seat(0, Some("P1")),
            seat(20_000, Some("S1")),
            end(40_000),
        ])
        .unwrap();
        let looks = [
            checked(2_000, &[("P1", 0.6), ("P2", 0.1)]), // in the grace: left out
            checked(6_000, &[("P1", 0.55), ("P2", 0.12)]),
            checked(8_000, &[("P1", 0.48), ("P2", 0.2)]),
            checked(26_000, &[("P1", 0.31), ("P2", 0.05)]), // the stranger
            checked(41_000, &[("P1", 0.9), ("P2", 0.9)]),   // after the end: left out
        ];
        let bands = bands(&labels, &looks);
        assert_eq!(bands.same, vec![0.55, 0.48]);
        assert_eq!(bands.impostor, vec![0.12, 0.2, 0.31]);
        let (accept, false_accept) = bands.at(0.3);
        assert_eq!(accept, Some(1.0));
        assert!((false_accept.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(
            quantiles(&bands.impostor).unwrap(),
            [0.12, 0.12, 0.2, 0.31, 0.31]
        );
        assert_eq!(quantiles(&[]), None);
    }
}
