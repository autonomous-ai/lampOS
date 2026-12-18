//! Whether anyone is at the lamp, as the eyes say it on `room/presence`
//! (#1677, `docs/presence.md`): someone while a face was seen or a voice
//! heard within [`RoomPresence::SOMEONE_WITHIN_S`], or nobody, and for how
//! long; and `someone_now`, the same within [`RoomPresence::NOW_WITHIN_S`]
//! only. A face counts only when the detector is sure of it or it is near
//! ([`face_counts`]): a far face it is unsure of is most often no face at
//! all (the empty desk's six evenings, 5 Dec: 23 faces with nobody there,
//! each read as someone for 20 s; #10725's asset `lampos-rows-10725`,
//! `offline/presence-sources.txt`, part C).
//!
//! The body in view (`humans/bodies/tracked`, the eyes' own runs read back
//! off the bus) does two things ([`Away::body_run`]). A sure body
//! ([`crate::bodies::sure`]) holds someone a face or a voice showed, as a
//! face would, for a person whose face is out of view (head down writing,
//! turned away); it never begins anyone. And runs that find nobody to hold
//! end the 20 s pause: the 20 s is held while the eyes can't tell a glance
//! away from a leaving, not once they have looked and seen the room empty
//! ([`LOOKED_RUNS`]). How soon depends on what showed someone last
//! ([`Away::seen_empty_ends`]): a face that left with no sure body seen
//! after it, 3.5 s after it ([`FACE_LEFT_US`]); a body seen after the face,
//! or a voice, 5 s after it ([`RoomPresence::NOW_WITHIN_S`]); a body that
//! held someone alone for [`BODY_ALONE_US`] or more, not at all: the pause
//! holds its 20 s. A run on a dark picture ([`Away::lit`]) is no look: the
//! body runs on the plain picture, where MoveNet sees nothing in a dim
//! room. With no body runs (no NPU), the pause is 20 s as before.
//! The eyes own it
//! because they own the larger part of the evidence, the faces and the
//! body; the voice's lines come to them on `voice/heard`, as they do for
//! the mouth (`mesh::Heard`). Decided here once: the body's runs are gated
//! on it (`bodies::Worker::offer`). Pure arithmetic on the times it is
//! given: the bus is `bus_out`'s.
//!
//! Nothing is said while the eyes are not looking (the camera closed by the
//! privacy switch, a mute or the voice gone, or stalled): nobody can be said
//! to be away then, so the last value runs out and a reader knows nothing.
//! Looks are 250 to 600 ms apart while the camera is open, so none for
//! [`BLIND_AFTER_US`] is not looking, as Expression counts the eyes quiet
//! (`crates/expression/src/alive.rs`, `EYES_QUIET_US`). When looks come back
//! after that, the count of nobody begins again from then: what happened
//! while the eyes were shut is not known.
use pai_msgs::{RoomPresence, SeenBy};

/// No look for this long: the eyes are not looking.
pub const BLIND_AFTER_US: u64 = 5_000_000;

/// A face the detector is at least this sure of counts as someone, however
/// small: the voice's own bar for a face at the desk
/// (`known_faces::AT_DESK_CONFIDENCE`). On the empty desk's six evenings
/// (5 Dec) the faces found with nobody there scored 0.60 to 0.85, 20 of 23
/// under 0.70 (`lamp-vision-evals` `data/presence-20261215`; #10725's asset
/// `lampos-rows-10725`, `offline/presence-sources.txt`, part C).
pub const SURE_SCORE: f32 = 0.70;

/// A face at least this tall, as a share of the picture, counts as someone
/// however unsure: someone near the lamp (`who::NEAR_ENOUGH`). On the lamp's
/// desk sessions the tallest face of someone there scored under 0.70 in 56
/// of 12,685 looks, and was this tall or more in 55 of them (#10725's asset
/// `lampos-rows-10725`, `offline/presence-sources.txt`, part B).
pub const NEAR_TALL: f32 = crate::who::NEAR_ENOUGH;

/// Whether a face of `confidence`, `tall` a share of the picture's height
/// (the detector's own, before the picture's edge cuts it), shows someone at
/// the lamp: sure ([`SURE_SCORE`]) or near ([`NEAR_TALL`]).
pub fn face_counts(confidence: f32, tall: f32) -> bool {
    confidence >= SURE_SCORE || tall >= NEAR_TALL
}

/// A sure body holds someone at most this long after the last face or
/// voice: a coat on a chair, or a poster, is not someone all night. The
/// body's runs stop when `someone` does, so this bounds them too.
pub const BODY_HOLDS_AT_MOST_US: u64 = 600_000_000;

/// The body looked for and nobody found: this many runs since the newest
/// evidence with no sure body to hold it, the first and last at least
/// [`LOOKED_OVER_US`] apart. Past [`Away::seen_empty_ends`] that is nobody,
/// not a pause to hold through: the room is seen empty. Runs are 2 to 4 a
/// second while someone is there.
pub const LOOKED_RUNS: u32 = 3;
/// See [`LOOKED_RUNS`].
pub const LOOKED_OVER_US: u64 = 1_000_000;

