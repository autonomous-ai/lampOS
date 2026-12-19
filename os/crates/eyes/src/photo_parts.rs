//! A photo sent to the eyes in parts on the bus's private `eyes/photo`
//! (#10152, [`pai_msgs::known::PHOTO_SERVICE`]): the app's picture of a
//! person, which pai-cloud once wrote into a folder it shared with the eyes.
//! A bus call carries at most a datagram, so the bytes come in order, each
//! part at most [`PHOTO_PART_BYTES`], and are held here, in memory only:
//!
//! - one photo at a time: a part at 0 starts a new one and drops any other;
//! - at most [`PHOTO_MOST_BYTES`], and each part only where the last ended;
//! - a half-sent photo is dropped [`PHOTO_HALF_SENT_FOR`] after its last part
//!   ([`Parts::expire`]), and at once on `{"cancel":true}` or a part out of
//!   order;
//! - `{"remember":NAME}` hands the whole photo on ([`Step::Remember`]) and
//!   keeps nothing: the bytes are freed once the remember is answered.
use base64::{Engine, engine::general_purpose::STANDARD};
use pai_msgs::known::{PHOTO_HALF_SENT_FOR, PHOTO_MOST_BYTES, PHOTO_PART_BYTES};
use serde_json::{Value, json};
use std::time::Instant;

/// The photo being sent, if one is.
#[derive(Default)]
pub struct Parts {
    taking: Option<Taking>,
}

struct Taking {
    of: usize,
    bytes: Vec<u8>,
    last: Instant,
}

/// What a call comes to.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Answered here.
    Answer(Value),
    /// The whole photo, to remember under this name: answered by the camera
    /// loop, which holds the models.
    Remember(String, Vec<u8>),
}

/// A part as it comes.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    at: usize,
    of: usize,
    data: String,
}

/// The calls `eyes/photo` takes.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum Call {
    Part(Part),
    Remember(String),
    Cancel(bool),
}

fn error(code: &str) -> Step {
    Step::Answer(json!({ "error": code }))
}

impl Parts {
    /// What `body` comes to at `now`. A refusal drops the photo being sent,
    /// so a sender never goes on from a part the eyes did not keep.
    pub fn take(&mut self, body: &Value, now: Instant) -> Step {
        self.expire(now);
        let Ok(call) = serde_json::from_value::<Call>(body.clone()) else {
            self.taking = None;
            return error("not_understood");
        };
        match call {
            Call::Cancel(true) => {
                self.taking = None;
                Step::Answer(json!({"cancelled": true}))
            }
            Call::Cancel(false) => error("not_understood"),
            Call::Remember(name) => match self.taking.take() {
                Some(taking) if taking.bytes.len() == taking.of => {
                    Step::Remember(name, taking.bytes)
                }
                _ => error("incomplete"),
            },
            Call::Part(part) => {
                let data = match STANDARD.decode(part.data.as_bytes()) {
                    Ok(data) if !data.is_empty() && data.len() <= PHOTO_PART_BYTES => data,
                    _ => {
                        self.taking = None;
                        return error("bad_part");
                    }
                };
                if part.of == 0 || part.of > PHOTO_MOST_BYTES {
                    self.taking = None;
                    return error("too_large");
                }
                if part.at == 0 {
                    self.taking = Some(Taking {
                        of: part.of,
                        bytes: Vec::with_capacity(part.of),
                        last: now,
                    });
                }
                let Some(taking) = self.taking.as_mut().filter(|taking| {
                    taking.of == part.of
                        && taking.bytes.len() == part.at
                        && part
                            .at
                            .checked_add(data.len())
                            .is_some_and(|end| end <= part.of)
                }) else {
                    self.taking = None;
                    return error("out_of_order");
                };
                taking.bytes.extend_from_slice(&data);
                taking.last = now;
                Step::Answer(json!({"have": taking.bytes.len()}))
            }
        }
    }

    /// Drops a half-sent photo whose last part came [`PHOTO_HALF_SENT_FOR`]
    /// or more before `now`: whether one was.
    pub fn expire(&mut self, now: Instant) -> bool {
        let stale = self.taking.as_ref().is_some_and(|taking| {
            now.saturating_duration_since(taking.last) >= PHOTO_HALF_SENT_FOR
        });
        if stale {
            self.taking = None;
        }
        stale
    }

