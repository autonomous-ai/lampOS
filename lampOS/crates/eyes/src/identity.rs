//! The eyes' identity decision for one recognition check, made a function of
//! its inputs so that a replay of recorded looks runs the same code as the
//! lamp (scholes-P1, `docs/vision-eval.md`, "Replay").
//!
//! [`check`] takes the decision's state ([`State`], borrowed from the eyes'
//! own or owned by a replay), the check's print and near face, and the
//! check's time, and decides who is held after it: matched, matched again at
//! the lower bar, held through a miss, held with nobody near at their place,
//! let go, or cleared. It changes the state and returns what was decided
//! ([`Decision`]); the look loop (`run()` in `main.rs`) does the side effects
//! from it: the known file, the bus's familiar level, the faces from photos,
//! and the recording's path. The decision's own journal lines are said here,
//! in the order the loop said them; the one said after the known file is
//! written comes back as [`Printed::gap`].
//!
//! No clock is read here: `now` is the check's time, so a replay drives it
//! from the recorded looks. What else the loop does to the hold on every look
//! and before a check (`Held::looked`, `Held::saw_near_at`, `Held::follow`,
//! `Held::follow_near`) stays where it is, in that order, as library calls a
//! replay makes the same way.

use std::time::{Duration, Instant};

use crate::{
    faces::Face,
    facing,
    who::{self, Held, People, Recent, Rematch, StickyLook, Takeover, Uncounted, Unprinted},
};

/// Who is held: their name, the likeness of the match, and when it was last
/// renewed.
pub type Known = (String, f32, Instant);

/// The state the decision reads and changes.
pub struct State<'a> {
    pub people: &'a People,
    pub recent: &'a mut Recent,
    pub held: &'a mut Held,
    pub takeover: &'a mut Takeover,
    pub known: &'a mut Option<Known>,
    /// `LAMP_FACE_MISMATCH_LETS_GO`: its limits, if on, and the clear
    /// prints not like the one held so far.
    pub mismatch: &'a mut Mismatch,
}

/// The check's near face: its passing id while speaking is judged, the
/// detector's score, its box's centre across, in pixels, and how well it is
/// seen ([`near`] makes one from the detector's face).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near<'a> {
    pub id: Option<&'a str>,
    pub score: f32,
    pub center: f32,
    /// The distance between the eyes' marks, in the picture's pixels.
    pub eyes_px: f32,
    /// How far the head is turned, in degrees (`facing::yaw_deg`), none if
    /// the marks cannot say.
    pub turned_deg: Option<f32>,
    /// How far the eye line tilts from level, in degrees, either way.
    pub tilted_deg: Option<f32>,
    /// Whether its box reaches the picture's edge, the face cut off there.
    pub at_edge: bool,
}

/// How near a box may come to the picture's edge, in its pixels, and still
/// count as whole ([`Near::at_edge`]).
pub const EDGE_PX: f32 = 1.0;

/// The near face `face`, on passing id `id`, in a picture `filled` large
/// (`Picture::filled`), as the decision reads it: the look loop and the
/// replay both make it here.
pub fn near<'a>(face: &Face, filled: (usize, usize), id: Option<&'a str>) -> Near<'a> {
    let (wide, tall) = (filled.0 as f32, filled.1 as f32);
    let at_edge = face.x <= EDGE_PX
        || face.y <= EDGE_PX
        || face.x + face.width >= wide - EDGE_PX
        || face.y + face.height >= tall - EDGE_PX;
    let ((ax, ay), (bx, by)) = (face.marks[0], face.marks[1]);
    let (across, down) = (bx - ax, by - ay);
    let eyes_px = across.hypot(down);
    let tilted_deg = (eyes_px > 1e-6 && across.is_finite() && down.is_finite()).then(|| {
        let degrees = down.atan2(across).to_degrees();
        // The marks' order says which eye is which; either way, the tilt.
        if degrees > 90.0 {
            180.0 - degrees
        } else if degrees < -90.0 {
            -180.0 - degrees
        } else {
            degrees
        }
        .abs()
    });
    Near {
        id,
        score: face.score,
        center: face.x + face.width / 2.0,
        eyes_px,
        turned_deg: facing::yaw_deg(&face.marks),
        tilted_deg,
        at_edge,
    }
}

/// `LAMP_FACE_MISMATCH_LETS_GO=on`: while a name is held, clear prints not
/// like the held person let them go ([`Gate`]); a print not clear enough
/// counts neither for nor against that, and is decided as before.
pub const MISMATCH_ENVIRONMENT: &str = "LAMP_FACE_MISMATCH_LETS_GO";

/// What makes a print clear enough to count, how many clear prints under
/// the bar let the one held go, and how many prints under it of any score.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    /// Clear prints in a row under [`Gate::below`], with no clear print at
    /// or over it between, that let go.
    pub after: u32,
    /// The likeness to the one held under which a clear print is not them.
    pub below: f32,
    /// The least detector score, the fewest pixels between the eyes, and
    /// the most turn and tilt, in degrees, of a clear print.
    pub least_score: f32,
    pub least_eyes_px: f32,
    pub most_turned_deg: f32,
    pub most_tilted_deg: f32,
    /// The slow rule: prints in a row under [`Gate::below`], clear or not,
    /// with no counted print at or over it between, that let go (0: never).
    /// A check with no print, a face cut off by the picture's edge
    /// ([`Near::at_edge`]) or one the detector scored under
    /// [`Gate::least_any_score`] counts neither way.
    pub after_any: u32,
    pub least_any_score: f32,
    /// The slow rule counts only a face seen from the front enough: at
    /// least this many pixels between the eyes, and turned at most this many
    /// degrees (a turn it can't read counts only with no limit, 180).
    pub least_any_eyes_px: f32,
    pub most_any_turned_deg: f32,
    /// A print of a new face away from the one held's place
    /// (`who::Held::keeps_away`, sticky T3) counts in neither run while the
    /// held face itself was seen at its place within this many milliseconds
    /// (`who::Held::seen_within`): two faces in view, the one held still
    /// there. 0: it counts, as before.
    pub away_while_seen_ms: u64,
}

impl Gate {
    /// The product's limits, chosen on the replay of the solo session and
    /// the dry run (scholes-P1, `docs/vision-eval.md`, "The mismatch
    /// switch"), then the score lowered from 0.87 to 0.80 by the live
    /// session on lamp-6baf (4 Dec): a printed face the detector scored
    /// 0.73 to 0.86 kept the name at 0.87; at 0.80 every fake lets go on
    /// all five recordings, and at 0.75 PA's own name is let go once.
    ///
    /// The slow rule's face seen from the front (8 px between the eyes, 45
    /// deg) and a face away from their place uncounted while they were seen
    /// there within 3 s, from the live row on lamp-6baf (7 Dec): the owner,
    /// side-on to the lamp at a monitor with fake faces on it, was let go 12
    /// times in 20 minutes by the slow rule. Their prints had 6 px between
    /// the eyes and 90 deg of turn at the median; the fakes 19 px and 19
    /// deg. Run again on its checks, the let-gos fall from 16 to 3 (one while
    /// they worked, two as a fake took their place); the six recorded
    /// sessions score the same on every row, wrong names, holds and swaps.
    pub const PRODUCT: Self = Self {
        after: 3,
        below: who::HOLD_LIKENESS,
        least_score: 0.80,
        least_eyes_px: 8.0,
        most_turned_deg: 30.0,
        most_tilted_deg: 10.0,
        after_any: 6,
        least_any_score: 0.70,
        least_any_eyes_px: 8.0,
        most_any_turned_deg: 45.0,
        away_while_seen_ms: 3000,
    };