/// A face that left with no sure body seen after it, the room then seen
/// empty: nobody this long after the face. At the presence material's
/// leavings (a cut to black, a walk to the whiteboard) the face and the body
/// go together, and each is scored from 3 s after the change: 5 s held each
/// 1 to 2 s too long. 3 s would be the scorer's own grace to the
/// tenth, with no room for the lamp saying it a little late; 3.5 s gave the
/// same on both bodies blocks as 3 s (1,108 and 1,109 of 1,122), one second
/// fewer on the lamp's desk sessions (4,014 of 4,030) and 20 more on AMI's
/// close-ups (29,475 of 30,800, where 5 s gave 29,520) (#11586's
/// pre-release asset `lampos-rows-11586`, `analysis/tuning-lamp-block.txt`,
/// `tuning-offline-sets.txt`, `heldout.txt`).
pub const FACE_LEFT_US: u64 = 3_500_000;

/// A sure body held at least this long after the newest face or voice is
/// a body seen after it: the person was still in view with their face out
/// of it, and the room seen empty ends someone only past
/// [`RoomPresence::NOW_WITHIN_S`], as before. This rule was chosen on
/// #11135's lamp-9e5f block, not on the tuning recordings, where a 3 s end
/// for every evidence tied it: on that block, head down, MoveNet found a
/// sure body a second after the face went, then none for 4.7 s, then sure
/// again (`lampos-rows-11586`, `analysis/head-down-heldout-245-285.txt`),
/// and a 3 s end lost 17 seconds there. A run on the face's own frame is
/// said within a few hundredths of a second of its look, a later look's at
/// least 250 ms after it; 0.25 s and 0.5 s were the same on the tuning
/// recordings, and 0.5 s leaves room for a run said late.
pub const BODY_AFTER_US: u64 = 500_000;

/// A sure body that held someone alone this long, no face or voice since:
/// head down writing, or turned away. The room seen empty is then no
/// leaving: MoveNet loses a bent or turned body as it loses a leaving one,
/// so the pause holds its [`RoomPresence::SOMEONE_WITHIN_S`] as it does
/// without body runs; readers that act on a leaving wait those 20 s anyway
/// (`pai_msgs::HeldPresence`). Chosen on the tuning recordings, as [`FACE_LEFT_US`]: 1 s
/// and 3 s gave the material's block the same, but 1 s held 15 more
/// false-present seconds on the lamp's desk sessions (people standing up
/// and leaving), 3 s none.
pub const BODY_ALONE_US: u64 = 3_000_000;

/// Under this mean luma a picture is dark: main's `dark::DARK_UNDER`
/// (#10729), which this lamp kit build (#11135's pre-rename head) lacks.
pub const DARK_UNDER: f32 = 70.0;

