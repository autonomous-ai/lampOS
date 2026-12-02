//! How far a replay (`lamp-eyes-replay`) agrees with what the lamp decided
//! on the same recording: per look (the faces, the near face, the check's
//! likeness, its path and the name held) and per second (the answer the
//! scorer reads). The replay is trusted to measure a change only when the
//! per-second answers agree on at least [`TRUSTED`] of the session's seconds
//! (`docs/vision-eval.md`, "Replay").

use std::collections::BTreeMap;

use crate::{
    labels::Labels,
    looks::{self, Look},
};

/// A box's edges may differ by this share of the picture and still agree.
pub const BOX_WITHIN: f32 = 0.01;
/// A likeness may differ by this much and still agree.
pub const LIKENESS_WITHIN: f32 = 0.01;
/// The share of seconds whose answers must agree for the replay to be trusted.
pub const TRUSTED: f64 = 0.99;

/// Where a look first differs, in the order the eyes make a look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The faces found, their count or a box past [`BOX_WITHIN`].
    Faces,
    /// Which face is the near one.
    Near,
    /// A check on one and not the other.
    Check,
    /// The check's likeness, by person, past [`LIKENESS_WITHIN`].
    Likeness,
    /// The path the check took, with the same inputs.
    Path,
    /// The name held after the look, with the same check.
    Known,
    /// A look in one and not the other.
    Missing,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Faces => "faces",
            Self::Near => "near face",
            Self::Check => "check made",
            Self::Likeness => "likeness",
            Self::Path => "path",
            Self::Known => "name held",
            Self::Missing => "look missing",
        }
    }
}

/// One look that differs, where it first does, and the two sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub look: u64,
    pub kind: Kind,
    pub recorded: String,
    pub replayed: String,
}

/// The agreement, counted over the session's looks and seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agreement {
    pub looks: u32,
    pub faces: u32,
    pub near: u32,
    /// Looks with a check on both sides, and those whose likeness agrees.
    pub checks: u32,
    pub likeness: u32,
    pub paths: u32,
    pub known: u32,
    pub most_box: f32,
    pub most_likeness: f32,
    pub seconds: u32,
    pub seconds_same: u32,
    pub differences: Vec<Difference>,
}

impl Agreement {
    /// The share of seconds whose answers agree, if any were scored.
    pub fn per_second(&self) -> Option<f64> {
        (self.seconds > 0).then(|| f64::from(self.seconds_same) / f64::from(self.seconds))
    }

    pub fn trusted(&self) -> bool {
        self.per_second().is_some_and(|share| share >= TRUSTED)
    }

    /// How many looks first differ in each way.
    pub fn by_kind(&self) -> BTreeMap<Kind, u32> {
        let mut counts = BTreeMap::new();
        for difference in &self.differences {
            *counts.entry(difference.kind).or_insert(0) += 1;
        }
        counts
    }
}

fn boxes_differ(recorded: &Look, replayed: &Look) -> Option<f32> {
    if recorded.faces.len() != replayed.faces.len() {
        return None;
    }
    Some(
        recorded
            .faces
            .iter()
            .zip(&replayed.faces)
            .flat_map(|(a, b)| {
                [
                    (a.x - b.x).abs(),
                    (a.y - b.y).abs(),
                    (a.width - b.width).abs(),
                    (a.height - b.height).abs(),
                ]
            })
            .fold(0.0, f32::max),
    )
}

/// The largest likeness difference over the people on both sides; none if
/// they name different people.
fn likeness_differs(recorded: &Look, replayed: &Look) -> Option<f32> {
    let (a, b) = (recorded.check.as_ref()?, replayed.check.as_ref()?);
    let mut a: Vec<&(String, f32)> = a.likeness.iter().collect();
    let mut b: Vec<&(String, f32)> = b.likeness.iter().collect();
    a.sort_by(|x, y| x.0.cmp(&y.0));
    b.sort_by(|x, y| x.0.cmp(&y.0));
    if a.len() != b.len() || a.iter().zip(&b).any(|(x, y)| x.0 != y.0) {
        return None;
    }
    Some(
        a.iter()
            .zip(&b)
            .map(|(x, y)| (x.1 - y.1).abs())
            .fold(0.0, f32::max),
    )
}