    /// [`Gate::PRODUCT`], with [`STRICT_HOLD`] as its bar when `strict`
    /// (`LAMP_FACE_STRICT_MATCH`).
    pub fn of(strict: bool) -> Self {
        if strict {
            Self {
                below: STRICT_HOLD,
                ..Self::PRODUCT
            }
        } else {
            Self::PRODUCT
        }
    }

    /// Whether the near face's print counts in the slow rule: a whole face
    /// the detector scored at least [`Gate::least_any_score`], seen from the
    /// front enough ([`Gate::least_any_eyes_px`], [`Gate::most_any_turned_deg`]).
    pub fn counted(&self, near: &Near<'_>) -> bool {
        !near.at_edge
            && near.score >= self.least_any_score
            && near.eyes_px >= self.least_any_eyes_px
            && near
                .turned_deg
                .map_or(self.most_any_turned_deg >= 180.0, |degrees| {
                    degrees <= self.most_any_turned_deg
                })
    }

    /// Whether the near face is seen well enough for its print to count.
    pub fn clear(&self, near: &Near<'_>) -> bool {
        !near.at_edge
            && near.score >= self.least_score
            && near.eyes_px >= self.least_eyes_px
            && near
                .turned_deg
                .is_some_and(|degrees| degrees <= self.most_turned_deg)
            && near
                .tilted_deg
                .is_some_and(|degrees| degrees <= self.most_tilted_deg)
    }
}

/// The switch's limits, if on, and the run of clear prints not like the
/// one held.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mismatch {
    pub gate: Option<Gate>,
    /// Clear prints under the bar in a row, and prints of any score.
    count: u32,
    slow: u32,
    /// Whose run it is: a new name held starts it again.
    of: Option<String>,
}

impl Mismatch {
    pub fn new(gate: Option<Gate>) -> Self {
        Self {
            gate,
            ..Self::default()
        }
    }

    /// On with the product's limits when the environment says `on`, the
    /// strict bar under them with `LAMP_FACE_STRICT_MATCH=on`
    /// ([`Gate::of`]).
    pub fn from_environment() -> Self {
        let on = std::env::var(MISMATCH_ENVIRONMENT).ok().as_deref() == Some("on");
        Self::new(on.then(|| Gate::of(strict_on())))
    }
}

/// The bars the decision matches at: the product's ([`Bars::PRODUCT`]), or
/// others for the replay's tuning (`lamp-eyes-replay --bars`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bars {
    /// A match ([`who::SAME_PERSON`]).
    pub same: f32,
    /// T7's match again of someone matched recently
    /// ([`who::REMATCH_LIKENESS`]).
    pub rematch: f32,
}

impl Bars {
    pub const PRODUCT: Self = Self {
        same: who::SAME_PERSON,
        rematch: who::REMATCH_LIKENESS,
    };

    /// `LAMP_FACE_STRICT_MATCH=on`: a match at [`STRICT_SAME`]; T7's
    /// rematch as before.
    pub const STRICT: Self = Self {
        same: STRICT_SAME,
        rematch: who::REMATCH_LIKENESS,
    };

    /// [`Bars::STRICT`] with the switch, else [`Bars::PRODUCT`].
    pub fn of(strict: bool) -> Self {
        if strict { Self::STRICT } else { Self::PRODUCT }
    }
}

/// `LAMP_FACE_STRICT_MATCH=on` (off unless set): a match needs
/// [`STRICT_SAME`] instead of `who::SAME_PERSON` (0.363), and a miss still
/// like the one held, the hold's and the mismatch's bar, [`STRICT_HOLD`]
/// instead of `who::HOLD_LIKENESS` (0.30). Chosen on the replay of one
/// person and generated strangers and checked on a held-out exam recording
/// (scholes-P1, `docs/vision-eval.md`, "The strict match switch").
pub const STRICT_ENVIRONMENT: &str = "LAMP_FACE_STRICT_MATCH";
pub const STRICT_SAME: f32 = 0.45;
pub const STRICT_HOLD: f32 = 0.36;

/// Whether `LAMP_FACE_STRICT_MATCH` is `on`.
pub fn strict_on() -> bool {
    std::env::var(STRICT_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// `LAMP_FACE_REMATCH_HELD_ONLY=on` (off unless set, with
/// `LAMP_FACE_STICKY`): T7's rematch at [`Bars::rematch`] only for the one
/// held, only while their face was seen within the sticky hold
/// (`who::STICKY_HOLD`, 30 s, [`Held::keeps_face`]), and only on their own
/// or followed passing id ([`Held::on_held_face`]); any other face needs a
/// match at the bar ([`rematch_allowed`]). Off, a face on a new id while the
/// owner is still held (within 30 s) or after their hold lapsed (within
/// `who::REMATCH_WITHIN`, 10 minutes) is matched to them at 0.30, so a
/// stranger who sits down after the owner takes their name on one such
/// check. Strangers reach 0.30 on 4.8 % of checks and lookalikes on 12 %. It
/// costs the owner a little: a face lost for over 30 s, or seen again on a
/// new id that isn't followed, needs the match's bar again (0.45 with
/// `LAMP_FACE_STRICT_MATCH`), and replayed on AMI the owner's looks named
/// fell from 98.6 % to 98.0 % (`docs/vision-eval.md`, "T7's rematch against
/// strangers").
pub const REMATCH_HELD_ONLY_ENVIRONMENT: &str = "LAMP_FACE_REMATCH_HELD_ONLY";

/// Whether `LAMP_FACE_REMATCH_HELD_ONLY` is `on`.
pub fn rematch_held_only_on() -> bool {
    std::env::var(REMATCH_HELD_ONLY_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Whether T7 may match again on this check: always with
/// `LAMP_FACE_REMATCH_HELD_ONLY` off (`held_only`); with it on, only while
/// someone is held (`held_name`), their face seen within the sticky hold,
/// and the near face (`near_id`) on their own or followed id.
pub fn rematch_allowed(
    held_only: bool,
    held_name: Option<&str>,
    held: &Held,
    now: Instant,
    near_id: Option<&str>,
) -> bool {
    !held_only || (held_name.is_some() && held.keeps_face(now) && held.on_held_face(near_id))
}

/// One recognition check, as the decision reads it.
#[derive(Clone, Copy, Debug)]
pub struct Check<'a> {
    /// The near face's print, none when none was read (turned, covered, or
    /// nobody near).
    pub print: Option<&'a [f32]>,
    pub near: Option<Near<'a>>,
    /// The check's time: a match is stamped with it.
    pub now: Instant,
    /// `LAMP_FACE_TAKEOVER_SCORE` (`who::takeover_score_on`).
    pub takeover_score: bool,
    /// `LAMP_FACE_REMATCH_HELD_ONLY` ([`rematch_held_only_on`]): T7 only for
    /// the one held.
    pub rematch_held_only: bool,
    /// The bars it matches at.
    pub bars: Bars,
}

/// The way the check went, as the recording names it (`--record on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// A print: nobody matched near the held face's place, kept as nobody near.
    Away,
    /// A print: the one held kept through a miss or a takeover's first look.
    Held,
    /// The same, the hold carried to a followed passing id.
    Carried,
    /// A print matched again at the lower bar (T7).
    Rematched,
    /// A print matched at the bar.
    Found,
    /// A print that matched nobody: the one held let go.
    LetGo,
    /// No print, the one held kept.
    UnprintedSure,
    /// No print, the one held kept but unsure.
    UnprintedUnsure,
    /// No print and nobody kept: nobody known at the lamp.
    Cleared,
    /// Clear prints not like the one held, enough in a row: let go
    /// (`LAMP_FACE_MISMATCH_LETS_GO`).
    Mismatched,
    /// Prints of any score not like the one held, [`Gate::after_any`] in a
    /// row: let go (`LAMP_FACE_MISMATCH_LETS_GO`'s slow rule).
    MismatchedSlow,
}

impl Path {
    /// The name the recording writes.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Away => "away",
            Self::Held => "held",
            Self::Carried => "carried",
            Self::Rematched => "rematched",
            Self::Found => "found",
            Self::LetGo => "let_go",
            Self::UnprintedSure => "unprinted_sure",
            Self::UnprintedUnsure => "unprinted_unsure",
            Self::Cleared => "cleared",
            Self::Mismatched => "mismatched",
            Self::MismatchedSlow => "mismatched_slow",
        }
    }
}