/// The picture's mean luma over the part the frame fills, from every second
/// row and column: main's `dark::luma` (#10729), copied for this lamp kit
/// build only.
pub fn mean_luma(picture: &crate::picture::Picture) -> f32 {
    use crate::picture::{HEIGHT, WIDTH};
    let (width, height) = picture.filled;
    let plane = WIDTH * HEIGHT;
    let (blue, green, red) = (
        &picture.planes[..plane],
        &picture.planes[plane..2 * plane],
        &picture.planes[2 * plane..3 * plane],
    );
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for y in (0..height.min(HEIGHT)).step_by(2) {
        let row = y * WIDTH;
        for x in (0..width.min(WIDTH)).step_by(2) {
            let at = row + x;
            sum += f64::from(0.299 * red[at] + 0.587 * green[at] + 0.114 * blue[at]);
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    (sum / f64::from(count)) as f32
}

/// The evidence so far, and what was last said.
#[derive(Debug, Default)]
pub struct Away {
    /// Since when the eyes have been looking this time, and their last look.
    looking: Option<(u64, u64)>,
    /// When a face was last seen or a voice last heard, which, and the last
    /// face's height as a share of the picture.
    someone_at_us: Option<u64>,
    by: Option<SeenBy>,
    face_tall: Option<f32>,
    /// When a sure body in view last held someone ([`Away::body_run`]).
    body_at_us: Option<u64>,
    /// The body runs since the newest evidence that found nobody to hold:
    /// the first's time, the last's, and how many.
    looked_us: Option<(u64, u64, u32)>,
    /// Whether the newest look's picture was dark ([`Away::lit`]).
    dark: bool,
    /// Whether someone was said to be there, and now, and when it was said.
    said: Option<(bool, Option<bool>, u64)>,
}

impl Away {
    /// A look at `now_us`, with the height of its largest face that counts
    /// ([`face_counts`]) as a share of the picture, if it found one.
    pub fn looked(&mut self, now_us: u64, face: Option<f32>) {
        let since = match self.looking {
            Some((since, last)) if now_us.saturating_sub(last) < BLIND_AFTER_US => since,
            _ => now_us,
        };
        self.looking = Some((since, now_us));
        if let Some(tall) = face {
            self.face_tall = Some(tall);
            self.seen(now_us, SeenBy::Face);
        }
    }

    /// The newest look's picture's mean luma (`dark::luma`): under
    /// `dark::DARK_UNDER` the body runs, on the plain picture, see nothing
    /// in a dim room, so a run that finds nobody then is no look at the room
    /// (CLAUDE.md's rule 8: a lamp that dims its own room and then takes the
    /// dark for nobody acts like a machine). Unknown, it is lit.
    pub fn lit(&mut self, luma: f32) {
        self.dark = luma < DARK_UNDER;
    }

    /// A voice heard at `at_us` (when the voice heard the words, never
    /// later than now).
    pub fn heard(&mut self, at_us: u64) {
        self.seen(at_us, SeenBy::Voice);
    }

    fn seen(&mut self, at_us: u64, by: SeenBy) {
        if self.someone_at_us.is_none_or(|at| at_us >= at) {
            self.someone_at_us = Some(at_us);
            self.by = Some(by);
        }
    }

    /// A body run said at `at_us` on `humans/bodies/tracked` (when it was
    /// said, never later than now), `sure` if it found a sure body
    /// (`bodies::sure`). A sure body holds someone a face or a voice showed
    /// and never begins anyone: it counts only while someone is at the lamp
    /// then, and within [`BODY_HOLDS_AT_MOST_US`] of the last face or voice;
    /// `by` stays that face or voice. Any other run since the newest evidence,
    /// on a picture that was not dark ([`Away::lit`]), is the body looked for
    /// and nobody found to hold ([`LOOKED_RUNS`]). A
    /// run said after nobody was said at or after its time comes too late:
    /// it would turn a leaving already said back into someone.
    pub fn body_run(&mut self, at_us: u64, sure: bool) {
        let Some((since, _)) = self.looking else {
            return;
        };
        if self
            .said
            .is_some_and(|(someone, _, said_us)| !someone && said_us >= at_us)
        {
            return;
        }
        let (Some(shown), Some(latest)) = (
            self.someone_at_us.filter(|at| *at >= since),
            self.latest(since),
        ) else {
            return;
        };
        let held = at_us.saturating_sub(shown) < BODY_HOLDS_AT_MOST_US;
        if sure && held && self.someone_at(latest, at_us) {
            if self.body_at_us.is_none_or(|at| at_us >= at) {
                self.body_at_us = Some(at_us);
            }
            return;
        }
        if at_us > latest && !self.dark {
            self.looked_us = Some(match self.looked_us {
                Some((first, last, runs)) if first > latest => {
                    (first, last.max(at_us), runs.saturating_add(1))
                }
                _ => (at_us, at_us, 1),
            });
        }
    }

    /// Whether someone is at the lamp at `at_us`, from the newest evidence
    /// at `latest`: within [`RoomPresence::SOMEONE_WITHIN_S`], a pause held
    /// while the eyes can't tell; but once the body was looked for since and
    /// nobody found ([`LOOKED_RUNS`] runs over [`LOOKED_OVER_US`]), nobody
    /// past [`Away::seen_empty_ends`]: the room is seen empty.
    fn someone_at(&self, latest: u64, at_us: u64) -> bool {
        let age = at_us.saturating_sub(latest);
        age < seconds_us(RoomPresence::SOMEONE_WITHIN_S)
            && !(self.looked_since(latest)
                && self.seen_empty_ends().is_some_and(|after| age >= after))
    }

    /// Whether the body was looked for and nobody found since `latest`
    /// ([`LOOKED_RUNS`] runs over [`LOOKED_OVER_US`]).
    fn looked_since(&self, latest: u64) -> bool {
        self.looked_us.is_some_and(|(first, last, runs)| {
            first > latest && runs >= LOOKED_RUNS && last - first >= LOOKED_OVER_US
        })
    }

    /// Why nobody is at the lamp at `now_us`, for the journal's line at a
    /// leaving: the room seen empty, so long after what showed someone last
    /// ([`Away::seen_empty_ends`]), or nothing for the 20 s. Counts only.
    pub fn left(&self, now_us: u64) -> String {
        let Some(latest) = self.looking.and_then(|(since, _)| self.latest(since)) else {
            return "nothing since the eyes began looking".into();
        };
        match self.seen_empty().filter(|(after, _)| {
            self.looked_since(latest) && now_us.saturating_sub(latest) >= *after
        }) {
            Some((after, what)) => format!(
                "the room seen empty, {} s after {what}",
                after as f64 / 1_000_000.0
            ),
            None if self.dark => format!(
                "nothing for {} s, the picture dark",
                RoomPresence::SOMEONE_WITHIN_S
            ),
            None => format!("nothing for {} s", RoomPresence::SOMEONE_WITHIN_S),
        }
    }

    /// How long after the newest evidence a room seen empty ends someone,
    /// by what showed them last; none when it doesn't, and the pause holds:
    /// - a sure body that held them alone for [`BODY_ALONE_US`] or more:
    ///   none (head down, turned away);
    /// - a sure body seen after the newest face or voice
    ///   ([`BODY_AFTER_US`]), or a voice (heard out of view, which an empty
    ///   view doesn't gainsay): [`RoomPresence::NOW_WITHIN_S`];
    /// - a face with no sure body seen after it: [`FACE_LEFT_US`].
    pub fn seen_empty_ends(&self) -> Option<u64> {
        self.seen_empty().map(|(after, _)| after)
    }

    /// [`Away::seen_empty_ends`], with what showed someone last, for the
    /// journal.
    fn seen_empty(&self) -> Option<(u64, &'static str)> {
        let alone = match (self.someone_at_us, self.body_at_us) {
            (Some(shown), Some(body)) => body.checked_sub(shown),
            _ => None,
        };
        let now = seconds_us(RoomPresence::NOW_WITHIN_S);
        match alone {
            Some(alone) if alone >= BODY_ALONE_US => None,
            Some(alone) if alone >= BODY_AFTER_US => Some((
                now,
                match self.by {
                    Some(SeenBy::Voice) => "a body seen after the voice",
                    _ => "a body seen after the face",
                },
            )),
            _ if self.by == Some(SeenBy::Voice) => Some((now, "a voice")),
            _ => Some((FACE_LEFT_US, "a face with no body seen after it")),
        }
    }

    /// The newest evidence since the eyes began looking at `since`: a face
    /// or a voice, or a body holding them; none with no face or voice since.
    fn latest(&self, since: u64) -> Option<u64> {
        let shown = self.someone_at_us.filter(|at| *at >= since)?;
        Some(
            self.body_at_us
                .filter(|at| *at >= since)
                .map_or(shown, |body| body.max(shown)),
        )
    }

    /// Why someone is there, for the journal: a face and how tall, or a
    /// voice. Counts only, no words.
    pub fn cause(&self) -> String {
        match self.by {
            Some(SeenBy::Face) => format!(
                "face, {:.2} of the picture tall",
                self.face_tall.unwrap_or(0.0)
            ),
            Some(SeenBy::Voice) => "voice".into(),
            None => "nothing".into(),
        }
    }

    /// Whether anyone is at the lamp at `now_us`, while the eyes look.
    pub fn now(&self, now_us: u64) -> Option<RoomPresence> {
        let (since, last) = self.looking?;
        if now_us.saturating_sub(last) >= BLIND_AFTER_US {
            return None;
        }
        // Evidence from before the eyes began looking this time is not
        // counted: who came and went while they were shut is not known.
        let from = self.latest(since);
        if let Some(at) = from.filter(|at| self.someone_at(*at, now_us)) {
            return Some(RoomPresence {
                someone: true,
                someone_now: Some(
                    now_us.saturating_sub(at) < seconds_us(RoomPresence::NOW_WITHIN_S),
                ),
                nobody_s: 0,
                by: self.by,
            });
        }
        // Nobody now either: a face that left with the room seen empty ends
        // `someone` at 3.5 s, and `someone_now` never says someone then.
        let away_us = now_us.saturating_sub(from.unwrap_or(since));
        Some(RoomPresence {
            someone: false,
            someone_now: Some(false),
            nobody_s: u32::try_from(away_us / 1_000_000).unwrap_or(u32::MAX),
            by: None,
        })
    }

    /// What to say at `now_us`, if anything: once a second while the eyes
    /// look ([`RoomPresence::EVERY`]), and at once when `someone` or
    /// `someone_now` changes.
    pub fn say(&mut self, now_us: u64) -> Option<RoomPresence> {
        let Some(now) = self.now(now_us) else {
            self.said = None;
            return None;
        };
        let every = RoomPresence::EVERY.as_micros() as u64;
        let due = self.said.is_none_or(|(someone, someone_now, at)| {
            someone != now.someone
                || someone_now != now.someone_now
                || now_us.saturating_sub(at) >= every
        });
        due.then(|| {
            self.said = Some((now.someone, now.someone_now, now_us));
            now
        })
    }
}

fn seconds_us(seconds: u32) -> u64 {
    u64::from(seconds) * 1_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    /// Looks every 500 ms from `from` to `to` (s), with a face or not.
    fn looks(away: &mut Away, from: u64, to: u64, face: bool) {
        let mut at = from * S;
        while at < to * S {
            away.looked(at, face.then_some(0.25));
            at += S / 2;
        }
    }

    /// Someone shown by a face (and now or not), or nobody for so long.
    fn present(someone: bool, now: bool, nobody_s: u32) -> Option<RoomPresence> {
        Some(RoomPresence {
            someone,
            someone_now: Some(now),
            nobody_s,
            by: someone.then_some(SeenBy::Face),
        })
    }

    #[test]
    fn nothing_is_said_before_the_eyes_look_or_once_they_stop() {
        let mut away = Away::default();
        assert_eq!(away.say(0), None);
        away.heard(0);
        assert_eq!(away.now(S), None, "a voice alone, with the eyes shut");
        looks(&mut away, 10, 20, false);
        assert_eq!(away.now(20 * S), present(false, false, 10));
        // The last look at 19.5 s: still looking at 24.4, not at 24.5.
        assert_eq!(away.now(24 * S + 400_000), present(false, false, 14));
        assert_eq!(away.now(24 * S + 500_000), None);
    }

    #[test]
    fn a_face_or_a_voice_is_someone_for_twenty_seconds_and_now_for_five() {
        let mut away = Away::default();
        looks(&mut away, 0, 30, true);
        assert_eq!(away.now(30 * S), present(true, true, 0));
        // The last face at 29.5 s; then empty looks. Now for 5 s after it,
        // someone for 20.
        looks(&mut away, 30, 60, false);
        assert_eq!(away.now(34 * S), present(true, true, 0));
        assert_eq!(
            away.now(34 * S + 500_000),
            present(true, false, 0),
            "not seen now"
        );
        assert_eq!(away.now(49 * S), present(true, false, 0), "a look away");
        assert_eq!(away.now(49 * S + 500_000), present(false, false, 20));
        assert_eq!(away.now(59 * S + 500_000), present(false, false, 30));
        // A voice heard out of the camera's view is someone too.
        away.heard(60 * S);
        looks(&mut away, 60, 90, false);
        let voiced = away.now(64 * S).unwrap();
        assert_eq!(
            (voiced.someone, voiced.someone_now, voiced.by),
            (true, Some(true), Some(SeenBy::Voice))
        );
        let voiced = away.now(79 * S).unwrap();
        assert_eq!(
            (voiced.someone, voiced.someone_now, voiced.by),
            (true, Some(false), Some(SeenBy::Voice))
        );
        assert_eq!(away.cause(), "voice");
        assert_eq!(away.now(89 * S), present(false, false, 29));
        // A face after it: the face is what showed someone, and how tall.
        looks(&mut away, 90, 91, true);
        assert_eq!(away.now(91 * S), present(true, true, 0));
        assert_eq!(away.cause(), "face, 0.25 of the picture tall");
    }

    #[test]
    fn after_the_eyes_were_shut_nobody_counts_again_from_when_they_look_again() {
        let mut away = Away::default();
        looks(&mut away, 0, 600, false);
        assert_eq!(away.now(600 * S), present(false, false, 600));
        // Shut for a minute (a mute), then looking again: who came and
        // went meanwhile is not known.
        looks(&mut away, 660, 700, false);
        assert_eq!(away.now(700 * S), present(false, false, 40));
        // A gap under five seconds (a stall, a camera reopened) counts on.
        looks(&mut away, 704, 710, false);
        assert_eq!(away.now(710 * S), present(false, false, 50));
        // A face seen just before the eyes shut is not someone after.
        let mut seen = Away::default();
        looks(&mut seen, 0, 10, true);
        looks(&mut seen, 16, 20, false);
        assert_eq!(seen.now(20 * S), present(false, false, 4));
    }

    #[test]
    fn it_is_said_once_a_second_and_at_once_when_someone_comes_or_goes() {
        let mut away = Away::default();
        let mut said = Vec::new();
        // The loop turns every 100 ms; a look every 500 ms; a face from 30 s.
        for turn in 0..600u64 {
            let at = turn * S / 10;
            if turn % 5 == 0 {
                away.looked(at, (300..310).contains(&turn).then_some(0.25));
            }
            if let Some(now) = away.say(at) {
                now.check().unwrap();
                said.push((at, now));
            }
        }
        // Once a second for a minute, and at once where someone came and went.
        let came = said
            .iter()
            .position(|(_, now)| now.someone)
            .expect("someone came");
        assert_eq!(said[came].0, 30 * S, "said at once");
        assert_eq!(said[came].1.someone_now, Some(true));
        assert_eq!(
            said[came - 1],
            (
                29 * S,
                RoomPresence {
                    someone: false,
                    someone_now: Some(false),
                    nobody_s: 29,
                    by: None,
                }
            )
        );
        // Not seen now from 5 s after the last face (30.5 s), said at once.
        let unseen = said
            .iter()
            .position(|(_, now)| now.someone && now.someone_now == Some(false))
            .map(|at| said[at])
            .unwrap();
        assert_eq!(
            unseen,
            (
                S * 355 / 10,
                RoomPresence {
                    someone: true,
                    someone_now: Some(false),
                    nobody_s: 0,
                    by: Some(SeenBy::Face),
                }
            )
        );
        // Someone until 20 s after the last face, nobody then.
        let went = said
            .iter()
            .rposition(|(_, now)| now.someone)
            .map(|at| said[at + 1])
            .unwrap();
        assert_eq!(
            went,
            (
                S * 505 / 10,
                RoomPresence {
                    someone: false,
                    someone_now: Some(false),
                    nobody_s: 20,
                    by: None,
                }
            )
        );
        assert!(said.windows(2).all(|pair| pair[1].0 - pair[0].0 <= S));
        assert_eq!(said.len(), 61, "{said:?}");
    }

    #[test]
    fn a_face_counts_when_sure_or_near() {
        // A far face the detector is unsure of, as the empty desk's evenings
        // found them: no one.
        assert!(!face_counts(0.62, 0.04));
        assert!(!face_counts(0.69, 0.099));
        // Sure, however small: someone across the room facing the lamp.
        assert!(face_counts(0.70, 0.03));
        // Near, however unsure: a guest at the desk turned sideways.
        assert!(face_counts(0.65, 0.18));
        assert!(face_counts(0.61, NEAR_TALL));
    }

    /// Head down writing, or turned away: the face gone, the body in view.
    #[test]
    fn a_sure_body_holds_someone_a_face_showed() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, true);
        // The face gone at 9.5 s; a sure body every 2 s until 40 s.
        let mut at = 10 * S;
        while at < 60 * S {
            away.looked(at, None);
            if at <= 40 * S && at.is_multiple_of(2 * S) {
                away.body_run(at, true);
            }
            at += S / 2;
        }
        let held = away.now(40 * S).unwrap();
        assert_eq!(
            (held.someone, held.someone_now, held.nobody_s, held.by),
            (true, Some(true), 0, Some(SeenBy::Face)),
            "the face's by, held by the body"
        );
        assert_eq!(away.now(44 * S), present(true, true, 0));
        assert_eq!(
            away.now(45 * S),
            present(true, false, 0),
            "not now 5 s after the last body"
        );
        assert_eq!(away.now(59 * S + S / 2), present(true, false, 0));
        assert_eq!(
            away.now(60 * S),
            present(false, false, 20),
            "nobody 20 s after it"
        );
        assert_eq!(away.cause(), "face, 0.25 of the picture tall");
    }

    /// A body run on a frame from just before a leaving was said, read just
    /// after: nobody stays nobody, never someone again.
    #[test]
    fn a_body_read_after_nobody_was_said_is_too_late() {
        let mut away = Away::default();
        let mut said = Vec::new();
        for turn in 0..300u64 {
            let at = turn * S / 10;
            if turn % 5 == 0 {
                away.looked(at, (turn < 10).then_some(0.25));
            }
            // The face's last look at 0.5 s; nobody said at 20.5 s. A body
            // from 20.45 s is read at 20.6 s.
            if turn == 206 {
                away.body_run(S * 2045 / 100, true);
            }
            if let Some(now) = away.say(at) {
                said.push(now.someone);
            }
        }
        let went = said.iter().position(|someone| !someone).unwrap();
        assert!(said[went..].iter().all(|someone| !someone), "{said:?}");
    }

    /// The face gone and the body looked for: runs that find nobody to hold
    /// (no body, or one not sure) end the pause 3.5 s after the face, not 20:
    /// a face that left with no body seen after it ([`FACE_LEFT_US`]).
    /// Fewer runs, or runs within a second, are not a look: the pause holds.
    #[test]
    fn the_body_looked_for_and_nobody_found_ends_the_pause() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, true);
        let mut at = 10 * S;
        while at < 30 * S {
            away.looked(at, None);
            away.body_run(at, false);
            at += S / 2;
        }
        assert_eq!(away.seen_empty_ends(), Some(FACE_LEFT_US));
        assert_eq!(away.now(12 * S + S / 2), present(true, true, 0));
        assert_eq!(
            away.now(13 * S),
            present(false, false, 3),
            "nobody now either"
        );
        assert_eq!(away.now(29 * S), present(false, false, 19));
        // A face again: someone, and the runs before it count no more.
        away.looked(30 * S, Some(0.25));
        looks(&mut away, 30, 37, false);
        assert_eq!(away.now(34 * S), present(true, true, 0));
        assert_eq!(away.now(36 * S), present(true, false, 0));
        // Two runs, half a second apart: the pause holds its 20 s.
        let mut few = Away::default();
        looks(&mut few, 0, 10, true);
        few.body_run(10 * S, false);
        few.body_run(10 * S + S / 2, false);
        looks(&mut few, 10, 30, false);
        assert_eq!(few.now(29 * S), present(true, false, 0));
        assert_eq!(few.now(29 * S + S / 2), present(false, false, 20));
    }

    /// The camera closes: a body run from its last frames, read after the
    /// last look, says nothing once the looks stop, and when they come back
    /// it counts for nothing, as a face from before would.
    #[test]
    fn a_body_run_read_after_the_last_look_as_the_camera_closes_changes_nothing() {
        let mut away = Away::default();
        // The last look at 9.5 s, with a face.
        looks(&mut away, 0, 10, true);
        away.body_run(9 * S + 800_000, true);
        away.body_run(16 * S, true);
        assert_eq!(away.now(14 * S), present(true, true, 0));
        assert_eq!(away.now(14 * S + S / 2), None, "not looking");
        assert_eq!(away.now(17 * S), None, "not looking");
        // Looking again from 30 s, nobody in view: nobody, counted from 30 s.
        looks(&mut away, 30, 32, false);
        assert_eq!(away.now(32 * S), present(false, false, 2));
    }

    #[test]
    fn a_body_never_begins_anyone() {
        // An empty room: a body (a poster, a coat) is nobody.
        let mut away = Away::default();
        looks(&mut away, 0, 30, false);
        away.body_run(29 * S, true);
        assert_eq!(away.now(30 * S), present(false, false, 30));
        // Someone left 20 s ago: a body after that begins nobody again.
        let mut left = Away::default();
        looks(&mut left, 0, 10, true);
        looks(&mut left, 10, 40, false);
        left.body_run(30 * S, true);
        assert_eq!(left.now(31 * S), present(false, false, 21));
        // A face from before the eyes were shut holds no body after.
        let mut shut = Away::default();
        looks(&mut shut, 0, 10, true);
        looks(&mut shut, 16, 20, false);
        shut.body_run(17 * S, true);
        assert_eq!(shut.now(18 * S), present(false, false, 2));
    }

    #[test]
    fn a_body_holds_at_most_ten_minutes_after_the_last_face_or_voice() {
        let mut away = Away::default();
        looks(&mut away, 0, 1, true);
        // The face at 0.5 s, then a body every 5 s for 15 minutes, looks
        // every 500 ms, fed up to each moment asked about.
        let mut at = S;
        let mut feed = |away: &mut Away, to: u64| {
            while at <= to {
                away.looked(at, None);
                if at.is_multiple_of(5 * S) {
                    away.body_run(at, true);
                }
                at += S / 2;
            }
        };
        // The last body that counts: 600 s, under 600 s after the face. The
        // runs after it hold nobody, and the body held them alone, so the
        // pause holds its 20 s: nobody at 620 s.
        feed(&mut away, 600 * S);
        assert_eq!(away.now(600 * S), present(true, true, 0));
        feed(&mut away, 619 * S + S / 2);
        assert_eq!(away.now(619 * S + S / 2), present(true, false, 0));
        feed(&mut away, 620 * S);
        assert_eq!(away.now(620 * S), present(false, false, 20));
        feed(&mut away, 899 * S + S / 2);
        assert_eq!(away.now(899 * S), present(false, false, 299));
        // A voice then: someone, and a body holds them again.
        away.heard(899 * S);
        looks(&mut away, 900, 910, false);
        away.body_run(910 * S, true);
        looks(&mut away, 910, 926, false);
        let voiced = away.now(925 * S).unwrap();
        assert_eq!(
            (voiced.someone, voiced.someone_now, voiced.by),
            (true, Some(false), Some(SeenBy::Voice))
        );
    }

    /// Looks every 500 ms from `from` to `to` (s) with no face, and a body
    /// run on each: sure while `sure` says so.
    fn runs(away: &mut Away, from: u64, to: u64, sure: impl Fn(u64) -> bool) {
        let mut at = from * S;
        while at < to * S {
            away.looked(at, None);
            away.body_run(at, sure(at));
            at += S / 2;
        }
    }

    /// Head down on lamp-9e5f (16 Dec, 250 to 256 s of the material): the
    /// face gone, a sure body a second after it, then none for 4.7 s, then
    /// sure again. A body seen after the face keeps the 5 s: the person is
    /// held through MoveNet's gap.
    #[test]
    fn a_body_seen_after_the_face_ends_no_sooner_than_five_seconds() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, true);
        // The face's last look at 9.5 s; a sure body at 10.5 s, none to 15 s,
        // sure from 15 s.
        runs(&mut away, 10, 15, |at| at == 10 * S + S / 2);
        assert_eq!(
            away.seen_empty_ends(),
            Some(seconds_us(RoomPresence::NOW_WITHIN_S))
        );
        assert_eq!(away.now(14 * S + S / 2), present(true, true, 0));
        runs(&mut away, 15, 20, |_| true);
        assert_eq!(away.now(20 * S), present(true, true, 0));
        // A body a quarter second after the face, on the face's own frame
        // said late: the face's 3.5 s.
        let mut same = Away::default();
        looks(&mut same, 0, 10, true);
        same.body_run(9 * S + 3 * S / 4, true);
        runs(&mut same, 10, 20, |_| false);
        assert_eq!(same.seen_empty_ends(), Some(FACE_LEFT_US));
        assert_eq!(same.now(13 * S), present(true, true, 0));
        assert_eq!(same.now(13 * S + S / 4), present(false, false, 3));
    }

    /// Head down writing for a while, held by the body alone: the body lost
    /// then is no leaving, and the pause holds its 20 s.
    #[test]
    fn a_body_that_held_them_alone_keeps_the_twenty_second_pause() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, true);
        // Sure from 10 s to 14 s (alone 4.5 s past the face at 9.5 s), then
        // runs that find none.
        runs(&mut away, 10, 40, |at| at <= 14 * S);
        assert_eq!(away.seen_empty_ends(), None);
        assert_eq!(away.now(18 * S + S / 2), present(true, true, 0));
        assert_eq!(away.now(19 * S), present(true, false, 0));
        assert_eq!(away.now(33 * S + S / 2), present(true, false, 0));
        assert_eq!(away.now(34 * S), present(false, false, 20));
        // Alone 3 s to the tenth (to 12.5 s): the pause, not the body's 5 s.
        let mut three = Away::default();
        looks(&mut three, 0, 10, true);
        runs(&mut three, 10, 40, |at| at <= 12 * S + S / 2);
        assert_eq!(three.seen_empty_ends(), None);
        assert_eq!(three.now(17 * S + S / 2), present(true, false, 0));
        assert_eq!(three.now(32 * S + S / 2), present(false, false, 20));
        // Alone under 3 s (to 12 s, 2.5 s past the face): the body's 5 s.
        let mut short = Away::default();
        looks(&mut short, 0, 10, true);
        runs(&mut short, 10, 30, |at| at <= 12 * S);
        assert_eq!(short.now(16 * S + S / 2), present(true, true, 0));
        assert_eq!(short.now(17 * S), present(false, false, 5));
        // The face again resets it: a face that leaves then ends at 3.5 s.
        looks(&mut away, 40, 41, true);
        runs(&mut away, 41, 50, |_| false);
        assert_eq!(away.seen_empty_ends(), Some(FACE_LEFT_US));
        assert_eq!(away.now(44 * S), present(false, false, 3));
    }

    /// A voice heard out of view isn't gainsaid by an empty view: its 5 s,
    /// as before.
    #[test]
    fn a_voice_with_the_room_seen_empty_keeps_five_seconds() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, false);
        away.heard(10 * S);
        runs(&mut away, 10, 30, |_| false);
        assert_eq!(
            away.seen_empty_ends(),
            Some(seconds_us(RoomPresence::NOW_WITHIN_S))
        );
        let voiced = away.now(14 * S + S / 2).unwrap();
        assert_eq!(
            (voiced.someone, voiced.someone_now, voiced.by),
            (true, Some(true), Some(SeenBy::Voice))
        );
        assert_eq!(away.now(15 * S), present(false, false, 5));
    }

    /// The journal's line at a leaving says why.
    #[test]
    fn a_leaving_says_why() {
        let mut face = Away::default();
        looks(&mut face, 0, 10, true);
        runs(&mut face, 10, 20, |_| false);
        assert_eq!(
            face.left(13 * S),
            "the room seen empty, 3.5 s after a face with no body seen after it"
        );
        let mut body = Away::default();
        looks(&mut body, 0, 10, true);
        runs(&mut body, 10, 20, |at| at == 11 * S);
        assert_eq!(
            body.left(16 * S),
            "the room seen empty, 5 s after a body seen after the face"
        );
        let mut voice = Away::default();
        looks(&mut voice, 0, 10, false);
        voice.heard(10 * S);
        runs(&mut voice, 10, 20, |_| false);
        assert_eq!(voice.left(15 * S), "the room seen empty, 5 s after a voice");
        // No body runs: the 20 s.
        let mut no_runs = Away::default();
        looks(&mut no_runs, 0, 10, true);
        looks(&mut no_runs, 10, 40, false);
        assert_eq!(no_runs.left(30 * S), "nothing for 20 s");
        // Runs on a dark picture: the 20 s, and why.
        let mut dark = Away::default();
        looks(&mut dark, 0, 10, true);
        dark.lit(30.0);
        runs(&mut dark, 10, 31, |_| false);
        assert_eq!(dark.left(30 * S), "nothing for 20 s, the picture dark");
        assert_eq!(
            Away::default().left(0),
            "nothing since the eyes began looking"
        );
    }

    /// A dim room: the body runs on the plain picture see nothing, and a run
    /// that finds nobody then is no look at the room. The pause holds its
    /// 20 s; lit again, the runs count again.
    #[test]
    fn in_a_dark_picture_a_run_that_finds_nobody_is_no_look() {
        let mut away = Away::default();
        looks(&mut away, 0, 10, true);
        away.lit(DARK_UNDER - 1.0);
        runs(&mut away, 10, 31, |_| false);
        assert_eq!(away.now(29 * S), present(true, false, 0));
        assert_eq!(away.now(29 * S + S / 2), present(false, false, 20));
        // Lit: a face, then the room seen empty ends it at 3.5 s.
        away.lit(DARK_UNDER);
        looks(&mut away, 40, 41, true);
        runs(&mut away, 41, 50, |_| false);
        assert_eq!(away.now(44 * S), present(false, false, 3));
    }

    /// Whatever ends `someone`, `someone_now` never says someone while it
    /// is false (`RoomPresence::check`).
    #[test]
    fn someone_now_never_outlasts_someone() {
        let mut away = Away::default();
        let mut at = 0;
        while at < 60 * S {
            away.looked(at, (at < 10 * S).then_some(0.25));
            if at >= 10 * S {
                away.body_run(at, false);
            }
            if let Some(now) = away.say(at) {
                now.check().unwrap();
            }
            at += S / 10;
        }
    }
}
