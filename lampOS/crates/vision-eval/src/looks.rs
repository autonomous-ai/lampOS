//! The lamp's answers, from the eyes' recording (`looks.jsonl`).
//!
//! The answer is the name a reader of the eyes would take as said: the name
//! held after a look, except while the last check left it unsure (the eyes
//! move the known file aside then, so the voice takes no name).

use serde::Deserialize;

/// The fields of a look line this crate reads; the rest are ignored.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Look {
    pub look: u64,
    pub at_unix_ms: u64,
    #[serde(default)]
    pub known: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub check: Option<Check>,
    #[serde(default)]
    pub taking: bool,
    /// The faces found, as fractions of the picture, with the detector's
    /// score; and which is the near face.
    #[serde(default)]
    pub faces: Vec<FaceBox>,
    #[serde(default)]
    pub near: Option<usize>,
}

/// A face's box as fractions of the picture, and the detector's score.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct FaceBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub score: f32,
}

/// A look's recognition check.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Check {
    #[serde(default)]
    pub print_ms: Option<u64>,
    #[serde(default)]
    pub likeness: Vec<(String, f32)>,
}

/// The answer after each look, in time order: (Unix ms, name said).
pub fn answers(looks: &[Look]) -> Vec<(u64, Option<String>)> {
    let mut sorted: Vec<&Look> = looks.iter().collect();
    sorted.sort_by_key(|look| (look.at_unix_ms, look.look));
    let mut unsure = false;
    sorted
        .into_iter()
        .map(|look| {
            if let Some(path) = look.path.as_deref() {
                unsure = path == "unprinted_unsure";
            }
            let said = if unsure || look.taking {
                None
            } else {
                look.known.clone()
            };
            (look.at_unix_ms, said)
        })
        .collect()
}

/// The answer standing at `at_ms`: the last look's at or before it.
pub fn answer_at(answers: &[(u64, Option<String>)], at_ms: u64) -> Option<&str> {
    let after = answers.partition_point(|(at, _)| *at <= at_ms);
    after
        .checked_sub(1)
        .and_then(|index| answers[index].1.as_deref())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn look(at: u64, known: Option<&str>, path: Option<&str>) -> Look {
        Look {
            look: at,
            at_unix_ms: at,
            known: known.map(str::to_owned),
            path: path.map(str::to_owned),
            check: None,
            taking: false,
            faces: Vec::new(),
            near: None,
        }
    }

    #[test]
    fn unsure_holds_no_name_until_the_next_check() {
        let answers = answers(&[
            look(1_000, Some("P1"), Some("found")),
            look(1_250, Some("P1"), None),
            look(3_000, Some("P1"), Some("unprinted_unsure")),
            look(3_250, Some("P1"), None),
            look(5_000, Some("P1"), Some("held")),
        ]);
        assert_eq!(answer_at(&answers, 999), None);
        assert_eq!(answer_at(&answers, 1_250), Some("P1"));
        assert_eq!(answer_at(&answers, 3_500), None);
        assert_eq!(answer_at(&answers, 5_100), Some("P1"));
    }

    #[test]
    fn a_recorded_line_reads() {
        let line = r#"{"look":7,"at_us":1,"at_unix_ms":1700,"frame":"000007.jpg","picture":[320,256],
            "faces":[{"x":0.4,"y":0.1,"width":0.2,"height":0.25,"score":0.9}],"near":0,
            "check":{"print_ms":150,"likeness":[["P1",0.52],["P2",0.1]]},"path":"found",
            "known":"P1","taking":false,"dropped":0}"#;
        let look: Look = serde_json::from_str(line).unwrap();
        assert_eq!(look.known.as_deref(), Some("P1"));
        assert_eq!((look.faces.len(), look.near), (1, Some(0)));
        assert_eq!(look.faces[0].height, 0.25);
        assert_eq!(look.check.unwrap().likeness[0], ("P1".to_owned(), 0.52));
    }
}