/// What a check with a print decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub path: Path,
    /// The one held kept (held, carried or away): the known file is kept, not
    /// rewritten, and no visit is counted.
    pub held: bool,
    /// Matched again at the lower bar: written as held, never as a match.
    pub rematched: bool,
    /// The hold carried to a followed passing id.
    pub carried: bool,
    /// A face from a photo the print matched, when nobody else did.
    pub matched: Option<String>,
    /// The journal line after a gap (`who::gap_told`), said once the known
    /// file is written.
    pub gap: Option<String>,
}

/// What a check decided.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Printed(Printed),
    /// No print, the one held kept: [`Unprinted::Sure`] or
    /// [`Unprinted::Unsure`], never [`Unprinted::LetGo`].
    Unprinted(Unprinted),
    /// No print and nobody kept.
    Cleared,
}

impl Decision {
    /// The way it went, as the recording names it.
    pub fn path(&self) -> Path {
        match self {
            Self::Printed(printed) => printed.path,
            Self::Unprinted(Unprinted::Unsure) => Path::UnprintedUnsure,
            Self::Unprinted(_) => Path::UnprintedSure,
            Self::Cleared => Path::Cleared,
        }
    }
}

/// Decide one check. `photo` says whose face from a photo the print is, if
/// anyone's; it is asked only when nobody known matched.
pub fn check(
    state: &mut State<'_>,
    look: Check<'_>,
    photo: impl FnOnce(&[f32]) -> Option<String>,
) -> Decision {
    let near_id = look.near.and_then(|near| near.id);
    if let Some(print) = look.print {
        if let Some(decision) = mismatched(state, print, look.near, look.bars, look.now) {
            return decision;
        }
        return Decision::Printed(printed(state, look, print, near_id, photo));
    }
    if let Some(unprinted) = state
        .known
        .is_some()
        .then(|| state.held.unprinted(look.now, look.near.is_some(), near_id))
        .filter(|unprinted| *unprinted != Unprinted::LetGo)
    {
        // No print, within the hold (`LAMP_FACE_FULL_CROP` or
        // `LAMP_FACE_KNOWN_HOLD` on): the one known stays, as they were, only
        // if nobody is near or the near face has their passing id
        // (`who::Held::keeps_unprinted`, #3285). With `LAMP_FACE_KNOWN_UNSURE`
        // on, any near face holds too, and nobody near, but unsure: the voice
        // waits for a print before a line is theirs (`who::Held::unprinted`,
        // #5738).
        if let Some(known) = state.known.as_mut() {
            known.2 = look.now;
        }
        // Their face on its id, unprinted (turned, covered): the sticky hold
        // counts from here (T3). Nobody near renews nothing.
        if look.near.is_some() && unprinted == Unprinted::Sure {
            state.held.seen_theirs(look.now);
        }
        return Decision::Unprinted(unprinted);
    }
    // Nobody near: nobody known at the lamp.
    if state.held.on() {
        state.held.let_go();
        state.takeover.reset();
        *state.known = None;
    }
    Decision::Cleared
}

/// With LAMP_FACE_MISMATCH_LETS_GO, a clear print while a name is held: one
/// under [`Gate::below`] to the one held, with nobody else matched (another
/// enrolled person is the takeover's, T4), adds to the run; one at or over
/// it ends the run. The run reaching [`Gate::after`] lets the one held go at
/// once, on any hold, their own unbroken id too, and forgets that they
/// matched recently, so the next name needs a match at the bar, not T7's
/// rematch at the lower one (a fake face at 0.303 was rematched as the one
/// let go, in the solo session's third hold). A print not clear enough
/// neither adds to the run nor ends it, and is decided as before, and so is
/// a print of a face away from the held one's place on a new id
/// while the held face is still seen there ([`Gate::away_while_seen_ms`]).
fn mismatched(
    state: &mut State<'_>,
    print: &[f32],
    near: Option<Near<'_>>,
    bars: Bars,
    now: Instant,
) -> Option<Decision> {
    let gate = state.mismatch.gate?;
    let name = state.known.as_ref()?.0.clone();
    if state.mismatch.of.as_deref() != Some(name.as_str()) {
        state.mismatch.count = 0;
        state.mismatch.slow = 0;
        state.mismatch.of = Some(name.clone());
    }
    if state
        .people
        .who_at(print, bars.same)
        .is_some_and(|(found, _)| !who::is_same_name(&found, &name))
    {
        return None;
    }
    // A new face away from the one held's place (sticky T3): nobody at their
    // place, so its print counts neither way. On lamp-6baf (7 Dec) fake faces
    // on a monitor beside the owner, frontal and bigger in the picture than
    // the owner's side-on face, made most of the slow rule's let-gos.
    // Only while the held face was seen at its place just now: a face away
    // from it after they left is someone else's turn, and counts.
    if gate.away_while_seen_ms > 0
        && state
            .held
            .seen_within(now, Duration::from_millis(gate.away_while_seen_ms))
        && near.is_some_and(|near| {
            near.id
                .is_some_and(|id| state.held.keeps_away(now, false, Some((id, near.center))))
        })
    {
        return None;
    }
    let likeness = state.people.likeness_to(&name, print)?;
    let clear = near.is_some_and(|near| gate.clear(&near));
    // The slow rule's prints: whole faces scored at least its floor. On the
    // exam a face cut off at the picture's top gave 16 prints under 0.01 to
    // 0.17 of the person held, scored 0.78 to 0.89.
    let counted = near.is_some_and(|near| gate.counted(&near));
    // Like them: each run ends on a print it counts.
    if likeness >= gate.below {
        if counted {
            state.mismatch.slow = 0;
        }
        if clear {
            state.mismatch.count = 0;
        }
        return None;
    }
    state.mismatch.slow += u32::from(counted);
    state.mismatch.count += u32::from(clear);
    let path = if clear && state.mismatch.count >= gate.after {
        eprintln!(
            "lamp-eyes: {} clear prints in a row under {} to the one held: let go (LAMP_FACE_MISMATCH_LETS_GO)",
            gate.after, gate.below
        );
        Path::Mismatched
    } else if gate.after_any > 0 && state.mismatch.slow >= gate.after_any {
        eprintln!(
            "lamp-eyes: {} prints in a row under {} to the one held, of any score: let go (LAMP_FACE_MISMATCH_LETS_GO)",
            gate.after_any, gate.below
        );
        Path::MismatchedSlow
    } else {
        return None;
    };
    state.held.let_go();
    state.takeover.reset();
    state.recent.clear();
    *state.known = None;
    state.mismatch.count = 0;
    state.mismatch.slow = 0;
    state.mismatch.of = None;
    Some(Decision::Printed(Printed {
        path,
        held: false,
        rematched: false,
        carried: false,
        matched: None,
        gap: None,
    }))
}