/// Compare the replay's looks with the lamp's, over the session's time.
pub fn agree(labels: &Labels, recorded: &[Look], replayed: &[Look]) -> Agreement {
    let mut agreement = Agreement::default();
    let within = |look: &Look| (labels.start_ms..labels.end_ms).contains(&look.at_unix_ms);
    let by_number: BTreeMap<u64, &Look> = replayed.iter().map(|look| (look.look, look)).collect();
    for look in recorded.iter().filter(|look| within(look)) {
        agreement.looks += 1;
        let Some(other) = by_number.get(&look.look) else {
            agreement.differences.push(Difference {
                look: look.look,
                kind: Kind::Missing,
                recorded: "a look".into(),
                replayed: "none".into(),
            });
            continue;
        };
        let mut first: Option<Difference> = None;
        let mut differ = |kind: Kind, recorded: String, replayed: String| {
            if first.is_none() {
                first = Some(Difference {
                    look: look.look,
                    kind,
                    recorded,
                    replayed,
                });
            }
        };
        match boxes_differ(look, other) {
            Some(most) if most <= BOX_WITHIN => agreement.faces += 1,
            moved => differ(
                Kind::Faces,
                format!("{} faces", look.faces.len()),
                match moved {
                    Some(most) => format!("a box {most:.3} away"),
                    None => format!("{} faces", other.faces.len()),
                },
            ),
        }
        if let Some(most) = boxes_differ(look, other) {
            agreement.most_box = agreement.most_box.max(most);
        }
        if look.near == other.near {
            agreement.near += 1;
        } else {
            differ(
                Kind::Near,
                format!("{:?}", look.near),
                format!("{:?}", other.near),
            );
        }
        match (&look.check, &other.check) {
            (Some(_), Some(_)) => {
                agreement.checks += 1;
                match likeness_differs(look, other) {
                    Some(most) => {
                        agreement.most_likeness = agreement.most_likeness.max(most);
                        if most <= LIKENESS_WITHIN {
                            agreement.likeness += 1;
                        } else {
                            differ(Kind::Likeness, "likeness".into(), format!("{most:.3} away"));
                        }
                    }
                    None => differ(
                        Kind::Likeness,
                        format!("{:?}", names(look)),
                        format!("{:?}", names(other)),
                    ),
                }
                if look.path == other.path {
                    agreement.paths += 1;
                } else {
                    differ(
                        Kind::Path,
                        format!("{:?}", look.path),
                        format!("{:?}", other.path),
                    );
                }
            }
            (None, None) => {}
            _ => differ(
                Kind::Check,
                format!("{}", look.check.is_some()),
                format!("{}", other.check.is_some()),
            ),
        }
        if look.known == other.known {
            agreement.known += 1;
        } else {
            differ(
                Kind::Known,
                format!("{:?}", look.known),
                format!("{:?}", other.known),
            );
        }
        agreement.differences.extend(first);
    }
    let (said, replay_said) = (looks::answers(recorded), looks::answers(replayed));
    for second in labels.seconds().keys() {
        agreement.seconds += 1;
        agreement.seconds_same += u32::from(
            looks::answer_at(&said, second + 999) == looks::answer_at(&replay_said, second + 999),
        );
    }
    agreement
}

fn names(look: &Look) -> Vec<&str> {
    look.check.as_ref().map_or_else(Vec::new, |check| {
        check
            .likeness
            .iter()
            .map(|(name, _)| name.as_str())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        labels::tests::{begin, end, person, seat},
        looks::{Check, FaceBox, tests::look},
    };

    fn seen(at: u64, known: Option<&str>, path: Option<&str>, likeness: Option<f32>) -> Look {
        let mut look = look(at, known, path);
        look.look = at / 250;
        look.faces = vec![FaceBox {
            x: 0.4,
            y: 0.3,
            width: 0.1,
            height: 0.2,
            score: 0.9,
        }];
        look.near = Some(0);
        look.check = likeness.map(|how| Check {
            print_ms: Some(150),
            likeness: vec![("PA".into(), how)],
        });
        look
    }

    fn labels() -> Labels {
        Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(0, Some("PA")),
            end(20_000),
        ])
        .unwrap()
    }

    #[test]
    fn the_same_looks_agree_everywhere() {
        let recorded: Vec<Look> = (0..80)
            .map(|index| seen(index * 250, Some("PA"), Some("found"), Some(0.7)))
            .collect();
        let agreement = agree(&labels(), &recorded, &recorded);
        assert_eq!(agreement.looks, 80);
        assert_eq!(
            (agreement.faces, agreement.paths, agreement.known),
            (80, 80, 80)
        );
        assert!(agreement.differences.is_empty());
        assert_eq!(agreement.per_second(), Some(1.0));
        assert!(agreement.trusted());
    }

    #[test]
    fn a_difference_is_named_where_it_first_shows() {
        let recorded: Vec<Look> = (0..80)
            .map(|index| seen(index * 250, Some("PA"), Some("found"), Some(0.7)))
            .collect();
        let mut replayed = recorded.clone();
        // A box moved: the faces differ, whatever follows.
        replayed[3].faces[0].x += 0.05;
        replayed[3].path = Some("let_go".into());
        // A likeness within the tolerance, then one past it.
        replayed[5].check.as_mut().unwrap().likeness[0].1 = 0.705;
        replayed[6].check.as_mut().unwrap().likeness[0].1 = 0.6;
        // The same inputs, another path and no name, for 2 s of looks.
        for look in &mut replayed[40..48] {
            look.path = Some("let_go".into());
            look.known = None;
        }
        let agreement = agree(&labels(), &recorded, &replayed);
        let kinds = agreement.by_kind();
        assert_eq!(kinds[&Kind::Faces], 1);
        assert_eq!(kinds[&Kind::Likeness], 1);
        assert_eq!(kinds[&Kind::Path], 8);
        assert_eq!(agreement.differences[0].look, 3);
        assert!((agreement.most_likeness - 0.1).abs() < 1e-6);
        // 2 of 20 seconds answer differently: under the bar.
        assert_eq!((agreement.seconds_same, agreement.seconds), (18, 20));
        assert!(!agreement.trusted());
    }

    #[test]
    fn looks_outside_the_session_and_missing_ones() {
        let mut recorded: Vec<Look> = (0..80)
            .map(|index| seen(index * 250, Some("PA"), None, None))
            .collect();
        // After the end: not compared.
        recorded.push(seen(30_000, Some("PA"), None, None));
        let replayed: Vec<Look> = recorded[..79].to_vec();
        let agreement = agree(&labels(), &recorded, &replayed);
        assert_eq!(agreement.looks, 80);
        assert_eq!(agreement.by_kind()[&Kind::Missing], 1);
    }
}