    /// The bytes held now, for the journal and tests.
    pub fn held(&self) -> usize {
        self.taking.as_ref().map_or(0, |taking| taking.bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn part(at: usize, of: usize, bytes: &[u8]) -> Value {
        json!({"part": {"at": at, "of": of, "data": STANDARD.encode(bytes)}})
    }

    /// A photo in three parts, then its remember: the whole photo handed on,
    /// and nothing held after.
    #[test]
    fn parts_in_order_make_the_photo_and_its_remember_takes_it_all() {
        let now = Instant::now();
        let photo: Vec<u8> = (0..PHOTO_PART_BYTES * 2 + 10).map(|n| n as u8).collect();
        let mut parts = Parts::default();
        let mut at = 0;
        for chunk in photo.chunks(PHOTO_PART_BYTES) {
            assert_eq!(
                parts.take(&part(at, photo.len(), chunk), now),
                Step::Answer(json!({"have": at + chunk.len()}))
            );
            at += chunk.len();
        }
        assert_eq!(parts.held(), photo.len());
        assert_eq!(
            parts.take(&json!({"remember": "Lan"}), now),
            Step::Remember("Lan".to_owned(), photo)
        );
        assert_eq!(parts.held(), 0);
        // Asked again, there is no photo.
        assert_eq!(
            parts.take(&json!({"remember": "Lan"}), now),
            Step::Answer(json!({"error": "incomplete"}))
        );
    }

    /// Out of order, too large, a part too big, a remember of half a photo,
    /// a cancel: each drops what was held.
    #[test]
    fn a_part_out_of_place_or_too_large_drops_the_photo() {
        let now = Instant::now();
        let mut parts = Parts::default();
        let started = |parts: &mut Parts| {
            assert_eq!(
                parts.take(&part(0, 10, b"abcde"), now),
                Step::Answer(json!({"have": 5}))
            );
        };
        started(&mut parts);
        assert_eq!(
            parts.take(&part(4, 10, b"x"), now),
            Step::Answer(json!({"error": "out_of_order"}))
        );
        assert_eq!(parts.held(), 0);
        started(&mut parts);
        assert_eq!(
            parts.take(&part(5, 10, b"too many bytes"), now),
            Step::Answer(json!({"error": "out_of_order"}))
        );
        started(&mut parts);
        assert_eq!(
            parts.take(&part(5, 11, b"fghij"), now),
            Step::Answer(json!({"error": "out_of_order"}))
        );
        assert_eq!(
            parts.take(&part(0, PHOTO_MOST_BYTES + 1, b"a"), now),
            Step::Answer(json!({"error": "too_large"}))
        );
        assert_eq!(
            parts.take(&part(0, 10, &[0; PHOTO_PART_BYTES + 1]), now),
            Step::Answer(json!({"error": "bad_part"}))
        );
        started(&mut parts);
        assert_eq!(
            parts.take(&json!({"remember": "Lan"}), now),
            Step::Answer(json!({"error": "incomplete"}))
        );
        assert_eq!(parts.held(), 0);
        started(&mut parts);
        assert_eq!(
            parts.take(&json!({"cancel": true}), now),
            Step::Answer(json!({"cancelled": true}))
        );
        assert_eq!(parts.held(), 0);
        started(&mut parts);
        assert_eq!(
            parts.take(&json!({"remember": "Lan", "photo": "app-1.jpg"}), now),
            Step::Answer(json!({"error": "not_understood"}))
        );
        assert_eq!(parts.held(), 0);
    }

    /// A new photo's first part drops the one half sent; one left half sent
    /// goes after its time.
    #[test]
    fn one_photo_at_a_time_and_a_half_sent_one_goes_after_its_time() {
        let now = Instant::now();
        let mut parts = Parts::default();
        parts.take(&part(0, 10, b"abcde"), now);
        assert_eq!(
            parts.take(&part(0, 4, b"wxyz"), now),
            Step::Answer(json!({"have": 4}))
        );
        assert_eq!(parts.held(), 4);
        parts.take(&part(0, 10, b"abcde"), now);
        assert!(!parts.expire(now + PHOTO_HALF_SENT_FOR - Duration::from_millis(1)));
        assert_eq!(parts.held(), 5);
        assert!(parts.expire(now + PHOTO_HALF_SENT_FOR));
        assert_eq!(parts.held(), 0);
        // A part after the time finds nothing to go on from.
        parts.take(&part(0, 10, b"abcde"), now);
        assert_eq!(
            parts.take(&part(5, 10, b"fghij"), now + PHOTO_HALF_SENT_FOR),
            Step::Answer(json!({"error": "out_of_order"}))
        );
    }
}