fn printed(
    state: &mut State<'_>,
    look: Check<'_>,
    print: &[f32],
    near_id: Option<&str>,
    photo: impl FnOnce(&[f32]) -> Option<String>,
) -> Printed {
    let now = look.now;
    let mut found = state
        .people
        .who_at(print, look.bars.same)
        .map(|(name, likeness)| (name, likeness, now));
    // A T7 rematch is written held, never as a real match (Friday's P1 on
    // #7933).
    let mut rematched = false;
    // A rematch of another than the one held: its likeness, not taken
    // (`who::held_rematch`).
    let mut refused: Option<f32> = None;
    let held_name: Option<String> = state.known.as_ref().map(|known| known.0.clone());
    if state.held.is_sticky() {
        match found.as_ref() {
            Some((name, ..)) => state.recent.matched(name, now),
            // With LAMP_FACE_REMATCH_HELD_ONLY, no T7 but for the held face,
            // seen within the sticky hold, on its own or followed id: any
            // other face needs a match at the bar.
            None if !rematch_allowed(
                look.rematch_held_only,
                held_name.as_deref(),
                state.held,
                now,
                near_id,
            ) => {}
            // T7: someone matched in the last ten minutes, again at the lower
            // bar when nobody else scores higher; while someone is held, only
            // them. No name in the journal.
            None => {
                let people = state.people;
                let rematch = state.recent.rematch_at(
                    now,
                    |name| people.likeness_to(name, print),
                    people.best_likeness(print).map(|(how, _)| how),
                    look.bars.rematch,
                );
                match who::held_rematch(rematch, held_name.as_deref()) {
                    Some(Rematch::Taken(name, likeness)) => {
                        rematched = true;
                        eprintln!(
                            "lamp-eyes: matched again at {likeness:.3}, someone matched within {} min (bar {})",
                            who::REMATCH_WITHIN.as_secs() / 60,
                            who::REMATCH_LIKENESS
                        );
                        found = Some((name, likeness, now));
                    }
                    Some(Rematch::Refused(likeness)) => refused = Some(likeness),
                    None => {}
                }
            }
        }
    }
    // T4: another enrolled person on the held face takes the name only on a
    // second look within `who::TAKEOVER_WITHIN`, each over the held person's
    // likeness; the first keeps the one held, as a held check does
    // (`who::sticky_look`).
    let sticky = who::sticky_look(
        &*state.held,
        &mut *state.takeover,
        now,
        held_name.as_deref(),
        found
            .as_ref()
            .map(|(name, likeness, _)| (name.as_str(), *likeness)),
        held_name
            .as_deref()
            .and_then(|held_name| state.people.likeness_to(held_name, print)),
        near_id,
        // A rematch never counts; with LAMP_FACE_TAKEOVER_SCORE, nor a
        // poorly seen face (`who::takeover_uncounted`).
        who::takeover_uncounted(
            rematched,
            look.near.map(|near| near.score),
            look.takeover_score,
        ),
    );
    let waits_takeover = matches!(sticky, StickyLook::KeepsHeld | StickyLook::NotALook(_));
    match sticky {
        StickyLook::KeepsHeld => eprintln!(
            "lamp-eyes: another known face on one look: the one held stays until a second (within {} s)",
            who::TAKEOVER_WITHIN.as_secs()
        ),
        StickyLook::SecondLook => {
            eprintln!("lamp-eyes: another known face on two looks: the name moves")
        }
        StickyLook::NotALook(Uncounted::Rematch) => eprintln!(
            "lamp-eyes: another known face on a rematch at the lower bar: not a look, the one held stays"
        ),
        StickyLook::NotALook(Uncounted::Score) => eprintln!(
            "lamp-eyes: another known face on a face scored {} (a look needs {}, LAMP_FACE_TAKEOVER_SCORE): not a look, the one held stays",
            look.near
                .map_or_else(|| "none".to_owned(), |near| format!("{:.2}", near.score)),
            who::TAKEOVER_SCORE
        ),
        StickyLook::AsFound => {}
    }
    if waits_takeover {
        found = None;
    }
    // Nobody who asked: a face from a photo, maybe, never named, only noted
    // so the voice can ask.
    let matched = if found.is_none() { photo(print) } else { None };
    // After a gap, only this print reading the held face keeps the hold, on
    // their id or a new one (`who::Held::printed`, #5546): journaled with
    // numbers only, never a name, once the check has decided (`who::gap_told`).
    let gap_read = state
        .held
        .printed(print, near_id)
        .filter(|_| state.known.is_some());
    // With the hold on (`LAMP_FACE_FULL_CROP` or `LAMP_FACE_KNOWN_HOLD`), a
    // miss within the hold keeps the one known, as they were, only while the
    // face still looks like them (`who::Held::keeps_print`): a stranger's face
    // lets them go at once (#3285).
    let held = waits_takeover
        || (found.is_none()
            && matched.is_none()
            && state.known.as_ref().is_some_and(|known| {
                state
                    .held
                    .keeps_print(now, state.people.likeness_to(&known.0, print), near_id)
            }));
    // Sticky T3: a new unknown face away from the held face's box is nobody
    // near at their place (`who::Held::keeps_away`): held, with nothing
    // renewed, followed or carried.
    let matched_any = found.is_some() || matched.is_some();
    let away = !held
        && state.known.is_some()
        && state.held.keeps_away(
            now,
            matched_any,
            near_id.zip(look.near.map(|near| near.center)),
        );
    if away && let Some(near) = look.near {
        eprintln!("{}", state.held.away_told(near.center));
    }
    let held = held || away;
    if let Some(likeness) = refused {
        eprintln!("{}", who::rematch_refused_told(likeness, held));
    }
    let mut carried = false;
    let path = if away {
        // As a check with nobody near: the name and the held mark stay, the
        // 30 s from their last sighting runs on.
        if let Some(known) = state.known.as_mut() {
            known.2 = now;
        }
        Path::Away
    } else if held {
        if let Some(known) = state.known.as_mut() {
            known.2 = now;
        }
        state.held.printed_theirs();
        // Their face on its id: the sticky hold counts from here (T3);
        // another person's first look renews nothing. A look that does not
        // count is theirs (row 5).
        if sticky != StickyLook::KeepsHeld {
            state.held.seen_theirs(now);
        }
        // A followed id carried by this print (`who::Held::carry`, #4885).
        carried = state.held.carry(near_id);
        if carried { Path::Carried } else { Path::Held }
    } else {
        let path = match (found.is_some(), rematched) {
            (true, true) => Path::Rematched,
            (true, false) => Path::Found,
            (false, _) => Path::LetGo,
        };
        if found.is_some() {
            state
                .held
                .matched_print(now, near_id.map(str::to_owned), print);
        } else {
            state.held.let_go();
        }
        state.takeover.reset();
        *state.known = found;
        path
    };
    let gap = gap_read.map(|(alike, same)| {
        let alike = alike.map_or_else(|| "none".to_owned(), |alike| format!("{alike:.3}"));
        format!(
            "lamp-eyes: known hold: after a gap the near face is {alike} to the last held print (same face at {}): {}",
            who::SAME_PERSON,
            who::gap_told(same, held, carried, matched_any, away)
        )
    });
    Printed {
        path,
        held,
        rematched,
        carried,
        matched,
        gap,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::who::{PRINT, REMATCH_LIKENESS, SAME_PERSON};

    /// A unit print alike to `axis`'s by `likeness` (cosine), and to no other
    /// axis but the one beside it.
    fn print(axis: usize, likeness: f32) -> Vec<f32> {
        let mut print = vec![0.0; PRINT];
        print[axis] = likeness;
        print[(axis + 64) % PRINT] = (1.0 - likeness * likeness).max(0.0).sqrt();
        print
    }

    fn people(label: &str, names: &[(&str, usize)]) -> People {
        let directory =
            std::env::temp_dir().join(format!("lamp-eyes-identity-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let mut people = People::open(directory.join("people.json")).unwrap();
        for (name, axis) in names {
            people.remember(name, vec![print(*axis, 1.0)], 0).unwrap();
        }
        people
    }

    /// The decision's state, owned, as a replay keeps it.
    struct Owned {
        people: People,
        recent: Recent,
        held: Held,
        takeover: Takeover,
        known: Option<Known>,
        mismatch: Mismatch,
        /// `LAMP_FACE_REMATCH_HELD_ONLY` for its checks.
        rematch_held_only: bool,
    }

    impl Owned {
        fn new(people: People, held: Held) -> Self {
            Self {
                people,
                recent: Recent::default(),
                held,
                takeover: Takeover::default(),
                known: None,
                mismatch: Mismatch::default(),
                rematch_held_only: false,
            }
        }

        fn check(
            &mut self,
            print: Option<&[f32]>,
            near: Option<Near<'_>>,
            now: Instant,
        ) -> Decision {
            check(
                &mut State {
                    people: &self.people,
                    recent: &mut self.recent,
                    held: &mut self.held,
                    takeover: &mut self.takeover,
                    known: &mut self.known,
                    mismatch: &mut self.mismatch,
                },
                Check {
                    print,
                    near,
                    now,
                    takeover_score: false,
                    rematch_held_only: self.rematch_held_only,
                    bars: Bars::PRODUCT,
                },
                |_| None,
            )
        }

        fn name(&self) -> Option<&str> {
            self.known.as_ref().map(|known| known.0.as_str())
        }
    }

    fn near(id: &str) -> Option<Near<'_>> {
        Some(Near {
            id: Some(id),
            score: 0.9,
            center: 320.0,
            eyes_px: 12.0,
            turned_deg: Some(10.0),
            tilted_deg: Some(3.0),
            at_edge: false,
        })
    }

    /// A near face seen poorly: a low detector score.
    fn dim(id: &str) -> Option<Near<'_>> {
        near(id).map(|near| Near { score: 0.7, ..near })
    }

    fn gate(after: u32) -> Gate {
        Gate {
            after,
            ..Gate::PRODUCT
        }
    }

    #[test]
    fn clear_prints_not_like_the_one_held_let_go_on_their_own_id() {
        let mut lamp = Owned::new(
            people("mismatch", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(gate(3)));
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        // A paper face on Ann's own id, clearly seen: held twice, as today,
        // then let go on the third.
        let paper = print(3, 1.0);
        for second in 1..=2 {
            let decided = lamp.check(Some(&paper), near("f1"), at(second));
            assert_ne!(decided.path(), Path::Mismatched);
            assert_eq!(lamp.name(), Some("Ann"));
        }
        let decided = lamp.check(Some(&paper), near("f1"), at(3));
        assert_eq!(decided.path(), Path::Mismatched);
        assert_eq!(lamp.name(), None);
        // A print just over the lower bar is not rematched as Ann (T7):
        // the let-go forgot that she matched recently.
        let decided = lamp.check(
            Some(&print(0, who::REMATCH_LIKENESS + 0.01)),
            near("f1"),
            at(3) + Duration::from_millis(500),
        );
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(lamp.name(), None);
        // Ann back: found again, a new run.
        assert_eq!(
            lamp.check(Some(&print(0, 0.9)), near("f2"), at(4)).path(),
            Path::Found
        );
    }

    #[test]
    fn a_clear_print_like_them_ends_the_run_and_an_unclear_one_counts_neither_way() {
        let mut lamp = Owned::new(
            people("mismatch-run", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(gate(2)));
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        let paper = print(3, 1.0);
        // One mismatch, then a clear print like Ann: the run starts again.
        lamp.check(Some(&paper), near("f1"), at(500));
        lamp.check(Some(&print(0, 0.5)), near("f1"), at(1_000));
        assert_ne!(
            lamp.check(Some(&paper), near("f1"), at(1_500)).path(),
            Path::Mismatched
        );
        // An unclear print, however unlike, is decided as before (held on
        // Ann's own id) and the run neither grows nor ends.
        let decided = lamp.check(Some(&paper), dim("f1"), at(2_000));
        assert_eq!(decided.path(), Path::Held);
        assert_eq!(lamp.name(), Some("Ann"));
        assert_eq!(
            lamp.check(Some(&paper), near("f1"), at(2_500)).path(),
            Path::Mismatched
        );
    }

    #[test]
    fn off_unclear_prints_and_mismatches_decide_as_before() {
        let mut lamp = Owned::new(
            people("mismatch-off", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        let start = Instant::now();
        lamp.check(Some(&print(0, 0.9)), near("f1"), start);
        for step in 1..=5 {
            let decided = lamp.check(
                Some(&print(3, 1.0)),
                if step % 2 == 0 { dim("f1") } else { near("f1") },
                start + Duration::from_millis(500 * step),
            );
            assert_ne!(decided.path(), Path::Mismatched);
        }
        assert_eq!(lamp.name(), Some("Ann"));
    }

    #[test]
    fn another_enrolled_face_is_the_takeovers_not_a_mismatch() {
        let mut lamp = Owned::new(
            people("mismatch-other", &[("Ann", 0), ("Bo", 1)]),
            Held::new(true).sticky(true),
        );
        lamp.mismatch = Mismatch::new(Some(gate(1)));
        let start = Instant::now();
        lamp.check(Some(&print(0, 0.9)), near("f1"), start);
        let decided = lamp.check(
            Some(&print(1, 0.9)),
            near("f1"),
            start + Duration::from_secs(1),
        );
        assert_eq!(decided.path(), Path::Held);
        assert_eq!(lamp.name(), Some("Ann"));
    }

    #[test]
    fn a_face_is_clear_by_its_score_eyes_turn_and_tilt() {
        let face = Face {
            score: 0.9,
            x: 100.0,
            y: 50.0,
            width: 40.0,
            height: 50.0,
            marks: [
                (110.0, 70.0),
                (130.0, 70.0),
                (120.0, 80.0),
                (112.0, 90.0),
                (128.0, 90.0),
            ],
        };
        let seen = super::near(&face, (320, 240), Some("f1"));
        assert_eq!((seen.center, seen.eyes_px), (120.0, 20.0));
        assert!(seen.turned_deg.unwrap() < 1.0 && seen.tilted_deg.unwrap() < 1e-3);
        assert!(Gate::PRODUCT.clear(&seen));
        // The eyes' marks in the other order: the same tilt.
        let swapped = Face {
            marks: [
                (130.0, 70.0),
                (110.0, 70.0),
                (120.0, 80.0),
                (112.0, 90.0),
                (128.0, 90.0),
            ],
            ..face
        };
        assert!(super::near(&swapped, (320, 240), None).tilted_deg.unwrap() < 1e-3);
        // A face at the picture's top is cut off there.
        assert!(!seen.at_edge);
        let cut = Face { y: 0.0, ..face };
        assert!(super::near(&cut, (320, 240), None).at_edge);
        let right = Face { x: 290.0, ..face };
        assert!(super::near(&right, (320, 240), None).at_edge);
        for (unclear, why) in [
            (Near { score: 0.6, ..seen }, "score"),
            (
                Near {
                    eyes_px: 4.0,
                    ..seen
                },
                "eyes",
            ),
            (
                Near {
                    turned_deg: Some(70.0),
                    ..seen
                },
                "turn",
            ),
            (
                Near {
                    turned_deg: None,
                    ..seen
                },
                "no turn",
            ),
            (
                Near {
                    tilted_deg: Some(45.0),
                    ..seen
                },
                "tilt",
            ),
            (
                Near {
                    at_edge: true,
                    ..seen
                },
                "cut off at the edge",
            ),
        ] {
            assert!(!Gate::PRODUCT.clear(&unclear), "{why}");
        }
    }

    #[test]
    fn a_match_is_found_and_a_stranger_lets_go_without_the_hold() {
        let mut lamp = Owned::new(people("plain", &[("Ann", 0)]), Held::new(false));
        let start = Instant::now();
        let decided = lamp.check(Some(&print(0, 0.8)), near("f1"), start);
        assert_eq!(decided.path(), Path::Found);
        assert_eq!(lamp.name(), Some("Ann"));
        // Under the bar, with no hold: let go at once.
        let decided = lamp.check(Some(&print(0, SAME_PERSON - 0.05)), near("f1"), start);
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(lamp.name(), None);
        // No print and nobody held: cleared; the hold off keeps nothing.
        assert_eq!(lamp.check(None, None, start), Decision::Cleared);
    }

    #[test]
    fn the_hold_keeps_a_miss_on_their_face_and_lets_a_stranger_go() {
        let mut lamp = Owned::new(people("hold", &[("Ann", 0)]), Held::new(true));
        let start = Instant::now();
        assert_eq!(
            lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
            Path::Found
        );
        // A miss still like them, within the hold: held, the name kept.
        let later = start + Duration::from_secs(1);
        let decided = lamp.check(Some(&print(0, 0.32)), near("f1"), later);
        assert_eq!(decided.path(), Path::Held);
        assert!(matches!(
            decided,
            Decision::Printed(Printed { held: true, .. })
        ));
        assert_eq!(lamp.name(), Some("Ann"));
        assert_eq!(lamp.known.as_ref().unwrap().2, later);
        // A face like nobody: let go at once (#3285).
        let decided = lamp.check(Some(&print(1, 1.0)), near("f2"), later);
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(lamp.name(), None);
    }

    #[test]
    fn no_print_keeps_the_one_held_until_the_hold_ends() {
        let mut lamp = Owned::new(people("unprinted", &[("Ann", 0)]), Held::new(true));
        let start = Instant::now();
        lamp.check(Some(&print(0, 0.9)), near("f1"), start);
        // Turned away, nobody near: kept, as they were.
        let decided = lamp.check(None, None, start + Duration::from_secs(1));
        assert_eq!(decided, Decision::Unprinted(Unprinted::Sure));
        assert_eq!(decided.path(), Path::UnprintedSure);
        assert_eq!(lamp.name(), Some("Ann"));
        // Long after their last match: let go, so cleared.
        let decided = lamp.check(None, None, start + Duration::from_secs(60));
        assert_eq!(decided, Decision::Cleared);
        assert_eq!(lamp.name(), None);
    }

    #[test]
    fn a_sticky_hold_rematches_at_the_lower_bar_and_waits_a_second_look() {
        let mut lamp = Owned::new(
            people("sticky", &[("Ann", 0), ("Bo", 1)]),
            Held::new(true).sticky(true),
        );
        let start = Instant::now();
        assert_eq!(
            lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
            Path::Found
        );
        // Under the bar, over the rematch bar, Ann held: matched again,
        // written held, not a match.
        let at = start + Duration::from_secs(1);
        let decided = lamp.check(Some(&print(0, REMATCH_LIKENESS + 0.02)), near("f1"), at);
        assert_eq!(decided.path(), Path::Rematched);
        assert!(matches!(
            decided,
            Decision::Printed(Printed {
                rematched: true,
                held: false,
                ..
            })
        ));
        assert_eq!(lamp.name(), Some("Ann"));
        // Bo on Ann's face, once: Ann stays; twice within the takeover's
        // bound: the name moves.
        let at = start + Duration::from_secs(2);
        let decided = lamp.check(Some(&print(1, 0.9)), near("f1"), at);
        assert_eq!(decided.path(), Path::Held);
        assert_eq!(lamp.name(), Some("Ann"));
        let at = start + Duration::from_secs(3);
        let decided = lamp.check(Some(&print(1, 0.9)), near("f1"), at);
        assert_eq!(decided.path(), Path::Found);
        assert_eq!(lamp.name(), Some("Bo"));
    }

    #[test]
    fn with_rematch_held_only_a_face_after_the_hold_lapses_needs_a_match() {
        for held_only in [false, true] {
            let mut lamp = Owned::new(
                people("held-only", &[("Ann", 0)]),
                Held::new(true).sticky(true),
            );
            lamp.rematch_held_only = held_only;
            let start = Instant::now();
            assert_eq!(
                lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
                Path::Found
            );
            // While Ann is held, T7 matches her again at the lower bar either
            // way.
            let at = start + Duration::from_secs(1);
            let decided = lamp.check(Some(&print(0, REMATCH_LIKENESS + 0.02)), near("f1"), at);
            assert_eq!(decided.path(), Path::Rematched, "held_only {held_only}");
            assert_eq!(lamp.name(), Some("Ann"));
            // Nobody near past the sticky hold: she is let go, and was
            // matched within T7's ten minutes.
            let at = start + Duration::from_secs(60);
            assert_eq!(lamp.check(None, None, at), Decision::Cleared);
            assert_eq!(lamp.name(), None);
            // Someone sits down on a new id, at 0.32 to Ann: off, T7 gives
            // them Ann's name; on, nobody is named without a match.
            let at = start + Duration::from_secs(90);
            let decided = lamp.check(Some(&print(0, REMATCH_LIKENESS + 0.02)), near("f2"), at);
            if held_only {
                assert_ne!(decided.path(), Path::Rematched);
                assert_eq!(lamp.name(), None);
            } else {
                assert_eq!(decided.path(), Path::Rematched);
                assert_eq!(lamp.name(), Some("Ann"));
            }
            // A match at the bar names her again, either way.
            let at = start + Duration::from_secs(91);
            let decided = lamp.check(Some(&print(0, 0.8)), near("f2"), at);
            assert_eq!(decided.path(), Path::Found);
            assert_eq!(lamp.name(), Some("Ann"));
        }
    }

    #[test]
    fn with_rematch_held_only_a_new_face_soon_after_the_owner_needs_a_match() {
        // The reviewer's probe on #9795: the owner matched on f1, then a
        // stranger on a new id at 0.32, 10 s and 31 s after the owner was
        // last seen. Off, T7 names them; on, only a match at the bar does.
        for held_only in [false, true] {
            for after in [10, 31] {
                let mut lamp = Owned::new(
                    people("held-only-soon", &[("Ann", 0)]),
                    Held::new(true).sticky(true),
                );
                lamp.rematch_held_only = held_only;
                let start = Instant::now();
                assert_eq!(
                    lamp.check(Some(&print(0, 0.8)), near("f1"), start).path(),
                    Path::Found
                );
                let at = start + Duration::from_secs(after);
                let decided = lamp.check(Some(&print(0, REMATCH_LIKENESS + 0.02)), near("f2"), at);
                if held_only {
                    assert_ne!(decided.path(), Path::Rematched, "{after} s");
                    assert_ne!(lamp.name(), Some("Ann"), "{after} s");
                    // Nor a later print far from her.
                    let at = at + Duration::from_secs(1);
                    lamp.check(Some(&print(0, 0.05)), near("f2"), at);
                    assert_ne!(lamp.name(), Some("Ann"), "{after} s");
                } else {
                    assert_eq!(decided.path(), Path::Rematched, "{after} s");
                    assert_eq!(lamp.name(), Some("Ann"), "{after} s");
                }
            }
        }
    }

    #[test]
    fn rematch_allowed_needs_the_held_face_seen_within_the_hold_on_its_id() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f1".into()));
        held.seen_theirs(start);
        let soon = start + Duration::from_secs(10);
        let late = start + who::STICKY_HOLD + Duration::from_secs(1);
        // Off: T7 as before, whatever the hold.
        assert!(rematch_allowed(false, None, &held, late, Some("f9")));
        // On: the held face, within the hold, on its id.
        assert!(rematch_allowed(true, Some("Ann"), &held, soon, Some("f1")));
        assert!(!rematch_allowed(true, None, &held, soon, Some("f1")));
        assert!(!rematch_allowed(true, Some("Ann"), &held, soon, Some("f2")));
        assert!(!rematch_allowed(true, Some("Ann"), &held, late, Some("f1")));
    }

    #[test]
    fn a_photos_face_is_asked_only_when_nobody_matched() {
        let mut lamp = Owned::new(people("photo", &[("Ann", 0)]), Held::new(false));
        let now = Instant::now();
        let mut asked = 0;
        let (ann, stranger) = (print(0, 0.9), print(2, 1.0));
        let mut state = State {
            people: &lamp.people,
            recent: &mut lamp.recent,
            held: &mut lamp.held,
            takeover: &mut lamp.takeover,
            known: &mut lamp.known,
            mismatch: &mut lamp.mismatch,
        };
        let look = |print| Check {
            print: Some(print),
            near: None,
            now,
            takeover_score: false,
            rematch_held_only: false,
            bars: Bars::PRODUCT,
        };
        let decided = check(&mut state, look(&ann), |_| {
            asked += 1;
            Some("Cy".into())
        });
        assert!(matches!(
            decided,
            Decision::Printed(Printed { matched: None, .. })
        ));
        let decided = check(&mut state, look(&stranger), |_| {
            asked += 1;
            Some("Cy".into())
        });
        assert_eq!(asked, 1);
        let Decision::Printed(printed) = decided else {
            panic!("a print")
        };
        assert_eq!(printed.matched.as_deref(), Some("Cy"));
        assert_eq!(printed.path, Path::LetGo);
    }

    #[test]
    fn prints_of_any_score_not_like_them_let_go_slowly() {
        let mut lamp = Owned::new(
            people("mismatch-slow", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(Gate {
            after_any: 4,
            ..gate(3)
        }));
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        let paper = print(3, 1.0);
        // A paper face the detector scores low: never clear, so the clear
        // rule never counts it; three are held, as before.
        for step in 1..=3 {
            let decided = lamp.check(Some(&paper), dim("f1"), at(500 * step));
            assert_eq!(decided.path(), Path::Held);
        }
        // A check with no print counts neither way, nor a face cut off by
        // the picture's edge, nor one the detector scored under the floor.
        assert_eq!(
            lamp.check(None, near("f1"), at(2_000)).path(),
            Path::UnprintedSure
        );
        let cut = near("f1").map(|near| Near {
            at_edge: true,
            ..near
        });
        let faint = near("f1").map(|near| Near { score: 0.5, ..near });
        for (step, seen) in [(1, cut), (2, faint)] {
            let decided = lamp.check(Some(&paper), seen, at(2_000 + 100 * step));
            assert_ne!(decided.path(), Path::MismatchedSlow);
        }
        // The fourth print under the bar, of any score: let go.
        let decided = lamp.check(Some(&paper), dim("f1"), at(2_500));
        assert_eq!(decided.path(), Path::MismatchedSlow);
        assert_eq!(lamp.name(), None);
    }

    /// The live row on lamp-6baf (7 Dec): the owner side-on to the lamp,
    /// their prints under the bar with 6 px between the eyes and 90 deg of
    /// turn, is never let go by the slow rule; a paper face seen from the
    /// front still is.
    #[test]
    fn a_side_on_face_counts_neither_way_in_the_slow_rule() {
        let mut lamp = Owned::new(
            people("mismatch-side", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(Gate::PRODUCT));
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        let side = near("f1").map(|near| Near {
            eyes_px: 6.0,
            turned_deg: Some(90.0),
            score: 0.85,
            ..near
        });
        for step in 1..=12 {
            let decided = lamp.check(Some(&print(0, 0.2)), side, at(500 * step));
            assert_ne!(decided.path(), Path::MismatchedSlow);
            assert_eq!(lamp.name(), Some("Ann"));
        }
        // Seen from the front, scored too low to be clear: the sixth lets go.
        let paper = print(3, 1.0);
        for step in 1..=5 {
            let decided = lamp.check(Some(&paper), dim("f1"), at(6_000 + 500 * step));
            assert_ne!(decided.path(), Path::MismatchedSlow);
        }
        let decided = lamp.check(Some(&paper), dim("f1"), at(9_000));
        assert_eq!(decided.path(), Path::MismatchedSlow);
        assert_eq!(lamp.name(), None);
    }

    /// The same row: a fake face on a monitor beside the owner, frontal and
    /// on its own id, counts neither way while the owner is still seen at
    /// their place; once they have not been seen there for 3 s it counts.
    #[test]
    fn a_face_away_from_the_one_held_counts_only_once_they_are_gone() {
        let mut lamp = Owned::new(
            people("mismatch-away", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(Gate::PRODUCT));
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        lamp.held.saw_near_at(at(0), Some("f1"), 320.0, 100.0);
        let monitor = Some(Near {
            id: Some("f2"),
            score: 0.75,
            center: 60.0,
            eyes_px: 19.0,
            turned_deg: Some(19.0),
            tilted_deg: Some(2.0),
            at_edge: false,
        });
        let fake = print(3, 1.0);
        // Ann still in view, seen at her place each second: never counted.
        for step in 1..=10 {
            lamp.held
                .saw_near_at(at(1_000 * step), Some("f1"), 320.0, 100.0);
            let decided = lamp.check(Some(&fake), monitor, at(1_000 * step + 500));
            assert_ne!(decided.path(), Path::MismatchedSlow);
            assert_eq!(lamp.name(), Some("Ann"));
        }
        // Ann gone: 3 s after her last sighting the fake's prints count, and
        // the sixth lets go.
        let gone = 10_000 + 3_001;
        for step in 0..5 {
            let decided = lamp.check(Some(&fake), monitor, at(gone + 500 * step));
            assert_ne!(decided.path(), Path::MismatchedSlow);
        }
        let decided = lamp.check(Some(&fake), monitor, at(gone + 2_500));
        assert_eq!(decided.path(), Path::MismatchedSlow);
        assert_eq!(lamp.name(), None);
    }

    #[test]
    fn a_print_like_them_of_any_score_ends_the_slow_run() {
        let mut lamp = Owned::new(
            people("mismatch-slow-run", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        lamp.mismatch = Mismatch::new(Some(Gate {
            after_any: 3,
            ..gate(3)
        }));
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        lamp.check(Some(&print(0, 0.9)), near("f1"), at(0));
        let paper = print(3, 1.0);
        lamp.check(Some(&paper), dim("f1"), at(500));
        lamp.check(Some(&paper), dim("f1"), at(1_000));
        // Ann, poorly seen but like herself: the run starts again.
        lamp.check(Some(&print(0, 0.5)), dim("f1"), at(1_500));
        for step in 4..=5 {
            let decided = lamp.check(Some(&paper), dim("f1"), at(500 * step));
            assert_ne!(decided.path(), Path::MismatchedSlow);
        }
        assert_eq!(lamp.name(), Some("Ann"));
        // Off (0): never.
        let mut off = Owned::new(
            people("mismatch-slow-off", &[("Ann", 0)]),
            Held::new(true).sticky(true).holds_on_id(true),
        );
        off.mismatch = Mismatch::new(Some(Gate {
            after_any: 0,
            ..gate(3)
        }));
        off.check(Some(&print(0, 0.9)), near("f1"), at(0));
        for step in 1..=10 {
            off.check(Some(&paper), dim("f1"), at(500 * step));
        }
        assert_eq!(off.name(), Some("Ann"));
    }

    #[test]
    fn the_strict_bar_names_nobody_under_it_and_today_s_does() {
        let at_042 = print(0, 0.42);
        let mut today = Owned::new(people("strict-off", &[("Ann", 0)]), Held::new(true));
        assert_eq!(
            today
                .check(Some(&at_042), near("f1"), Instant::now())
                .path(),
            Path::Found
        );
        let mut strict = Owned::new(people("strict-on", &[("Ann", 0)]), Held::new(true));
        let decided = check(
            &mut State {
                people: &strict.people,
                recent: &mut strict.recent,
                held: &mut strict.held,
                takeover: &mut strict.takeover,
                known: &mut strict.known,
                mismatch: &mut strict.mismatch,
            },
            Check {
                print: Some(&at_042),
                near: near("f1"),
                now: Instant::now(),
                takeover_score: false,
                rematch_held_only: false,
                bars: Bars::of(true),
            },
            |_| None,
        );
        assert_eq!(decided.path(), Path::LetGo);
        assert_eq!(strict.name(), None);
        // The switch's values, and today's off.
        assert_eq!(
            (Bars::STRICT.same, Bars::STRICT.rematch),
            (0.45, who::REMATCH_LIKENESS)
        );
        assert_eq!(Bars::of(false), Bars::PRODUCT);
        assert_eq!(Gate::of(true).below, STRICT_HOLD);
        assert_eq!(Gate::of(false), Gate::PRODUCT);
        assert_eq!(
            Gate {
                below: Gate::PRODUCT.below,
                ..Gate::of(true)
            },
            Gate::PRODUCT
        );
    }

    #[test]
    fn every_path_has_the_recordings_name() {
        let names: Vec<&str> = [
            Path::Away,
            Path::Held,
            Path::Carried,
            Path::Rematched,
            Path::Found,
            Path::LetGo,
            Path::UnprintedSure,
            Path::UnprintedUnsure,
            Path::Cleared,
            Path::Mismatched,
            Path::MismatchedSlow,
        ]
        .into_iter()
        .map(Path::as_str)
        .collect();
        assert_eq!(
            names,
            [
                "away",
                "held",
                "carried",
                "rematched",
                "found",
                "let_go",
                "unprinted_sure",
                "unprinted_unsure",
                "cleared",
                "mismatched",
                "mismatched_slow"
            ]
        );
        assert_eq!(
            Decision::Unprinted(Unprinted::Unsure).path(),
            Path::UnprintedUnsure
        );
    }
}
