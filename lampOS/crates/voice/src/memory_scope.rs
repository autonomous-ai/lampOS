//! Caller-owned face observations and immutable per-request memory scope.
//! No global registry, polling or speaker inference. The one session is the
//! second route's session person (`LAMP_SESSION_PERSON`,
//! [`crate::session_person`]), which only spares a line the narrow for
//! another face in view; a lease is only ever narrowed to the room, never
//! widened. The one late
//! look is for a keep or single-item forget ([`ScopeLease::keeper_within`]): a line admitted as the
//! room's whose face cache was cold at its start, or went cold before its
//! end plus [`KEEPER_WAIT`] ([`FaceCache::is_cold`]: within [`COLD_FOR`] of
//! a voice start, a privacy change, a face remembered or a change in the
//! eyes' known file, with no face named since), keeps for the known face
//! the eyes name by the line's end plus [`KEEPER_WAIT`], unless another face
//! was seen speaking it (#2807); its reads stay the room's. With the eyes'
//! view it keeps for that face only if the eyes saw it in view as the line
//! began ([`ScopeLease::face_at_end_seen`]): the known file also changes
//! when a known person walks in. Without it, only a line begun cold keeps,
//! and only for a face first named within [`REFRESH_EVERY`] of its start.
use crate::known_faces::{FaceObservation, KnownMark};
use lamp_turn_owner::BootId;
use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Only the exact value `on`: a known face lost for a few seconds keeps its
/// memory scope through the gap ([`GAP`]), while the eyes see no face at all
/// (#2176 row 5b). Off, the scope is the room's as soon as the face's 4 s
/// freshness ends, as before.
pub const GAP_ENVIRONMENT: &str = "LAMP_FACE_GAP_HOLD";

/// How long past its last fresh sighting (the known file's 4 s freshness, so
/// about 16 s after the eyes last saw it), and past the end of the lamp's
/// last answer to them, a known face's scope is held while the eyes see no
/// face at all: a hand across, a step out of the picture. A head turned away
/// is usually still a face in the eyes' look, so it holds nothing. On
/// lamp-4ace on 20 October at 12:13 a known person lost for a moment went
/// back to the room's scope mid-conversation. 12 s, not 8: on lamp-c0a4 a
/// person who turned away and asked again took 8 to 9 s from the end of the
/// lamp's answer (the first builder on #1722, 21 Oct). One window for both
/// bounds: a face last seen as the answer ends is fresh 4 s more, so the
/// answer's 12 s end first.
pub const GAP: Duration = Duration::from_secs(12);

/// Only the exact value `on`: the sticky identity plan's T1
/// (`docs/face-recognition-sticky-identity-plan.md`). [`GAP_ENVIRONMENT`]'s
/// hold, widened to the conversation's own bounds: a known face lost with no
/// face in view keeps the conversation's person for up to [`NO_FACE_SEEN`]
/// past its last fresh sighting and [`NO_FACE_QUIET`] past the lamp's last
/// answer to them, whichever ends first ([`Gap`]). Under the plan's
/// single-user decision (its accepted risk, the owner's call on #7933,
/// 20 Nov 01:55, overruling #7814's held-only condition), the held line is
/// read, kept and journalled as theirs ([`ScopeSnapshot::sticky`]), but runs
/// no forget, correction, rule or yes, and is never the owner present or
/// alone. Only another known face matched, or a face in view, ends it
/// sooner. Off: [`GAP_ENVIRONMENT`] alone, as before.
pub const NO_FACE_HOLD_ENVIRONMENT: &str = "LAMP_FACE_NO_FACE_HOLD";

/// With [`NO_FACE_HOLD_ENVIRONMENT`], how long past a known face's last
/// fresh sighting it is held with no face in view: the voice's
/// `known_faces::GONE_AFTER`.
pub const NO_FACE_SEEN: Duration = crate::known_faces::GONE_AFTER;

/// With [`NO_FACE_HOLD_ENVIRONMENT`], how long past the lamp's last answer
/// to them it is held: the thread's two minutes of quiet before a new
/// conversation (`thread::QUIET_BEFORE_ROOM`).
pub const NO_FACE_QUIET: Duration = Duration::from_secs(120);

/// A held gap's two bounds: past the face's last fresh sighting, and past
/// the lamp's last answer to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub seen: Duration,
    pub answered: Duration,
}

impl Gap {
    /// One window for both bounds, as [`GAP_ENVIRONMENT`] has it.
    pub fn both(gap: Duration) -> Self {
        Self {
            seen: gap,
            answered: gap,
        }
    }

    /// [`NO_FACE_HOLD_ENVIRONMENT`]'s bounds.
    pub fn no_face() -> Self {
        Self {
            seen: NO_FACE_SEEN,
            answered: NO_FACE_QUIET,
        }
    }
}

/// [`Gap::no_face`] when [`NO_FACE_HOLD_ENVIRONMENT`] is `on`; else [`GAP`]
/// when [`GAP_ENVIRONMENT`] is.
pub fn gap_from_environment() -> Option<Gap> {
    let on = |name: &str| std::env::var(name).as_deref() == Ok("on");
    gap_of(on(NO_FACE_HOLD_ENVIRONMENT), on(GAP_ENVIRONMENT))
}

/// The hold for the two switches, each on or not: the no-face hold wins.
fn gap_of(no_face: bool, gap: bool) -> Option<Gap> {
    if no_face {
        Some(Gap::no_face())
    } else {
        gap.then_some(Gap::both(GAP))
    }
}

/// [`gap_from_environment`] as `var` gives the switches.
pub fn gap_from(var: impl Fn(&str) -> Option<String>) -> Option<Gap> {
    let on = |name: &str| var(name).as_deref() == Some("on");
    gap_of(on(NO_FACE_HOLD_ENVIRONMENT), on(GAP_ENVIRONMENT))
}

/// How a look's name came (S5 on #9374): freshly matched, or held. A held
/// name is read, kept and answered as each hold has it, but is never a
/// naming at the desk (`at_desk::Desk::saw_marked`): its face in view is a
/// face the eyes named nobody for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
    /// The known file, with no held mark: the eyes match the face now.
    Fresh,
    /// The eyes' held mark beside it (`LAMP_FACE_STICKY`,
    /// `known_faces::held_mark`): the scope is sticky
    /// ([`ScopeSnapshot::sticky`]).
    HeldSticky,
    /// The eyes' unsure hold (#5738): the name moved aside, read by the face
    /// cache alone (`speaking_faces::known_or_held`).
    HeldUnsure,
}

impl Naming {
    /// How a look beside the eyes' `known` file names, and the file its name
    /// is read from. With `sticky` (`LAMP_FACE_STICKY` on), the held mark is
    /// read before the name, so a match's write never reads as held after it.
    pub fn read(known: &std::path::Path, sticky: bool) -> (Self, std::path::PathBuf) {
        let held = sticky && crate::known_faces::held_mark(known);
        let from = crate::speaking_faces::known_or_held(known);
        let naming = if held {
            Self::HeldSticky
        } else if from.as_path() != known {
            Self::HeldUnsure
        } else {
            Self::Fresh
        };
        (naming, from)
    }

    /// Whether the name is held, not freshly matched.
    pub fn held(self) -> bool {
        self != Self::Fresh
    }
}

/// Room is an explicit valid scope, distinct from a revoked request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopeSnapshot {
    person: Option<Arc<str>>,
    /// A known face's scope kept only by its held gap, not seen now
    /// (`LAMP_FACE_GAP_HOLD`): its line is answered from the conversation as
    /// it stood, never from memory's reads, and runs no held forget (the
    /// first builder's 22:10 and 01:43 on #2265).
    held: bool,
    /// A known face's scope from a name the eyes hold, not match, with a
    /// face in view (`LAMP_FACE_STICKY`, the eyes' held mark): read and kept
    /// as theirs, but no forget, correction, rule or yes runs on it
    /// ([`ScopeLease::sticky_held`]).
    sticky: bool,
    /// The name is one the eyes hold (`LAMP_FACE_STICKY`'s held mark), not
    /// a fresh match: a guest's face may be in its person's place, so with
    /// `LAMP_PRIVATE_ROOM` off a turn in it is told no person's note
    /// ([`Self::note_person`], S5, #9389).
    /// Not every sticky scope: a line the lamp begins itself to its owner is
    /// sticky but no name the eyes hold, and keeps the owner's note.
    eyes_held: bool,
}
impl ScopeSnapshot {
    pub fn room() -> Self {
        Self::default()
    }
    pub fn person(&self) -> Option<&str> {
        self.person.as_deref()
    }
    /// Whether this scope is a known face's held only through its gap.
    pub fn held(&self) -> bool {
        self.held
    }
    /// Whether this scope is a known face's from a name the eyes hold, not
    /// match ([`Self::sticky`]'s field).
    pub fn sticky(&self) -> bool {
        self.sticky
    }
    /// Whose memory note a turn in this scope is told: its person, the
    /// room's for a name the eyes hold (its `eyes_held` field) with
    /// `LAMP_PRIVATE_ROOM` off. S5 (#9389): a guest's face in the owner's
    /// place, the owner's name held, was told the owner's note and said
    /// their kept secret with no call. The lamp's own lines to its owner,
    /// sticky but not held by the eyes, keep it. With the private room on,
    /// whoever speaks is the owner (First's ruling, #7570), so a held name
    /// keeps its note too: S5 (a guest in the owner's place) is outside
    /// the private-room design (#5552).
    pub fn note_person(&self) -> Option<&str> {
        self.person()
            .filter(|_| !self.eyes_held || crate::person::private_room())
    }
    /// The owner's scope for a line the lamp began itself
    /// (`LAMP_LAMP_LINES_OWNER`, [`crate::lamp_lines_owner`]), `person` their
    /// memory id: sticky, so read and kept as theirs, but no forget,
    /// correction, rule or yes runs on it, since no one said it.
    pub fn lamp_line_of(person: &str) -> Self {
        Self {
            person: Some(Arc::from(person)),
            held: false,
            sticky: true,
            eyes_held: false,
        }
    }
    /// A known person's scope from a name the eyes hold, for other parts'
    /// tests.
    #[cfg(test)]
    pub fn sticky_of(name: &str) -> Self {
        Self {
            sticky: true,
            eyes_held: true,
            ..Self::of(name)
        }
    }
    /// The owner's scope for a line the lamp began itself, `person` their
    /// memory id, for tests: the shape of #9373's `lamp_line_of`
    /// (`LAMP_LAMP_LINES_OWNER`), sticky since no one said it, but not a
    /// name the eyes hold.
    #[cfg(test)]
    pub fn lamp_line_for_test(person: &str) -> Self {
        Self {
            person: Some(Arc::from(person)),
            held: false,
            sticky: true,
            eyes_held: false,
        }
    }
    /// A known person's scope, for other parts' tests.
    #[cfg(test)]
    pub fn of(name: &str) -> Self {
        Self {
            person: Some(Arc::from(crate::remember::person_id(name))),
            held: false,
            sticky: false,
            eyes_held: false,
        }
    }
    /// A known person's scope kept only by its held gap, for other parts'
    /// tests.
    #[cfg(test)]
    pub fn held_of(name: &str) -> Self {
        Self {
            held: true,
            ..Self::of(name)
        }
    }
}

// For tests: run once in the next refresh, after its generation checks and
// before it feeds the desk (#9372).
#[cfg(test)]
thread_local! {
    pub(crate) static BEFORE_DESK_SAW: std::cell::Cell<Option<fn(&FaceCache)>> =
        const { std::cell::Cell::new(None) };
}

struct CachedFace {
    generation: u64,
    scope: ScopeSnapshot,
    valid_until: Instant,
    /// The end of its last fresh sighting: a held gap is measured from it,
    /// never from a hold, so it can't be renewed by holding.
    seen_until: Instant,
    /// When a refresh first named this face, of its unbroken run in this
    /// generation: a line begun cold with no eyes' view keeps for it only if
    /// this is within [`REFRESH_EVERY`] of the line's start
    /// ([`ScopeLease::face_at_end_seen`]).
    named_at: Instant,
}

/// Acquired before reading the source. An invalidation retires all earlier
/// refresh work, even if its filesystem read completes afterwards.
pub struct RefreshToken {
    generation: u64,
    /// [`FaceCache::asked`] when the refresh began (or when it read a
    /// changed known file, [`FaceCache::known_file_read`]): only a refresh
    /// begun after the cache went cold ends its coldness, by naming a face.
    asked: u64,
}

/// How long the face cache stays cold after it went cold (a voice start, a
/// privacy change, a face remembered, a change in the eyes' known file)
/// while its refreshes name nobody ([`FaceCache::is_cold`]); a refresh
/// naming a face ends it sooner. A line admitted as the room's while it is
/// cold looks later for its keeper (#2807). On lamp-c0a4 on 23 October a face
/// remembered through the eyes' own socket about 1 s after a voice restart
/// said its first line 1 to 2 s later, and the known file names a face for
/// 4 s after the eyes write it ([`crate::known_faces::FRESH`]): 5 s covers
/// both with room to spare. Past it, a cache that names nobody means nobody
/// known is in view, so a room's line has no late look (El's P2 on #3108).
/// The whole window serves only with the eyes' view, where the keeper must
/// also have been in view at the line's start; without it a line begun cold
/// keeps only for a face named within [`REFRESH_EVERY`] of its start
/// ([`ScopeLease::face_at_end_seen`]).
pub const COLD_FOR: Duration = Duration::from_secs(5);
// The cold window must outlast the known file's freshness (#7146).
const _: () = assert!(COLD_FOR.as_millis() > crate::known_faces::FRESH.as_millis());

/// Why a heard line is admitted as the room's while the camera is allowed
/// (the sticky plan's T0, [`FaceCache::room_told`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomReason {
    /// A known face was seen lately, and the eyes' known file is there but
    /// not fresh, or held unsure.
    KnownStale,
    /// A known face was seen lately, and the eyes' known file is gone.
    NoKnown,
    /// No known face seen in this conversation's time.
    NeverKnown,
}

impl RoomReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KnownStale => "known stale",
            Self::NoKnown => "no known",
            Self::NeverKnown => "never known this conversation",
        }
    }
}

/// How many lines were the room's for each [`RoomReason`] in this process,
/// for a day's count from the journal.
pub struct RoomReasons {
    stale: AtomicU64,
    none: AtomicU64,
    never: AtomicU64,
}

impl RoomReasons {
    pub const fn new() -> Self {
        Self {
            stale: AtomicU64::new(0),
            none: AtomicU64::new(0),
            never: AtomicU64::new(0),
        }
    }

    /// Counts one line for `reason`; the counts so far, stale, none, never.
    pub fn count(&self, reason: RoomReason) -> (u64, u64, u64) {
        match reason {
            RoomReason::KnownStale => &self.stale,
            RoomReason::NoKnown => &self.none,
            RoomReason::NeverKnown => &self.never,
        }
        .fetch_add(1, Ordering::AcqRel);
        (
            self.stale.load(Ordering::Acquire),
            self.none.load(Ordering::Acquire),
            self.never.load(Ordering::Acquire),
        )
    }
}

impl Default for RoomReasons {
    fn default() -> Self {
        Self::new()
    }
}

/// This process's [`RoomReasons`].
pub static ROOM_REASONS: RoomReasons = RoomReasons::new();

/// The journal's words for a line admitted as the room's
/// ([`FaceCache::room_told`]): the reason, how long ago a known face was
/// last fresh, and the counts so far. Never a name.
pub fn room_line(
    reason: RoomReason,
    ago: Option<Duration>,
    (stale, none, never): (u64, u64, u64),
) -> String {
    let ago = ago.map_or(String::new(), |ago| {
        format!(", a known face last fresh {} ms ago", ago.as_millis())
    });
    format!(
        "snapshot empty: {}{ago} (lines the room's so far: known stale {stale}, no known {none}, never known {never})",
        reason.as_str()
    )
}

/// The caller refreshes this slot off the audio path and owns that refresh's
/// lifetime. Snapshot and invalidation never wait on the refresh mutex.
#[derive(Default)]
pub struct FaceCache {
    generation: AtomicU64,
    face: Mutex<Option<CachedFace>>,
    /// [`GAP`], when held ([`GAP_ENVIRONMENT`]), or [`Gap::no_face`]
    /// ([`NO_FACE_HOLD_ENVIRONMENT`]).
    gap: Option<Gap>,
    /// The end of the newest fresh sighting of a known face, for why a line
    /// is the room's ([`Self::room_told`]).
    last_seen_until: Mutex<Option<Instant>>,
    /// Whether the eyes' known file was there at the last refresh, named or
    /// not ([`Self::known_file_there`]), for [`Self::room_told`].
    known_there: AtomicBool,
    /// Whom the lamp last answered, and when ([`Self::answered`]).
    answered: Mutex<Option<(ScopeSnapshot, Instant)>>,
    /// The faces the eyes saw at the last refresh, plus one; 0 when not
    /// known. For the journal only ([`Self::gap_told`]).
    in_view: AtomicU64,
    /// How many times the cache went cold: at start (0), and once more at
    /// each [`Self::went_cold`] (a privacy change, a face remembered, a
    /// change in the eyes' known file).
    asked: AtomicU64,
    /// The highest [`Self::asked`] a completed refresh naming a face began
    /// after, plus one: a face has been named since the cache last went cold
    /// when this is past `asked` ([`Self::is_cold`]).
    named_after: AtomicU64,
    /// When the cache last went cold; `None` until first stamped, cold.
    cold_at: Mutex<Option<Instant>>,
    /// The eyes' known file as the last refresh read it; `None` before the
    /// first ([`Self::known_file_read`]).
    known_mark: Mutex<Option<KnownMark>>,
}
impl FaceCache {
    /// The lamp has answered a turn of `scope`'s at `at`: a gap is held only
    /// for someone known the lamp answered within it, so mid-conversation
    /// (the reviewer's P2 on #2265). Someone who has left the picture and
    /// isn't being talked with is not held for whoever speaks next. `at` is
    /// the answer's end (its turn complete); only a turn the lamp spoke in
    /// marks it, so a sound with no words between the answer and the next
    /// question neither starts the gap again nor ends it.
    pub fn answered(&self, scope: &ScopeSnapshot, at: Instant) {
        if self.gap.is_some()
            && scope.person().is_some()
            && let Ok(mut answered) = self.answered.lock()
        {
            *answered = Some((scope.clone(), at));
        }
    }

    /// A cache that holds a known face's scope through a gap of up to `gap`
    /// with no face in view ([`Self::replace_seen`]); `None` holds nothing.
    pub fn holding_gaps(gap: Option<Duration>) -> Self {
        Self::holding(gap.map(Gap::both))
    }

    /// [`Self::holding_gaps`] with a gap's two bounds ([`Gap`]).
    pub fn holding(gap: Option<Gap>) -> Self {
        Self {
            gap,
            ..Self::default()
        }
    }

    /// The refresh found the eyes' known file there (`true`) or not, before
    /// its [`Self::replace_seen`]: only for why a line is the room's
    /// ([`Self::room_told`]).
    pub fn known_file_there(&self, there: bool) {
        self.known_there.store(there, Ordering::Release);
    }

    /// Why a line admitted now is the room's, in words and ms, never a name
    /// (the sticky plan's T0): `None` when the cache names someone. A known
    /// face seen within [`NO_FACE_QUIET`] makes it "known stale" (the known
    /// file is there but not fresh, or held unsure) or "no known" (the eyes
    /// removed it); none, "never known this conversation". Counted for the
    /// process ([`ROOM_REASONS`]).
    pub fn room_told(&self, now: Instant) -> Option<String> {
        if self.snapshot(now).person().is_some() {
            return None;
        }
        let seen = self.last_seen_until.try_lock().ok().and_then(|seen| *seen);
        let ago = seen.map(|until| now.saturating_duration_since(until));
        let reason = match ago {
            Some(ago) if ago < NO_FACE_QUIET => {
                if self.known_there.load(Ordering::Acquire) {
                    RoomReason::KnownStale
                } else {
                    RoomReason::NoKnown
                }
            }
            _ => RoomReason::NeverKnown,
        };
        let counts = ROOM_REASONS.count(reason);
        Some(room_line(
            reason,
            ago.filter(|_| reason != RoomReason::NeverKnown),
            counts,
        ))
    }

    /// Acquire before starting the source read, never after it completes.
    pub fn begin_refresh(&self) -> RefreshToken {
        RefreshToken {
            asked: self.asked.load(Ordering::Acquire),
            generation: self.generation.load(Ordering::Acquire),
        }
    }

    /// Revoke cached observations without waiting for I/O or the refresh's
    /// mutex (the desk's, `LAMP_DESK_OWNER_HOLD`, is held only briefly).
    /// This makes old data unusable; it does not promise immediate erasure.
    pub fn invalidate(&self) {
        let _ = self
            .generation
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |generation| {
                Some(generation.saturating_add(1))
            });
        // Nobody from before a privacy change is held at the desk (#9372).
        // After the bump: a refresh feeding the desk past it forgets again
        // ([`Self::replace_marked`]).
        if crate::at_desk::on() {
            crate::at_desk::forget();
        }
        // Nothing known in the new generation until the next refresh.
        self.went_cold(Instant::now());
        if let Ok(mut seen) = self.last_seen_until.lock() {
            *seen = None;
        }
    }

    /// A face was just remembered by the voice's own tool: the eyes' known
    /// file may name it at any moment (#2807). A face remembered any other
    /// way is seen by the refresh ([`Self::known_file_read`]). Never waits.
    pub fn face_remembered(&self) {
        self.went_cold(Instant::now());
    }

    /// The cache goes cold at `at` (the voice's start, a privacy change, a
    /// face remembered, a change in the eyes' known file): until a refresh
    /// begun after now names a face, or [`COLD_FOR`] past `at`
    /// ([`Self::is_cold`]). Returns the new cold count. Never waits on a
    /// refresh's read.
    pub fn went_cold(&self, at: Instant) -> u64 {
        let asked = self.asked.fetch_add(1, Ordering::AcqRel).saturating_add(1);
        if let Ok(mut cold_at) = self.cold_at.lock() {
            *cold_at = Some(cold_at.map_or(at, |was| was.max(at)));
        }
        asked
    }

    /// How many times the cache has gone cold so far: a line notes it at its
    /// start, and any rise by its end means it went cold during the line
    /// ([`ScopeLease::face_at_end`]).
    fn cold_count(&self) -> u64 {
        self.asked.load(Ordering::Acquire)
    }

    /// For tests: the cache last went cold at `at`, earlier than any
    /// [`Self::went_cold`] since (a privacy change stamps now).
    #[cfg(test)]
    pub(crate) fn cold_since(&self, at: Instant) {
        *self.cold_at.lock().unwrap() = Some(at);
    }

    /// For tests: a known face was matched `ago` before now, its sighting
    /// ended then ([`Self::room_told`]).
    #[cfg(test)]
    pub(crate) fn matched_ago(&self, ago: Duration) {
        *self.last_seen_until.lock().unwrap() = Instant::now().checked_sub(ago);
    }

    /// A refresh read the eyes' known file as `mark` ([`KnownMark::read`]),
    /// at `at`, after `token` began: a change from the last refresh's mark,
    /// whoever wrote it, makes the cache cold (#2807: a face remembered
    /// through the eyes' own socket after a voice restart). The refresh read
    /// the change, so it may end that coldness by naming a face. The first
    /// read only sets the mark. Returns whether it changed.
    pub fn known_file_read(&self, token: &mut RefreshToken, mark: KnownMark, at: Instant) -> bool {
        let Ok(mut last) = self.known_mark.lock() else {
            return false;
        };
        let changed = last.as_ref().is_some_and(|last| *last != mark);
        *last = Some(mark);
        drop(last);
        if changed {
            token.asked = token.asked.max(self.went_cold(at));
        }
        changed
    }

    /// Whether the cache is cold at `now`: it went cold (its start, a
    /// privacy change, a face remembered, a change in the eyes' known file)
    /// within [`COLD_FOR`], and no refresh begun since has named a face. A
    /// refresh naming nobody inside that window does not end it. A line
    /// begun while cold, or during which the cache went cold, is the only
    /// one a late look is armed for ([`RequestScope::looking_later`]): past
    /// it, with no change during the line, a cache that names nobody means
    /// nobody known is in view (El's P2 on #3108). A cache never
    /// stamped ([`Self::went_cold`]) is cold until a face is named.
    pub fn is_cold(&self, now: Instant) -> bool {
        if self.named_after.load(Ordering::Acquire) > self.asked.load(Ordering::Acquire) {
            return false;
        }
        match self.cold_at.lock() {
            Ok(cold_at) => cold_at.is_none_or(|at| now < at + COLD_FOR),
            Err(_) => false,
        }
    }

    /// Only the off-path refresher calls replace. A token begun before a
    /// privacy change can never restore its observation after invalidation.
    pub fn replace(&self, token: RefreshToken, observation: Option<FaceObservation>) -> bool {
        self.replace_seen(token, observation, None)
    }

    /// [`Self::replace`], told how many faces the eyes see now
    /// (`humans/faces/tracked`; `None` when that isn't known). With no fresh
    /// known face, a holding cache ([`Self::holding_gaps`]) keeps the known
    /// face it had through a gap of up to its gap past that face's last
    /// fresh sighting, but only when the eyes looked and saw no face at all:
    /// any face in view may be someone else's, and nothing known is nothing
    /// held. A different known face replaces it at once, as before.
    pub fn replace_seen(
        &self,
        token: RefreshToken,
        observation: Option<FaceObservation>,
        faces_in_view: Option<usize>,
    ) -> bool {
        self.replace_marked(token, observation, faces_in_view, Naming::Fresh)
    }

    /// [`Self::replace_seen`], told how the eyes name the observed face
    /// ([`Naming`]). Any held name is never a naming at the desk (S5). One
    /// held by the eyes' held mark (`LAMP_FACE_STICKY`,
    /// [`Naming::HeldSticky`]) is theirs, sticky
    /// ([`ScopeSnapshot::sticky`]): read, kept and journalled as theirs,
    /// with a face in view or none (the plan's accepted risk, the owner's
    /// call on #7933, 20 Nov 01:55, overruling the near-face condition of
    /// the privacy P3 and #7814's held-only rule), but no forget,
    /// correction, rule or yes runs on it, and it is never the owner present
    /// or alone.
    pub fn replace_marked(
        &self,
        token: RefreshToken,
        observation: Option<FaceObservation>,
        faces_in_view: Option<usize>,
        naming: Naming,
    ) -> bool {
        let current = || {
            token.generation != u64::MAX
                && token.generation == self.generation.load(Ordering::Acquire)
        };
        if !current() {
            return false;
        }
        let Ok(mut face) = self.face.lock() else {
            return false;
        };
        if !current() {
            return false;
        }
        let named_at = Instant::now();
        let next = observation.map(|observation| {
            let person: Arc<str> = Arc::from(observation.person());
            // The same face named on, unbroken in this generation, keeps
            // when it was first named.
            let named_at = face
                .as_ref()
                .filter(|was| {
                    was.generation == token.generation
                        && !was.scope.held
                        && !was.scope.sticky
                        && was.scope.person.as_deref() == Some(&*person)
                })
                .map_or(named_at, |was| was.named_at);
            CachedFace {
                generation: token.generation,
                scope: ScopeSnapshot {
                    person: Some(person),
                    held: false,
                    sticky: naming == Naming::HeldSticky,
                    eyes_held: naming == Naming::HeldSticky,
                },
                valid_until: observation.valid_until(),
                seen_until: observation.valid_until(),
                named_at,
            }
        });
        // Up to the gap past the face's last sighting and past the lamp's
        // last answer to them, whichever ends first: never someone the lamp
        // isn't talking with.
        let answered = self
            .answered
            .lock()
            .ok()
            .and_then(|answered| answered.clone());
        let held = || {
            let gap = self.gap?;
            let was = face.as_ref()?;
            let (whom, at) = answered.filter(|(whom, _)| whom.person == was.scope.person)?;
            // Only a face cached in this generation: one from before a
            // privacy change is never carried into the new one.
            // The plan's T1 (`LAMP_FACE_NO_FACE_HOLD`, [`Gap::no_face`]): the
            // conversation's person held, read, kept and journalled as
            // theirs, but sticky: no forget, correction, rule or yes, never
            // the owner present or alone. `LAMP_FACE_GAP_HOLD`'s 12 s: held,
            // told only, as before.
            let reads = gap == Gap::no_face();
            // `..whom` keeps whether the eyes held its name: the hold of a
            // held name is still one (S5's note, [`ScopeSnapshot::note_person`]).
            (faces_in_view == Some(0) && was.generation == token.generation).then(|| CachedFace {
                generation: was.generation,
                scope: ScopeSnapshot {
                    held: !reads,
                    sticky: reads,
                    ..whom
                },
                valid_until: (was.seen_until + gap.seen).min(at + gap.answered),
                seen_until: was.seen_until,
                named_at: was.named_at,
            })
        };
        let named = next.is_some();
        // Who is at the desk (`LAMP_DESK_OWNER_HOLD`, #9372), from this same
        // look: the known face named now, if any, and the faces in view. A
        // held name, sticky or unsure, is not matched: never a naming at the
        // desk (S5). A privacy change since `current()` above may have
        // forgotten the desk before this feeds it: checked again after,
        // forgotten again.
        #[cfg(test)]
        if let Some(hook) = BEFORE_DESK_SAW.take() {
            hook(self);
        }
        crate::at_desk::saw(
            next.as_ref().and_then(|face| face.scope.person.as_deref()),
            naming.held(),
            faces_in_view,
        );
        if !current() && crate::at_desk::on() {
            crate::at_desk::forget();
        }
        // The newest fresh sighting, for why a later line is the room's.
        if let Some(face) = next.as_ref()
            && let Ok(mut seen) = self.last_seen_until.lock()
        {
            *seen = Some(seen.map_or(face.seen_until, |was| was.max(face.seen_until)));
        }
        let next = next.or_else(held);
        *face = next;
        self.in_view.store(
            faces_in_view.map_or(0, |faces| faces as u64 + 1),
            Ordering::Release,
        );
        // Invalidation racing the assignment is enforced by the entry's
        // generation at snapshot, and reported here when already observed.
        let answered = current();
        // Only a fresh face named ends coldness ([`Self::is_cold`]); nobody,
        // or a face held only by its gap, does not.
        if answered && named {
            self.named_after
                .fetch_max(token.asked.saturating_add(1), Ordering::AcqRel);
        }
        answered
    }

    /// For the journal, with a gap held ([`Self::holding_gaps`]): what a
    /// line's scope was decided on, in ms and counts, never a name. The
    /// known face's last sighting ends [`crate::known_faces`]'s freshness
    /// after the eyes' last known file; negative while it is still fresh.
    pub fn gap_told(&self, now: Instant) -> Option<String> {
        self.gap?;
        let ago = |at: Instant| match now.checked_duration_since(at) {
            Some(after) => after.as_millis() as i64,
            None => -(at.duration_since(now).as_millis() as i64),
        };
        let answered = self
            .answered
            .try_lock()
            .ok()
            .and_then(|answered| answered.as_ref().map(|(_, at)| ago(*at)))
            .map_or("never".to_owned(), |ms| format!("{ms} ms ago"));
        let in_view = match self.in_view.load(Ordering::Acquire) {
            0 => "not known".to_owned(),
            faces => (faces - 1).to_string(),
        };
        let face = self.face.try_lock().ok()?;
        let face = face.as_ref().map_or("none cached".to_owned(), |face| {
            format!(
                "{}, its sighting ends {} ms ago",
                if face.scope.held { "held" } else { "seen" },
                ago(face.seen_until)
            )
        });
        Some(format!(
            "known face {face}, the lamp's last answer to someone known {answered}, faces in view {in_view}"
        ))
    }

    /// The privacy generation now: a late look ([`RequestScope::looking_later`])
    /// reads the cache only while it is the one its line was admitted in.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn snapshot(&self, now: Instant) -> ScopeSnapshot {
        self.snapshot_locking(now, false)
    }

    /// [`Self::snapshot`], waiting for the cache's lock when `wait` (a late
    /// look's last read, so a refresh holding it then is not the room's).
    fn snapshot_locking(&self, now: Instant, wait: bool) -> ScopeSnapshot {
        self.named_locking(now, wait)
            .map(|(scope, _)| scope)
            .unwrap_or_default()
    }

    /// [`Self::snapshot_locking`] with when the cached face was first named
    /// ([`CachedFace::named_at`]); `None` for the room's.
    fn named_locking(&self, now: Instant, wait: bool) -> Option<(ScopeSnapshot, Instant)> {
        let generation = self.generation.load(Ordering::Acquire);
        if generation == u64::MAX {
            return None;
        }
        let face = if wait {
            self.face.lock().ok()
        } else {
            self.face.try_lock().ok()
        };
        let named = face.and_then(|face| {
            face.as_ref()
                .filter(|face| face.generation == generation && now < face.valid_until)
                .map(|face| (face.scope.clone(), face.named_at))
        });
        named.filter(|_| generation == self.generation.load(Ordering::Acquire))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestKey {
    pub worker: BootId,
    pub session: u64,
    pub request: u64,
}

struct RequestContext {
    key: RequestKey,
    scope: ScopeSnapshot,
    /// Set once the line is found to be someone else's
    /// ([`ScopeLease::narrow_to_room`]): the room from then on, never wider.
    narrowed: AtomicBool,
    room: ScopeSnapshot,
    active: AtomicBool,
    /// A line admitted as the room's with the camera allowed: its late look
    /// (#2807), armed only if the face cache was cold at its start or went
    /// cold before its end plus [`KEEPER_WAIT`] ([`LateLook::armed`]).
    late: Option<LateLook>,
    /// The face cache a line with the camera allowed was admitted from, told
    /// when a face is remembered in it ([`ScopeLease::face_remembered`]).
    cache: Option<Arc<FaceCache>>,
    /// This request's own ask for everything was shown for its
    /// `forget_everything` ([`ScopeLease::mark_everything_asked`]).
    everything: AtomicBool,
    /// The id of this request's own new keep that the second route takes
    /// back on its own doubt (`LAMP_MEMORY_DOUBT_UNDOES`, C37), 0 for none
    /// ([`ScopeLease::mark_own_keep_undone`]).
    own_keep_undone: AtomicU64,
    /// The id of the named forget a one-face line's person agreed to on this
    /// line, the lamp having asked them once (#5627), 0 for none
    /// ([`ScopeLease::mark_forget_agreed`]).
    forget_agreed: AtomicU64,
    /// The `forget_everything` (bit 1) or `forget_my_face` (bit 2) a line
    /// theirs by their face alone in view agreed to on this line, held for
    /// that yes (`LAMP_ONE_FACE_FORGETS_ON_YES`), 0 for none
    /// ([`ScopeLease::mark_held_yes`]).
    held_yes: std::sync::atomic::AtomicU8,
    /// The kept id a correction (`remember` with `replaces`) agreed to on
    /// this line retires, held for that yes (`LAMP_ONE_FACE_FORGETS_ON_YES`),
    /// 0 for none ([`ScopeLease::mark_held_yes`]).
    correction_agreed: AtomicU64,
    /// The `forget` (its arguments as held) their yes on this line agreed
    /// to, held for it with `LAMP_ONE_FACE_FORGETS_ON_YES` on a line of
    /// theirs, by sight or by one face (the memory owner's call of 30 Nov on
    /// #8654), none for none ([`ScopeLease::mark_held_yes`]).
    forget_held: OnceLock<serde_json::Value>,
    /// The words that held forget was about when the lamp asked
    /// ([`ScopeLease::agreed_about`]), from the heard line, never the
    /// model's on the yes.
    forget_agreed_about: Mutex<Option<String>>,
    /// Narrowed to the room, its reply still told the admitted person's
    /// name ([`ScopeLease::name_for_reply`]).
    named: AtomicBool,
    /// [`Self::named`] by the one-face count, the mouth not read
    /// (`LAMP_SECOND_NAME_ONE_FACE`, [`ScopeLease::name_for_reply_by_one_face`]).
    named_by_one_face: AtomicBool,
    /// [`Self::named`] by `speaking_faces::named_alone` (no face seen
    /// speaking it, their face alone in view with at least one look of it
    /// read speaking), no other voice known for the line:
    /// its exchange may open the person's conversation going on for a carry
    /// ([`ScopeLease::name_for_conversation`]). Cleared by any later narrow
    /// and by another voice heard as the line is judged.
    named_conversation: AtomicBool,
    /// Narrowed to the room for want of a face seen speaking it, no face
    /// seen speaking it at all and the admitted person's own known face the
    /// only face in view: memory's hits alone may still read their scope
    /// (`LAMP_SECOND_MEMORY_HITS`, the memory owner's accepted risk of 4 Nov,
    /// [`ScopeLease::hits_by_face`]). Set and cleared under `one_face`'s lock.
    hits_face: AtomicBool,
    /// Carried as a person's conversation going on, no face seen speaking
    /// it (#4339, [`ScopeLease::carry_conversation`]): that person's scope
    /// held ([`ScopeSnapshot::held`]) from then on, unless narrowed.
    carried: OnceLock<ScopeSnapshot>,
    /// A carried line with no words of its own that answers, in its place,
    /// words this person's own face was seen saying in the line it cut
    /// short (`LAMP_HELD_WORDS_SEEN`, [`ScopeLease::answer_words_seen`]):
    /// their scope, not held, as that line's was.
    seen_words: OnceLock<ScopeSnapshot>,
    /// Carried for this person's keep only ([`ScopeLease::carry_keep_only`]):
    /// [`Self::carried`] is then the room's, held, and only the keep is
    /// theirs, held for their seen yes.
    keep_for: OnceLock<Arc<str>>,
    /// Carried, its keep waits for that conversation's person's yes
    /// (`LAMP_CONVERSATION_CARRIED_SAVES`, [`ScopeLease::save_carried`]).
    carried_saves: AtomicBool,
    /// The heard words of an earlier carried line whose held keep this
    /// request's seen yes released ([`ScopeLease::release_held_keep`]): its
    /// `remember` is a yes to the lamp's offer about that line.
    released_keep: OnceLock<String>,
    /// The known person (a memory id) whose face was the one face in view
    /// through this line, none seen speaking it, and no other voice heard
    /// (`LAMP_PERSON_SCOPE_ONE_FACE`, [`ScopeLease::take_by_one_face`]): its
    /// `remember` goes to their scope, and nothing else does. Its reads stay
    /// the room's. Cleared by any narrow after it ([`ScopeLease::narrow_to_room`]).
    one_face: Mutex<Option<Arc<str>>>,
    /// [`Self::one_face`] taken by `LAMP_PERSON_SCOPE_ONE_FACE_READS`
    /// ([`ScopeLease::read_by_one_face`], [`ScopeLease::keep_for_one_face_recorded`]):
    /// its exchange is journalled in their record, and no forget or yes runs
    /// on it, as nothing saw the mouth say it ([`ScopeLease::forgets_need_mouth`]).
    /// Set under `one_face`'s lock; it counts only while `one_face` is held.
    one_face_reads: AtomicBool,
    /// A carried line read and kept as the carried person's, as a lone known
    /// face's line is (`LAMP_CONVERSATION_CARRIED_MEMORY`,
    /// [`ScopeLease::read_carried`]): their scope, not held. Set once, with
    /// [`Self::one_face`] and [`Self::one_face_reads`], so no forget, yes or
    /// correction runs on it. Any narrow after it wins.
    carried_reads: OnceLock<ScopeSnapshot>,
    /// The owner (a memory id) a room's line with no face named is kept for,
    /// named at the desk within 5 min and no other face seen since
    /// (`LAMP_OWNER_AWAY_KEEP`, #9374, [`ScopeLease::keep_for_owner_away`]):
    /// its keep and journal only. Set under `one_face`'s lock; any narrow
    /// after it ends it.
    owner_away: OnceLock<Arc<str>>,
}

/// A keep's late look (#2807): the face cache and its generation when the
/// line was admitted, when that was, whether it was cold then and how many
/// times it had gone cold, and the keeper decided at the line's end
/// ([`ScopeLease::record_keeper`]), once.
struct LateLook {
    cache: Arc<FaceCache>,
    generation: u64,
    started: Instant,
    cold_at_start: bool,
    cold_count_at_start: u64,
    keeper: OnceLock<Option<String>>,
}
impl LateLook {
    /// Armed: the cache was cold at the line's start, or has gone cold
    /// since (#2807 on lamp-c0a4 at 05:13: the eyes' known file changed
    /// mid-line, after a warm start). A warm start with no cold event since
    /// arms nothing (El's P2 on #3108). Armed only since, its keeper must
    /// also have been in view as the line began
    /// ([`ScopeLease::face_at_end_seen`]).
    fn armed(&self) -> bool {
        self.cold_at_start || self.cache.cold_count() > self.cold_count_at_start
    }
}

/// Whether the eyes had a person's face in view at a time
/// (`speaking_faces::known_in_view_since`), when their view is there.
pub type InView<'a> = &'a dyn Fn(&str, Instant) -> bool;

/// How long past a line's end, at most, a line admitted as the room's waits
/// for the eyes to name a known face as its keeper (#2807): one refresh of
/// the face cache (200 ms) and a little. A face first named later is never
/// the keeper. A keep also waits at most this long for that decision.
pub const KEEPER_WAIT: Duration = Duration::from_millis(300);
/// How often the second voice refreshes the face cache from the eyes' known
/// file. Without the eyes' view, a line begun while the cache is cold keeps
/// for a known face only if it was named within this of the line's start
/// ([`ScopeLease::face_at_end_seen`]): a keep going to the wrong person's
/// memory is the worse failure (the first builder on #3108, 06:50).
pub const REFRESH_EVERY: Duration = Duration::from_millis(200);
/// How often that wait looks at the cache.
const KEEPER_POLL: Duration = Duration::from_millis(50);
/// How much longer than [`KEEPER_WAIT`] a keep waits, with
/// `LAMP_OWNER_AWAY_KEEP` on, for its line's late look to decide the owner
/// latch (`ScopeLease::keeps_for`): that look ends at the line's end plus
/// [`KEEPER_WAIT`], and the keep's own wait may give up just before it. The
/// face evidence's cutoff is unchanged.
pub const OWNER_AWAY_WAIT: Duration = Duration::from_millis(300);

/// Lines whose keep is someone's by the one-face rule, by request, with
/// that person's memory id ([`ScopeLease::take_by_one_face`],
/// [`ScopeLease::keep_for_one_face`]; a narrow takes a line off): read
/// after the line is over, when its lease is gone, to tell whose kept
/// things its room exchange may cite (`remember::keeper_cited`). Far more
/// lines than run at once, each a number, an id, and whether its exchange
/// is journalled in their record (`LAMP_PERSON_SCOPE_ONE_FACE_READS`,
/// [`one_face_record`]).
static ONE_FACE_LINES: Mutex<std::collections::VecDeque<(u64, String, bool)>> =
    Mutex::new(std::collections::VecDeque::new());
const ONE_FACE_LINES_MOST: usize = 64;

/// How a line's words were settled as a known person's, once its own
/// checks were done ([`mark_said_line`]): their own face seen saying it
/// (`Seen`), or carried in full for their conversation and read as theirs,
/// the rule having judged its voice (`ReadCarried`,
/// `LAMP_CONVERSATION_CARRIED_MEMORY`). A held line answering those words
/// in its place, cut short, answers them in that settled scope, never in a
/// narrower one its own lack of words gave it (lamp-0c4e, 10 Nov).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaidAs {
    Seen,
    ReadCarried,
}

/// Lines settled as a known person's, by request, with that person's
/// memory id and how ([`mark_said_line`]): read after the line is over,
/// when its lease is gone, by a held line answering its words in its place
/// ([`ScopeLease::answer_words_seen`], `second_provider::said_saying`). A
/// narrow takes a line off.
static SETTLED_LINES: Mutex<std::collections::VecDeque<(u64, String, SaidAs)>> =
    Mutex::new(std::collections::VecDeque::new());

/// `request`'s line was settled as `person`'s, so (`SaidAs`), or (`None`)
/// no longer so (a narrow).
pub fn mark_said_line(request: u64, said: Option<(&str, SaidAs)>) {
    let mut lines = SETTLED_LINES.lock().unwrap_or_else(|e| e.into_inner());
    lines.retain(|(line, _, _)| *line != request);
    if let Some((person, how)) = said {
        if lines.len() == ONE_FACE_LINES_MOST {
            lines.pop_front();
        }
        lines.push_back((request, person.to_owned(), how));
    }
}

/// `request`'s line was seen spoken by `person`'s own face, or (`None`) no
/// longer so (a narrow).
pub fn mark_seen_line(request: u64, person: Option<&str>) {
    mark_said_line(request, person.map(|person| (person, SaidAs::Seen)));
}

/// Whose `request`'s line was settled as, and how, as last marked
/// ([`mark_said_line`]); `None` for any other line, one narrowed, or one
/// forgotten past [`ONE_FACE_LINES_MOST`].
pub fn said_line(request: u64) -> Option<(String, SaidAs)> {
    SETTLED_LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(line, _, _)| *line == request)
        .map(|(_, person, how)| (person.clone(), *how))
}

/// Whose own face was seen speaking `request`'s line, as last marked
/// ([`mark_seen_line`]); `None` for any other line, one only read as
/// carried, one narrowed, or one forgotten past [`ONE_FACE_LINES_MOST`].
pub fn seen_line(request: u64) -> Option<String> {
    said_line(request)
        .filter(|(_, how)| *how == SaidAs::Seen)
        .map(|(person, _)| person)
}

/// `request`'s line is `person`'s keep by the one-face rule, or (`None`)
/// no longer anyone's. What the lease does; public for the memory's
/// contract tests, which have no lease.
pub fn mark_one_face_line(request: u64, person: Option<&str>) {
    mark_one_face(request, person, false);
}

/// [`mark_one_face_line`], its exchange also journalled in `person`'s
/// record (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, [`one_face_record`]).
/// Public for the memory's contract tests, which have no lease.
pub fn mark_one_face_record(request: u64, person: &str) {
    mark_one_face(request, Some(person), true);
}

fn mark_one_face(request: u64, person: Option<&str>, records: bool) {
    let mut lines = ONE_FACE_LINES.lock().unwrap_or_else(|e| e.into_inner());
    lines.retain(|(line, ..)| *line != request);
    if let Some(person) = person {
        if lines.len() == ONE_FACE_LINES_MOST {
            lines.pop_front();
        }
        lines.push_back((request, person.to_owned(), records));
    }
}

/// Whose keep `request`'s line was by the one-face rule, as last marked
/// ([`mark_one_face_line`]); `None` for any other line, or one forgotten
/// past [`ONE_FACE_LINES_MOST`].
pub fn one_face_line(request: u64) -> Option<String> {
    ONE_FACE_LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(line, ..)| *line == request)
        .map(|(_, person, _)| person.clone())
}

/// Whose record `request`'s exchange is journalled in by the one-face rule
/// (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, [`mark_one_face_record`]), as last
/// marked: `None` for a line marked without it, any other line, one a
/// narrow took off (another voice), or one forgotten past
/// [`ONE_FACE_LINES_MOST`]. Read by `remember::finished`, after the lease
/// is gone, before either journal backend.
pub fn one_face_record(request: u64) -> Option<String> {
    ONE_FACE_LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(line, _, records)| *line == request && *records)
        .map(|(_, person, _)| person.clone())
}

/// A line admitted from a name the eyes hold ([`ScopeSnapshot::sticky`]) is
/// taken as its person's by the one-face rule with reads from the start:
/// read and kept as theirs, and, as nothing matched their face, no forget,
/// correction, rule or yes runs on it ([`ScopeLease::forgets_need_mouth`],
/// [`ScopeLease::by_one_face`]). Any narrow after makes it the room's.
fn sticky_one_face(scope: &ScopeSnapshot) -> Option<Arc<str>> {
    scope.person.clone().filter(|_| scope.sticky)
}

/// Only this non-cloneable owner keeps the request authorized. Task leases
/// hold immutable data but cannot keep authorization alive after owner drop.
pub struct RequestScope {
    context: Arc<RequestContext>,
}
impl RequestScope {
    pub fn new(key: RequestKey, scope: ScopeSnapshot) -> Self {
        let (one_face, one_face_reads) = (sticky_one_face(&scope), scope.sticky);
        Self {
            context: Arc::new(RequestContext {
                key,
                scope,
                carried: OnceLock::new(),
                seen_words: OnceLock::new(),
                keep_for: OnceLock::new(),
                carried_saves: AtomicBool::new(false),
                released_keep: OnceLock::new(),
                one_face: Mutex::new(one_face),
                one_face_reads: AtomicBool::new(one_face_reads),
                carried_reads: OnceLock::new(),
                owner_away: OnceLock::new(),
                narrowed: AtomicBool::new(false),
                everything: AtomicBool::new(false),
                own_keep_undone: AtomicU64::new(0),
                forget_agreed: AtomicU64::new(0),
                held_yes: std::sync::atomic::AtomicU8::new(0),
                correction_agreed: AtomicU64::new(0),
                forget_held: OnceLock::new(),
                forget_agreed_about: Mutex::new(None),
                named: AtomicBool::new(false),
                named_by_one_face: AtomicBool::new(false),
                named_conversation: AtomicBool::new(false),
                hits_face: AtomicBool::new(false),
                room: ScopeSnapshot::room(),
                active: AtomicBool::new(true),
                late: None,
                cache: None,
            }),
        }
    }
    /// A line admitted while the camera was allowed. Only one admitted as
    /// the room's while `cache` is cold ([`FaceCache::is_cold`]: within
    /// [`COLD_FOR`] of a voice restart, a privacy change, a face remembered
    /// or a change in the eyes' known file, with no face named since), or
    /// during which `cache` goes cold before its end plus [`KEEPER_WAIT`]
    /// (decided at the end, [`ScopeLease::face_at_end`]), looks again for
    /// its keeps ([`ScopeLease::keeper_within`]): a warm cache that named
    /// nobody and saw no change through the line means nobody known was in
    /// view, and a known face first cached during it never takes the keep of
    /// a line someone off camera said (El's P2 on #3108). A person's or a
    /// held scope takes no late look, nor does anything once `cache`'s
    /// generation moves on (a privacy change).
    pub fn looking_later(key: RequestKey, scope: ScopeSnapshot, cache: Arc<FaceCache>) -> Self {
        let (one_face, one_face_reads) = (sticky_one_face(&scope), scope.sticky);
        let late = (scope.person.is_none() && !scope.held).then(|| {
            let cache = cache.clone();
            let generation = cache.generation();
            // The count first: a cold event between the two reads is seen
            // by one of them.
            let cold_count_at_start = cache.cold_count();
            let started = Instant::now();
            let cold_at_start = cache.is_cold(started);
            LateLook {
                cache,
                generation,
                started,
                cold_at_start,
                cold_count_at_start,
                keeper: OnceLock::new(),
            }
        });
        Self {
            context: Arc::new(RequestContext {
                key,
                scope,
                carried: OnceLock::new(),
                seen_words: OnceLock::new(),
                keep_for: OnceLock::new(),
                carried_saves: AtomicBool::new(false),
                released_keep: OnceLock::new(),
                one_face: Mutex::new(one_face),
                one_face_reads: AtomicBool::new(one_face_reads),
                carried_reads: OnceLock::new(),
                owner_away: OnceLock::new(),
                narrowed: AtomicBool::new(false),
                everything: AtomicBool::new(false),
                own_keep_undone: AtomicU64::new(0),
                forget_agreed: AtomicU64::new(0),
                held_yes: std::sync::atomic::AtomicU8::new(0),
                correction_agreed: AtomicU64::new(0),
                forget_held: OnceLock::new(),
                forget_agreed_about: Mutex::new(None),
                named: AtomicBool::new(false),
                named_by_one_face: AtomicBool::new(false),
                named_conversation: AtomicBool::new(false),
                hits_face: AtomicBool::new(false),
                room: ScopeSnapshot::room(),
                active: AtomicBool::new(true),
                late,
                cache: Some(cache),
            }),
        }
    }
    pub fn lease(&self) -> ScopeLease {
        ScopeLease {
            context: self.context.clone(),
        }
    }
    pub fn revoke(&self) {
        self.context.active.store(false, Ordering::Release);
        crate::speaking_faces::cancel_enrollment(self.context.key.request);
    }
}
impl Drop for RequestScope {
    fn drop(&mut self) {
        self.revoke();
    }
}

#[derive(Clone)]
pub struct ScopeLease {
    context: Arc<RequestContext>,
}
impl ScopeLease {
    pub fn key(&self) -> RequestKey {
        self.context.key
    }
    pub fn is_current(&self) -> bool {
        self.context.active.load(Ordering::Acquire)
    }
    /// None means revoked, NOT room. A borrowed snapshot is not an ongoing
    /// grant: recheck is_current at each RPC/output boundary after slow work.
    pub fn scope(&self) -> Option<&ScopeSnapshot> {
        self.is_current().then(|| {
            if self.context.narrowed.load(Ordering::Acquire) {
                &self.context.room
            } else if let Some(seen) = self.context.seen_words.get() {
                seen
            } else if let Some(reads) = self.context.carried_reads.get() {
                reads
            } else if let Some(carried) = self.context.carried.get() {
                carried
            } else {
                &self.context.scope
            }
        })
    }
    /// The original, directly admitted person while that grant is still in force.
    /// A later carry, one-face read, gap or sticky name cannot authorize early chat.
    pub(crate) fn directly_admitted_person(&self) -> Option<&str> {
        let scope = self.scope()?;
        if !std::ptr::eq(scope, &self.context.scope)
            || scope.held()
            || scope.sticky()
            || self.by_one_face()
        {
            return None;
        }
        scope.person()
    }
    /// The line turned out to be someone else's (a face seen speaking
    /// through it that is not the known person's, `crate::speaking_faces`):
    /// every later boundary reads the room. One way only; nothing widens a
    /// scope again.
    pub fn narrow_to_room(&self) {
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.context.narrowed.store(true, Ordering::Release);
        self.context.hits_face.store(false, Ordering::Release);
        // Any narrow after the name is a sign of someone else: the line
        // opens no conversation of theirs (Thirteen's P1 on #5448).
        self.context
            .named_conversation
            .store(false, Ordering::Release);
        // A name by the one-face count is undone by any later narrow, as the
        // hits fallback is (`LAMP_SECOND_NAME_ONE_FACE`): any sign of
        // someone else wins. Taken after the narrow that names it.
        if self.context.named_by_one_face.swap(false, Ordering::AcqRel) {
            self.context.named.store(false, Ordering::Release);
        }
        if one_face.take().is_some() || self.context.owner_away.get().is_some() {
            mark_one_face_line(self.context.key.request, None);
        }
        // Nor were its words theirs, seen said or read ([`said_line`]).
        mark_said_line(self.context.key.request, None);
    }

    /// A line narrowed to the room ([`Self::narrow_to_room`]) with no face
    /// seen speaking it at all, the admitted person's own known face the only
    /// face in view through it: memory's hits on it may read that person's scope, the
    /// face in view and the person it was admitted for agreeing
    /// (`LAMP_SECOND_MEMORY_HITS`'s fallback, the memory owner's call on 4
    /// Nov, accepting reviewer-two's off-camera risk on #3371: a voice off
    /// camera while they sit silent is told their hits). Nothing else reads
    /// it: the line's scope, keeps, recall, notes, forgets and yes stay the
    /// room's. Taken after the narrow, and undone by any later one (another
    /// voice, another person's words): any sign of someone else wins.
    /// `false`, and nothing changed, for a revoked line, one not narrowed,
    /// or one admitted as nobody's.
    pub fn fall_back_to_face_for_hits(&self) -> bool {
        let _one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.is_current()
            || !self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.person().is_none()
        {
            return false;
        }
        self.context.hits_face.store(true, Ordering::Release);
        true
    }

    /// The person whose scope memory's hits may read by the face in view
    /// ([`Self::fall_back_to_face_for_hits`]), while the lease is current.
    /// Never authority for anything but the hits.
    pub fn hits_by_face(&self) -> Option<&str> {
        (self.is_current() && self.context.hits_face.load(Ordering::Acquire))
            .then(|| self.context.scope.person())
            .flatten()
    }

    /// A line no face was seen speaking, with nothing to say it was anyone
    /// else's, in the conversation `person` (a memory id) is in (#4339): told
    /// from that conversation as it stood, as a line held by a face's gap is
    /// ([`ScopeSnapshot::held`]). On lamp-3e83 one such line of the owner's
    /// dropped to the room's and the chat lost the talk and asked its
    /// question again; on lamp-06c1 (29 Oct) 13 of 68 turns with the person
    /// in view throughout were not theirs, 5 of them admitted as the room's
    /// with no face named at all. So a line admitted as `person`'s, or as the
    /// room's, may be carried; one admitted as someone else's may not. Held,
    /// it is their thread and the exchanges before it, and never memory's
    /// reads, a keep, a forget or a yes, and never journalled: no memory
    /// authority is widened, only the conversation it is told. `false`, and
    /// nothing changed, for a revoked or narrowed line, one admitted as
    /// another person's, or one already carried for another; a later
    /// [`Self::narrow_to_room`] still narrows it.
    pub fn carry_conversation(&self, person: &str) -> bool {
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.person().is_some_and(|own| own != person)
        {
            return false;
        }
        let held = ScopeSnapshot {
            person: Some(Arc::from(person)),
            held: true,
            sticky: false,
            eyes_held: false,
        };
        let carried = self.context.carried.get_or_init(|| held);
        carried.person() == Some(person)
    }

    /// [`Self::carry_conversation`] for a conversation `person` only opened
    /// by a room's line named for them ([`Self::named_for_conversation`]):
    /// its keep alone is carried. Its scope is the room's, held
    /// ([`ScopeSnapshot::held`]): told the room's thread, never their
    /// thread, running summary, recall, note or hits, and no forget or yes;
    /// with [`Self::save_carried`], its `remember` is held for `person`'s
    /// own seen yes and written in their scope on it ([`Self::saves_carried`]).
    /// A name with no face seen speaking the line, their face alone in view
    /// with at least one look of it read speaking, fits a partner off
    /// camera while they nod (Heron's P2 on #5448), so nothing of theirs is
    /// told on it. `false`, and nothing changed, as for
    /// [`Self::carry_conversation`].
    pub fn carry_keep_only(&self, person: &str) -> bool {
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.person().is_some_and(|own| own != person)
        {
            return false;
        }
        let keep_for = self.context.keep_for.get_or_init(|| Arc::from(person));
        if &**keep_for != person {
            return false;
        }
        let held = ScopeSnapshot {
            person: None,
            held: true,
            sticky: false,
            eyes_held: false,
        };
        let carried = self.context.carried.get_or_init(|| held);
        carried.person().is_none()
    }

    /// A carried line with no words of its own answers, in its place, words
    /// `person`'s own face was seen saying in the line it cut short
    /// ([`seen_line`], `LAMP_HELD_WORDS_SEEN`): the words are theirs, seen
    /// said, so they are answered in their scope as that line's would have
    /// been, not held, their keeps, corrections and forgets run, and its
    /// exchange is journalled. lamp-06c1, build 11091, 10 Nov rerun, S1:
    /// "Lamp. Actually, my bike is blue now." (request 83) was seen spoken
    /// by her face, cut by a 0-word line (84), and answered in 85's place
    /// as a carried line: no memory note, no reads, its correction held for
    /// a yes, so the lamp said it had nothing about the bike's colour, and
    /// blue was never kept. Only a line carried in full for `person`'s
    /// conversation ([`Self::carry_conversation`]: no face seen speaking
    /// it, their own face in view, no other) takes it; `false`, and nothing
    /// changed, for one revoked, narrowed, admitted held by a gap, carried
    /// for a keep only, or carried for someone else. A later narrow still
    /// makes it the room's.
    pub fn answer_words_seen(&self, person: &str) -> bool {
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.held
            || self.context.scope.sticky
            || self.context.keep_for.get().is_some()
            || self.context.carried.get().and_then(ScopeSnapshot::person) != Some(person)
        {
            return false;
        }
        let seen = self.context.seen_words.get_or_init(|| ScopeSnapshot {
            person: Some(Arc::from(person)),
            held: false,
            sticky: false,
            eyes_held: false,
        });
        if seen.person() != Some(person) {
            return false;
        }
        // Theirs, seen said: no one-face refusal, nothing held for a yes.
        *one_face = None;
        self.context.one_face_reads.store(false, Ordering::Release);
        self.context.carried_saves.store(false, Ordering::Release);
        true
    }

    /// A carried line ([`Self::carry_conversation`]) may save: its
    /// `remember` is held, in memory only, for the carried person's yes,
    /// their own face seen saying it, and then written in their scope, the
    /// conversation's own (`LAMP_CONVERSATION_CARRIED_SAVES`, #4339,
    /// approved 30 Oct; the first builder's call on #4508). Nothing is
    /// written or journalled from the carried line itself, and its scope
    /// stays held ([`ScopeSnapshot::held`]): no recall, note or hits, no
    /// forget and no yes. `false`, and nothing changed, for a line not
    /// carried, narrowed, revoked, or admitted held only by a face's gap.
    pub fn save_carried(&self) -> bool {
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.held
            || self.context.carried.get().is_none()
        {
            return false;
        }
        self.context.carried_saves.store(true, Ordering::Release);
        true
    }

    /// A carried line ([`Self::carry_conversation`]) read and kept as the
    /// carried person's, as a lone known face's line is
    /// ([`Self::read_by_one_face`]; `LAMP_CONVERSATION_CARRIED_MEMORY`, the
    /// memory owner's decision of 9 Nov after lamp-06c1's S14 run: 11 of 14
    /// asks failed on carried lines though the facts were stored). Its
    /// [`Self::scope`] is theirs, not held: recall, hits, the memory note and
    /// their thread; its `remember` is written in their scope at once
    /// ([`Self::kept_by_one_face`]). No forget of any kind, no correction,
    /// rule or yes runs on it ([`Self::forgets_need_mouth`]), but for the
    /// held face rename's yes behind `LAMP_NAMES_RENAME_YES`, taken only
    /// from its carried person (`second_provider::held_rename`, the memory
    /// owner's OK on #6859, 13 Nov), and it is
    /// still never journalled or summarised ([`Self::reads_carried`]). Who
    /// counts as carried is unchanged: only a line already carried in full
    /// for `person`'s conversation. Any later narrow makes it the room's.
    /// `false`, and nothing changed, for a revoked, narrowed or uncarried
    /// line, one carried for a keep only ([`Self::carry_keep_only`]), or one
    /// admitted held only by a face's gap.
    pub fn read_carried(&self) -> bool {
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.scope.held
            || self.context.keep_for.get().is_some()
            || self.context.seen_words.get().is_some()
        {
            return false;
        }
        let Some(person) = self
            .context
            .carried
            .get()
            .and_then(ScopeSnapshot::person)
            .map(Arc::<str>::from)
        else {
            return false;
        };
        let reads = self.context.carried_reads.get_or_init(|| ScopeSnapshot {
            person: Some(person.clone()),
            held: false,
            sticky: false,
            eyes_held: false,
        });
        if reads.person() != Some(&*person) {
            return false;
        }
        *one_face = Some(person);
        self.context.one_face_reads.store(true, Ordering::Release);
        true
    }

    /// Whether this line is read as its carried person's
    /// ([`Self::read_carried`]), while current and no narrow came after: its
    /// exchange is still kept out of every summary, and out of the journal
    /// unless `LAMP_FACE_STICKY` is on, which journals it in their record
    /// (the sticky plan's T9, `worker::keep_out_scoped`).
    pub fn reads_carried(&self) -> bool {
        self.is_current()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.seen_words.get().is_none()
            && self.context.carried_reads.get().is_some()
    }

    /// The carried person whose yes this line's keep waits for
    /// ([`Self::save_carried`]): while current, not narrowed, and only for
    /// a line marked to save.
    pub fn saves_carried(&self) -> Option<&str> {
        (self.is_current()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.seen_words.get().is_none()
            && self.context.carried_saves.load(Ordering::Acquire))
        .then(|| match self.context.keep_for.get() {
            Some(person) => Some(&**person),
            None => self.context.carried.get().and_then(ScopeSnapshot::person),
        })
        .flatten()
    }

    /// A line narrowed to the room whose admitted person's face was alone in
    /// view, none seen speaking it (`speaking_faces::named_alone`,
    /// lamp-3e83): its reply is told their name, and nothing else. Its
    /// scope, memory, thread and every keep, recall and forget stay the
    /// room's ([`Self::scope`]); only [`Self::named_for_reply`] reads this
    /// (reviewer-three's P2 on #4090).
    pub fn name_for_reply(&self) {
        self.context.named.store(true, Ordering::Release);
    }

    /// [`Self::name_for_reply`], named by the one-face count rather than the
    /// mouth read; taken after the narrow, and undone by any later one
    /// ([`Self::narrow_to_room`]): any sign of someone else wins. Named by the
    /// one-face count rather than the
    /// mouth read (`LAMP_SECOND_NAME_ONE_FACE`, the memory owner's call of 5
    /// Nov, `speaking_faces::named_one_face`): no face seen speaking it, not
    /// carried, their own known face the one face in view, no other voice
    /// heard. Only [`Self::named_by_one_face_for_reply`] reads it, for the
    /// reply's name (`worker::known_person_for`); every memory boundary
    /// still reads [`Self::scope`], the room's.
    pub fn name_for_reply_by_one_face(&self) {
        self.context
            .named_by_one_face
            .store(true, Ordering::Release);
        self.name_for_reply();
    }

    /// A line named for its reply by `speaking_faces::named_alone`
    /// ([`Self::name_for_reply`]: no face seen speaking it, the person's
    /// face alone in view with at least one look of it read speaking; never
    /// their mouth seen saying it), with the voice
    /// rule there and no other voice known: its room's exchange may open
    /// their conversation going on for a carry
    /// ([`Self::named_for_conversation`], `Thread::lamp_for_named`;
    /// lamp-06c1, 5 Nov, S4). Never by the one-face count alone, which
    /// names a silent face. Taken after the narrow that names it; undone by
    /// any later narrow and by another voice heard as the line is judged
    /// ([`Self::drop_conversation_name`]): any sign of someone else wins.
    pub fn name_for_conversation(&self) {
        if self.context.named.load(Ordering::Acquire) {
            self.context
                .named_conversation
                .store(true, Ordering::Release);
        }
    }

    /// Takes back [`Self::name_for_conversation`]: another voice heard.
    pub fn drop_conversation_name(&self) {
        self.context
            .named_conversation
            .store(false, Ordering::Release);
    }

    /// The person whose conversation this narrowed line's room exchange
    /// opens or goes on ([`Self::name_for_conversation`]), while current
    /// and still named. Never authority to act: only
    /// `Thread::going_on_with` reads it, for a carry.
    pub fn named_for_conversation(&self) -> Option<&str> {
        self.context
            .named_conversation
            .load(Ordering::Acquire)
            .then(|| self.named_for_reply())
            .flatten()
    }

    /// The admitted person a narrowed line's reply is told by name under
    /// `LAMP_SECOND_NAME_ONE_FACE` ([`Self::name_for_reply_by_one_face`]),
    /// while the lease is current. Never authority to act.
    pub fn named_by_one_face_for_reply(&self) -> Option<&str> {
        self.context
            .named_by_one_face
            .load(Ordering::Acquire)
            .then(|| self.named_for_reply())
            .flatten()
    }

    /// A line admitted as a known person's, theirs only by the one-face rule
    /// (`LAMP_PERSON_SCOPE_ONE_FACE`, the launch testers' item 1 on #3997):
    /// their known face the one face in view, none seen speaking it, and no
    /// other voice heard in the conversation. Narrowed to the room, so every
    /// read (recall, hits, the memory note, the person's context, their
    /// thread) is the room's; only its `remember` goes to their scope
    /// ([`Self::kept_by_one_face`]). A guest off camera who begins a
    /// conversation while they sit silent reads the same, so their memory
    /// is never read on it (reviewer-three's P1 on #4584, option 2). `false`,
    /// and nothing changed, for a revoked line or one admitted as nobody's.
    pub fn take_by_one_face(&self) -> bool {
        let Some(person) = self.context.scope.person().filter(|_| self.is_current()) else {
            return false;
        };
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.context.narrowed.store(true, Ordering::Release);
        *one_face = Some(Arc::from(person));
        mark_one_face_line(self.context.key.request, Some(person));
        true
    }

    /// [`Self::take_by_one_face`] for a line admitted as the room's whose
    /// known face the eyes named late (#2807): its `remember` goes to
    /// `person`'s scope, its reads and every other call stay the room's.
    /// `false`, and nothing changed, for a revoked, narrowed or carried line,
    /// or one admitted as someone's.
    pub fn keep_for_one_face(&self, person: &str) -> bool {
        self.keep_for_one_face_with(person, false)
    }

    /// [`Self::keep_for_one_face`] with `LAMP_PERSON_SCOPE_ONE_FACE_READS`:
    /// its reads were told the room's already, but its exchange is
    /// journalled in `person`'s record ([`one_face_record`]) and no forget
    /// or yes runs on it ([`Self::forgets_need_mouth`]).
    pub fn keep_for_one_face_recorded(&self, person: &str) -> bool {
        self.keep_for_one_face_with(person, true)
    }

    fn keep_for_one_face_with(&self, person: &str, records: bool) -> bool {
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.carried.get().is_some()
            || self.context.scope.person().is_some()
        {
            return false;
        }
        *one_face = Some(Arc::from(person));
        self.context
            .one_face_reads
            .store(records, Ordering::Release);
        mark_one_face(self.context.key.request, Some(person), records);
        true
    }

    /// [`Self::take_by_one_face`] with `LAMP_PERSON_SCOPE_ONE_FACE_READS`
    /// (the memory owner's 16:43 "apply it" on #5385, read by the PM as
    /// saving and recall, not forgetting; #5522): the line is not narrowed,
    /// so it is told and read as the admitted person's ([`Self::scope`]):
    /// recall, hits, the memory note, their thread and its exchange's
    /// record. Its keep is theirs ([`Self::kept_by_one_face`]). No forget,
    /// and no yes to a held one, runs on it at once
    /// ([`Self::forgets_need_mouth`]): a forget is not undone. With
    /// `LAMP_ONE_FACE_FORGETS_ON_YES` (#8654; off in the product) it is held
    /// for their plain yes instead, the mouth never used (the memory owner,
    /// 25 Nov and 27 Nov 14:11, replacing their 16:49 rule); with it off,
    /// it still needs the mouth seen saying it. The known risk: a guest off camera, the
    /// person's face silent and alone in view and no other voice heard, is
    /// told the person's memory. Any later narrow (another voice) makes it
    /// the room's, keeps and all. `false`, and nothing changed, for a
    /// revoked, narrowed, carried or held line, or one admitted as nobody's.
    pub fn read_by_one_face(&self) -> bool {
        let Some(person) = self.context.scope.person().filter(|_| self.is_current()) else {
            return false;
        };
        let mut one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.context.narrowed.load(Ordering::Acquire)
            || self.context.carried.get().is_some()
            || self.context.scope.held
        {
            return false;
        }
        *one_face = Some(Arc::from(person));
        self.context.one_face_reads.store(true, Ordering::Release);
        mark_one_face(self.context.key.request, Some(person), true);
        true
    }

    /// Whether this line is someone's by the one-face rule with
    /// `LAMP_PERSON_SCOPE_ONE_FACE_READS` ([`Self::read_by_one_face`],
    /// [`Self::keep_for_one_face_recorded`]), while current and no narrow
    /// came after: nothing saw the mouth say it, so no forget of any kind
    /// (one thing, everything, a face, a rule) and no yes runs on it at
    /// once, a single-item forget its keep reaches
    /// ([`Self::reached_by_one_face`]) among them (the memory owner, 16:49
    /// on #5385). The name is the old rule's: with
    /// `LAMP_ONE_FACE_FORGETS_ON_YES` (#8654; off in the product) such a
    /// forget or correction is held for their plain yes and the mouth is
    /// never used (the memory owner, 25 Nov and 27 Nov 14:11).
    pub fn forgets_need_mouth(&self) -> bool {
        if !self.is_current() {
            return false;
        }
        let one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        one_face.is_some() && self.context.one_face_reads.load(Ordering::Acquire)
    }

    /// Whether this line is its person's by their own known face alone in
    /// view, the mouth not seen saying it ([`Self::forgets_need_mouth`]),
    /// and nothing else: not carried in their conversation, not from a name
    /// the eyes hold ([`Self::sticky_held`]), not held by a face's gap, not
    /// narrowed, and not answering words seen said. With
    /// `LAMP_ONE_FACE_FORGETS_ON_YES` (the memory owner's ruling on #8570),
    /// such a line's forget or correction is held for their yes, and their
    /// yes on such a line runs it (`second_provider::hold_on_face_yes`).
    pub fn in_view_by_one_face(&self) -> bool {
        self.forgets_need_mouth()
            && !self.sticky_held()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.carried.get().is_none()
            && self.context.seen_words.get().is_none()
            && !self.context.scope.held
            && self.context.scope.person().is_some()
    }

    /// Whether this line is its known person's for a forget or a
    /// correction held for their yes, and for that yes, with
    /// `LAMP_ONE_FACE_FORGETS_ON_YES` (the memory owner's call of 30 Nov on
    /// #8654, "keep it simple, single user experience"): no face count and
    /// no mouth check, so by sight or by their face alone in view alike. Not
    /// a carried line, one from a name the eyes hold ([`Self::sticky_held`]),
    /// one held by a face's gap, one narrowed to the room, nor one admitted
    /// as nobody's.
    pub fn theirs_for_a_yes(&self) -> bool {
        self.is_current()
            && !self.sticky_held()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.carried.get().is_none()
            && !self.context.scope.held
            && self.context.scope.person().is_some()
    }

    /// Whether a correction (`replaces`) on this line is refused: it retires
    /// the old fact, as a forget would (the privacy read's P2 on #5592). On a
    /// line someone's by the one-face rule with its reads
    /// ([`Self::forgets_need_mouth`]), or kept for the owner away
    /// ([`Self::kept_for_owner_away`], Seventh's P2 on #9382): nothing saw
    /// the mouth say it either way.
    pub fn corrections_need_mouth(&self) -> bool {
        self.forgets_need_mouth() || self.kept_for_owner_away().is_some()
    }

    /// Whether this line was admitted from a name the eyes hold, not match
    /// ([`ScopeSnapshot::sticky`]), while current and no narrow came after:
    /// no forget of any kind, no correction, rule or yes runs on it, the
    /// single-item yes (#5627) included; only the lamp's own take-back of
    /// its own keep does (`second_provider::one_face_refused`).
    pub fn sticky_held(&self) -> bool {
        self.is_current()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.scope.sticky
    }

    /// Whose scope this line's `remember` goes to by the one-face rule
    /// ([`Self::take_by_one_face`], [`Self::keep_for_one_face`]), while the
    /// lease is current and no narrow came after. Never a read, a forget or
    /// a yes: only a keep reads it, and the done-already note of a yes after
    /// that keep (`remember::done_for_yes_in`, a note only). The one named
    /// exception is the held face rename behind `LAMP_NAMES_RENAME_YES`,
    /// whose yes it may take, as a written risk accepted
    /// (`second_provider::held_rename`, docs/eyes.md), on a carried line read
    /// as theirs too ([`Self::read_carried`], #6859).
    pub fn kept_by_one_face(&self) -> Option<String> {
        if !self.is_current() {
            return None;
        }
        self.context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            .map(str::to_owned)
    }

    /// Whose scope this line's memory call `name` also reaches by the
    /// one-face rule: the one place the keep and the forget are decided, so
    /// a forget is never narrower than the keep (Fourteen's forget FAIL on
    /// lamp-9adf, build 9699: "forget my coffee" searched only the room's
    /// while the coffee was kept as theirs). A `remember` goes to
    /// [`Self::kept_by_one_face`]; a single-item `forget` searches that
    /// person's scope and then the room's on a real no-match there
    /// (`remember::run_one_face_forget`), each re-checked right before its
    /// run.
    /// Every read (`recall`, hits, notes, context) stays the room's, except
    /// a yes's done-already lookup (`remember::done_for_yes_in`), which asks
    /// it for `remember` and finds only that person's done keep or change
    /// from the last turn, never their forget: a note only, nothing read,
    /// forgotten or retired. `forget_everything` and a held forget's yes are
    /// never theirs by it.
    /// `None` for any other call, and whenever [`Self::kept_by_one_face`]
    /// is: a revoked line, one narrowed after, or none taken (a second
    /// face, no known face, another voice).
    pub fn reached_by_one_face(&self, name: &str) -> Option<String> {
        matches!(name, crate::remember::REMEMBER | crate::remember::FORGET)
            .then(|| self.kept_by_one_face())
            .flatten()
    }

    /// A room's line with no face named, kept for the `owner` (a memory id)
    /// away from the eyes (`LAMP_OWNER_AWAY_KEEP`, #9374): the owner named at
    /// the desk within 5 min and no other face, known or not, seen since
    /// (`at_desk::owner_away`). Its plain `remember` goes to their scope
    /// ([`Self::keeps_for`]) and its exchange is journalled in their record
    /// ([`one_face_record`]); every read stays the room's, and it is no
    /// one-face line: no yes, rename or reminder read is theirs by it
    /// ([`Self::kept_by_one_face`] stays `None`). A forget naming what or
    /// which reaches their scope only to be refused there, as on a one-face
    /// line, and a correction is refused as a forget is
    /// ([`Self::corrections_need_mouth`], Seventh's P2 on #9382): nothing saw
    /// the mouth say it. A narrow after it (`narrow_to_room`) makes it the
    /// room's. `false`, and nothing changed, for a revoked, narrowed or
    /// carried line, one admitted as someone's or held, or one a face
    /// already keeps for (named late, or by the one-face rule).
    pub fn keep_for_owner_away(&self, owner: &str) -> bool {
        let one_face = self
            .context
            .one_face
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.is_current()
            || self.context.narrowed.load(Ordering::Acquire)
            || self.context.carried.get().is_some()
            || self.context.scope.person().is_some()
            || one_face.is_some()
        {
            return false;
        }
        if &**self.context.owner_away.get_or_init(|| Arc::from(owner)) != owner {
            return false;
        }
        mark_one_face_record(self.context.key.request, owner);
        true
    }

    /// The owner this line is kept for away ([`Self::keep_for_owner_away`]),
    /// while current and no narrow came after.
    pub fn kept_for_owner_away(&self) -> Option<&str> {
        (self.is_current() && !self.context.narrowed.load(Ordering::Acquire))
            .then(|| self.context.owner_away.get())
            .flatten()
            .map(|owner| &**owner)
    }

    /// Whose scope this line's memory call `name` reaches besides its own:
    /// the one-face rule's ([`Self::reached_by_one_face`]), else the owner's
    /// away keep ([`Self::keep_for_owner_away`]), for a `remember` or a
    /// single-item `forget` only. The one place the keep is decided for a
    /// line with no face seen saying it (`tools`' memory dispatch and its
    /// re-check, `remember::run_one_face_keep`).
    ///
    /// With `LAMP_OWNER_AWAY_KEEP` on, the away keep is read only once this
    /// line's late look has recorded its keeper, which comes after the owner
    /// latch is decided (`second_provider`'s late look): waiting at most
    /// [`OWNER_AWAY_WAIT`] past [`Self::keeper_within`]'s own wait, and the
    /// room's if nothing is recorded by then (deehw's P2 on #9382). Off, no
    /// wait.
    pub fn keeps_for(&self, name: &str) -> Option<String> {
        self.reached_by_one_face(name).or_else(|| {
            matches!(name, crate::remember::REMEMBER | crate::remember::FORGET)
                .then(|| {
                    if crate::at_desk::owner_away_switched() {
                        self.await_keeper_record(OWNER_AWAY_WAIT);
                    }
                    self.kept_for_owner_away().map(str::to_owned)
                })
                .flatten()
        })
    }

    /// Waits at most `wait` for this line's late look to record its keeper
    /// ([`Self::record_keeper`]); at once for a line not looking later, or
    /// one closed or already recorded.
    fn await_keeper_record(&self, wait: Duration) {
        let until = Instant::now() + wait;
        while let Some(late) = self.late_open()
            && late.keeper.get().is_none()
            && let Some(left) = until.checked_duration_since(Instant::now())
            && !left.is_zero()
        {
            std::thread::sleep(left.min(KEEPER_POLL));
        }
    }

    /// Whether this line's keep is someone's by the one-face rule
    /// ([`Self::kept_by_one_face`]): a held forget's yes on it is never one.
    pub fn by_one_face(&self) -> bool {
        self.kept_by_one_face().is_some()
    }

    /// The admitted person whose name a narrowed line's reply is told
    /// ([`Self::name_for_reply`]), while the lease is current. Never
    /// authority to act: every memory boundary reads [`Self::scope`].
    pub fn named_for_reply(&self) -> Option<&str> {
        (self.is_current()
            && self.context.narrowed.load(Ordering::Acquire)
            && self.context.named.load(Ordering::Acquire))
        .then(|| self.context.scope.person())
        .flatten()
    }

    /// The person (a memory id) this line is carried for as their
    /// conversation going on ([`Self::carry_conversation`], #4339), while
    /// the lease is current and not narrowed. Never authority to act: only
    /// the by-default name reads it, for the reply (`person::someone_else_now`).
    pub fn carried_for(&self) -> Option<&str> {
        (self.is_current()
            && !self.context.narrowed.load(Ordering::Acquire)
            && self.context.seen_words.get().is_none())
        .then(|| self.context.carried.get())
        .flatten()
        .and_then(ScopeSnapshot::person)
    }

    /// The known person this line was admitted as, whatever came after:
    /// revoked, or narrowed to the room. Never authority to act, only to say
    /// what could not be done for them (reviewer-three's P2 on #3564); every
    /// send rechecks [`Self::scope`].
    pub fn admitted_person(&self) -> Option<&str> {
        self.context.scope.person()
    }

    /// This request's own ask for everything was shown for the
    /// `forget_everything` it runs: its words ask for everything, the same
    /// person asked just before, or they said yes to it held (the second
    /// route's guard, #3608). Only the second route's dispatcher marks it,
    /// as only it can make an [`EverythingShown`]; Live and texts never do,
    /// so there a forget of everything keeps the face (#3564, Reviewer-two's
    /// P2s). It lives with the request and goes with it.
    pub(crate) fn mark_everything_asked(&self, _shown: &crate::second_provider::EverythingShown) {
        self.context.everything.store(true, Ordering::Release);
    }

    /// The forget by id `id` that takes back this request's own new keep,
    /// which this request's next round doubted (`LAMP_MEMORY_DOUBT_UNDOES`,
    /// C37): run on a line its person's by their face alone in view too
    /// ([`Self::forgets_need_mouth`]), as it only undoes what the lamp kept
    /// for them a moment ago. Only the second route makes the
    /// [`crate::second_provider::OwnKeepUndone`] it needs, and only for the
    /// id of the keep it just ran. It lives with the request.
    pub(crate) fn mark_own_keep_undone(
        &self,
        _undone: &crate::second_provider::OwnKeepUndone,
        id: u64,
    ) {
        self.context.own_keep_undone.store(id, Ordering::Release);
    }

    /// Whether `args`, a `forget`'s, takes back exactly the keep marked by
    /// [`Self::mark_own_keep_undone`]: its `source_id` alone.
    pub(crate) fn undoes_own_keep(&self, args: &serde_json::Value) -> bool {
        let marked = self.context.own_keep_undone.load(Ordering::Acquire);
        marked != 0
            && args["source_id"].as_u64() == Some(marked)
            && args.as_object().is_some_and(|args| args.len() == 1)
    }

    /// The forget by id `id` their yes on this line agreed to, the lamp
    /// having asked them once about it on a line theirs only by their face
    /// alone in view (`LAMP_PERSON_SCOPE_ONE_FACE_READS`, the PM's cost
    /// ruling on #5627): it runs on this line though it is theirs by one
    /// face too ([`Self::forgets_need_mouth`]), where the yes was the
    /// private room's. Only the second route makes the
    /// [`crate::second_provider::OneFaceForgetYes`] it needs, and only for
    /// the held call's own id and the words it was about (`about`, as the
    /// lamp held them when it asked). It lives with the request.
    pub(crate) fn mark_forget_agreed(
        &self,
        _agreed: &crate::second_provider::OneFaceForgetYes,
        id: u64,
        about: Option<&str>,
    ) {
        if let Ok(mut held) = self.context.forget_agreed_about.lock() {
            *held = about.map(str::to_owned);
        }
        self.context.forget_agreed.store(id, Ordering::Release);
    }

    /// The words the forget marked by [`Self::mark_forget_agreed`] was about
    /// when the lamp asked: all its yes widens by (their exchanges, the
    /// observations and the app's facts naming it), never the `about` the
    /// model's call carries on the yes (the Reviewer-lead's P2-a on #8300).
    pub(crate) fn agreed_about(&self) -> Option<String> {
        self.context
            .forget_agreed_about
            .lock()
            .ok()
            .and_then(|held| held.clone())
    }

    /// Whether `args`, a `forget`'s, is exactly the forget marked by
    /// [`Self::mark_forget_agreed`]: its `source_id`, and at most the words
    /// it was about (`about`, text), which take that person's exchanges
    /// about it too (C128).
    pub(crate) fn agreed_forget(&self, args: &serde_json::Value) -> bool {
        let marked = self.context.forget_agreed.load(Ordering::Acquire);
        marked != 0
            && args["source_id"].as_u64() == Some(marked)
            && args.as_object().is_some_and(|args| {
                args.iter()
                    .all(|(key, value)| key == "source_id" || (key == "about" && value.is_string()))
            })
    }

    /// The `forget_everything`, `forget_my_face` or correction (`remember`
    /// with `replaces`) `name` with `args` that their yes on this line
    /// agreed to, held for it on a line theirs by their face alone in view
    /// (`LAMP_ONE_FACE_FORGETS_ON_YES`, the memory owner's ruling on #8570),
    /// or a `set_role` or `end_role` run on the request on such a line (the
    /// memory owner's calls of 27 Nov on #8654):
    /// it runs on this line though it is theirs by one face too
    /// ([`Self::forgets_need_mouth`]). Only the second route's held run
    /// makes the [`crate::second_provider::OneFaceForgetYes`] it needs. With
    /// the memory owner's call of 30 Nov on #8654 a `forget` held as called
    /// is marked too, by its exact arguments. Any other call marks nothing.
    /// It lives with the request.
    pub(crate) fn mark_held_yes(
        &self,
        _agreed: &crate::second_provider::OneFaceForgetYes,
        name: &str,
        args: &serde_json::Value,
    ) {
        match name {
            crate::remember::FORGET_EVERYTHING => {
                self.context.held_yes.fetch_or(1, Ordering::AcqRel);
            }
            crate::known_faces::FORGET => {
                self.context.held_yes.fetch_or(2, Ordering::AcqRel);
            }
            // A `forget` held as called on a line of theirs (the memory
            // owner's call of 30 Nov on #8654): exactly those arguments.
            crate::remember::FORGET => {
                let _ = self.context.forget_held.set(args.clone());
            }
            // A role set or end run on the request by their face alone in
            // view (the memory owner's "Run on the request", 27 Nov on
            // #8654, `second_provider::role_on_request`): no yes, no hold.
            crate::remember::role::SET_ROLE => {
                self.context.held_yes.fetch_or(4, Ordering::AcqRel);
            }
            crate::remember::role::END_ROLE => {
                self.context.held_yes.fetch_or(8, Ordering::AcqRel);
            }
            _ if crate::remember::corrects(name, args) => {
                if let Some(id) = args["replaces"].as_u64() {
                    self.context.correction_agreed.store(id, Ordering::Release);
                }
            }
            _ => {}
        }
    }

    /// Whether `name` with `args` is what [`Self::mark_held_yes`] marked: a
    /// `forget_everything`, `forget_my_face`, `set_role` or `end_role`
    /// marked, a correction of exactly the kept id marked, or a `forget` of
    /// exactly the arguments marked.
    pub(crate) fn held_yes_agreed(&self, name: &str, args: &serde_json::Value) -> bool {
        let marked = self.context.held_yes.load(Ordering::Acquire);
        match name {
            crate::remember::FORGET_EVERYTHING => marked & 1 != 0,
            crate::known_faces::FORGET => marked & 2 != 0,
            crate::remember::FORGET => self.context.forget_held.get() == Some(args),
            crate::remember::role::SET_ROLE => marked & 4 != 0,
            crate::remember::role::END_ROLE => marked & 8 != 0,
            _ if crate::remember::corrects(name, args) => {
                let id = self.context.correction_agreed.load(Ordering::Acquire);
                id != 0 && args["replaces"].as_u64() == Some(id)
            }
            _ => false,
        }
    }

    /// Whether [`Self::mark_everything_asked`] was marked for this request.
    pub(crate) fn everything_marked(&self) -> bool {
        self.context.everything.load(Ordering::Acquire)
    }

    /// This request's line is the carried person's seen yes to a carried
    /// line's held keep (`LAMP_CONVERSATION_CARRIED_SAVES`), and `line` is
    /// that carried line's heard words: the `remember` its yes runs is a yes
    /// to the lamp's offer about that line, as a yes to an offer made in
    /// their own scope is (lamp-06c1, 6 Nov, C55: the offer was told as the
    /// room's, so the yes alone kept nothing). Only the second route's held
    /// run marks it, as only it can make a [`crate::second_provider::HeldKeepYes`],
    /// after the yes was found theirs and seen. Once; it goes with the
    /// request.
    pub(crate) fn release_held_keep(&self, line: &str, _yes: &crate::second_provider::HeldKeepYes) {
        let _ = self.context.released_keep.set(line.to_owned());
    }

    /// The carried line's words [`Self::release_held_keep`] marked.
    pub(crate) fn released_keep(&self) -> Option<&str> {
        self.context.released_keep.get().map(String::as_str)
    }

    /// A face was remembered in this line: the face cache it was admitted
    /// from has not answered for it yet ([`FaceCache::face_remembered`]).
    pub fn face_remembered(&self) {
        if let Some(cache) = &self.context.cache {
            cache.face_remembered();
        }
    }

    /// A line admitted as the room's with the camera allowed
    /// ([`RequestScope::looking_later`]): whether its late look is armed is
    /// decided at its end ([`Self::face_at_end`], [`Self::record_keeper`]).
    pub fn may_look_later(&self) -> bool {
        self.context.late.is_some()
    }

    /// [`Self::may_look_later`], armed as of now: the face cache was cold at
    /// the line's start, or has gone cold since.
    pub fn looks_later(&self) -> bool {
        self.context.late.as_ref().is_some_and(LateLook::armed)
    }

    /// Still a late look that may name a keeper: current, not narrowed, and
    /// the cache's privacy generation the one the line was admitted in.
    fn late_open(&self) -> Option<&LateLook> {
        let late = self.context.late.as_ref()?;
        (self.is_current()
            && !self.context.narrowed.load(Ordering::Acquire)
            && late.cache.generation() == late.generation)
            .then_some(late)
    }

    /// The known face the face cache names as of the line's end (`ended`,
    /// when its audio ended; started then, not once its words are back),
    /// waiting until `ended` + [`KEEPER_WAIT`]
    /// at most (#2807). Blocking. Armed only if the cache was cold at the
    /// line's start or went cold by then ([`LateLook::armed`]): on lamp-c0a4
    /// the eyes' known file changed mid-line, after a warm start. `None` for
    /// a line not looking later, one never armed by then, a person's or
    /// narrowed line, a revoked one, a privacy change since admission, a
    /// face held only by its gap, or nobody known by then: a face first
    /// named past that bound is never the keeper, so one walking in while
    /// the lamp answers never takes the keep. The caller still checks who
    /// was seen speaking the line before recording it. Without the eyes'
    /// view ([`Self::face_at_end_seen`]), a line armed only by going cold
    /// during it names nobody, and one begun cold names only a face first
    /// named within [`REFRESH_EVERY`] of its start.
    pub fn face_at_end(&self, ended: Instant) -> Option<String> {
        self.face_at_end_seen(ended, None)
    }

    /// [`Self::face_at_end`], where `in_view(person, started)` says whether
    /// `person`'s face was in view as the line was admitted (`started`):
    /// the eyes' passing id beside their known file, tracked then
    /// (`LAMP_EYES_SPEAKING=on`, [`crate::speaking_faces::SpeakingFaces::known_in_view_since`]).
    /// With the eyes' view, an armed line, whether begun cold or gone cold
    /// during it (the eyes' known file also changes when a known person
    /// walks in), keeps only for a face in view at its start: on lamp-c0a4
    /// A's face was in view, unknown, before the line and named ~2 s into
    /// it, and after a restart A's face is tracked before their first line;
    /// a known person walking in while someone off camera speaks never
    /// takes the keep (El's and reviewer-three's P2s on #3108). `None` for
    /// `in_view` (the eyes' speaking off): a line begun cold keeps only for
    /// a face first named within [`REFRESH_EVERY`] of its start, and one
    /// armed only during it keeps for nobody (the first builder's 06:50 on
    /// #3108: the wrong person's keep is the worse failure).
    pub fn face_at_end_seen(&self, ended: Instant, in_view: Option<InView<'_>>) -> Option<String> {
        let until = ended + KEEPER_WAIT;
        loop {
            let late = self.late_open()?;
            let now = Instant::now();
            let last = now >= until;
            // The last read waits for the cache's lock: a refresh holding
            // it then does not make the line the room's (Eighth's P3).
            let named = late.cache.named_locking(now, last);
            if late.armed()
                && let Some((seen, named_at)) = &named
                && !seen.held
                && let Some(person) = seen.person()
                && now <= until
                && match in_view {
                    // With the eyes' view: in view at the line's start,
                    // whether it began cold or went cold during it.
                    Some(in_view) => in_view(person, late.started),
                    // Without it: begun cold, and named within one refresh
                    // of its start.
                    None => late.cold_at_start && *named_at <= late.started + REFRESH_EVERY,
                }
            {
                return Some(person.to_owned());
            }
            if last {
                return None;
            }
            std::thread::sleep((until - now).min(KEEPER_POLL));
        }
    }

    /// The keeper decided at the line's end: [`Self::face_at_end`], left as
    /// `None` when another face was seen speaking the line. Only the first
    /// record counts; a line not looking later records nothing.
    pub fn record_keeper(&self, keeper: Option<String>) {
        if let Some(late) = self.context.late.as_ref() {
            let _ = late.keeper.set(keeper);
        }
    }

    /// Whose a keep in this line is (#2807): the keeper recorded at the
    /// line's end ([`Self::record_keeper`]), waiting up to `wait` for that
    /// record, but only for a line admitted as the room's whose face cache
    /// was cold at its start or went cold before its end plus
    /// [`KEEPER_WAIT`] ([`RequestScope::looking_later`]): after a voice
    /// restart, or a face just remembered, the first line was admitted
    /// before the eyes named them and its keep went to the room. `None`,
    /// and the keep is the lease's own (the room's), for a person's line, a
    /// line never armed (a warm cache, no cold event through it), one whose
    /// named face the eyes did not see in view as it began, or, without the
    /// eyes' view, one armed only during it or whose face was first named
    /// past [`REFRESH_EVERY`] from its start ([`Self::face_at_end_seen`]), a revoked one, a privacy change since admission, a face held only by
    /// its gap, another face seen speaking the line, nobody known by its end
    /// plus [`KEEPER_WAIT`], or no record by then. A keep or single-item
    /// forget reads this; recall and other calls retain the admitted scope.
    pub fn keeper_within(&self, wait: Duration) -> Option<String> {
        self.context.late.as_ref()?;
        // A carried line's keep is the carried conversation's, never a face
        // named late (`LAMP_CONVERSATION_CARRIED_SAVES`).
        if self.context.carried.get().is_some() && !self.context.narrowed.load(Ordering::Acquire) {
            return None;
        }
        let until = Instant::now() + wait;
        loop {
            let late = self.late_open()?;
            if let Some(keeper) = late.keeper.get() {
                return keeper.clone();
            }
            let left = until.checked_duration_since(Instant::now())?;
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(left.min(KEEPER_POLL));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// #4339: a line carried as a person's conversation reads their scope
    /// held ([`ScopeSnapshot::held`]): their thread, never memory's reads.
    /// A person's own line or a room's line may be carried; one admitted as
    /// someone else's, a narrowed or a revoked line may not, and a narrow
    /// still narrows a carried one.
    #[test]
    fn a_carried_line_reads_their_scope_held_and_still_narrows() {
        let (a, b) = (ScopeSnapshot::of("A"), ScopeSnapshot::of("B"));
        let a_id = a.person().unwrap().to_owned();
        let own = RequestScope::new(key(1), a.clone());
        let lease = own.lease();
        assert_eq!(lease.carried_for(), None, "not carried yet");
        assert!(lease.carry_conversation(&a_id));
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::held_of("A")));
        assert_eq!(lease.carried_for(), Some(a_id.as_str()));
        lease.narrow_to_room();
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()));
        assert_eq!(lease.carried_for(), None, "a narrow ends it");
        // A room's line, in A's conversation going on (06c1: no face named).
        let room = RequestScope::new(key(2), ScopeSnapshot::room());
        assert!(room.lease().carry_conversation(&a_id));
        assert_eq!(room.lease().scope(), Some(&ScopeSnapshot::held_of("A")));
        assert!(
            !room.lease().carry_conversation(b.person().unwrap()),
            "carried once"
        );
        let theirs = RequestScope::new(key(3), b);
        assert!(!theirs.lease().carry_conversation(&a_id), "someone else's");
        assert_eq!(theirs.lease().scope(), Some(&ScopeSnapshot::of("B")));
        let narrowed = RequestScope::new(key(4), a.clone());
        narrowed.lease().narrow_to_room();
        assert!(!narrowed.lease().carry_conversation(&a_id), "never widened");
        assert_eq!(narrowed.lease().scope(), Some(&ScopeSnapshot::room()));
        let revoked = RequestScope::new(key(5), a);
        let lease = revoked.lease();
        assert!(lease.carry_conversation(&a_id));
        revoked.revoke();
        assert!(!lease.carry_conversation(&a_id), "revoked");
        assert_eq!(lease.carried_for(), None, "revoked");
    }
    /// `LAMP_PERSON_SCOPE_ONE_FACE_READS` (#5522): a line A's by the
    /// one-face rule with the switch is read and kept as A's, and needs the
    /// mouth for any forget; a narrow after it (another voice) makes it the
    /// room's, keeps and forgets alike. A carried, held, revoked or
    /// nobody's line takes none. Without it (`take_by_one_face`) no forget
    /// is refused by this, as before.
    /// C37, the memory owner's call A (11 Nov): only the forget by id of
    /// the keep the second route marked as its own, taken back on its own
    /// doubt, is that keep's undo; any other forget, or one with more than
    /// that id, is not. Nothing is marked at first.
    #[test]
    fn only_the_marked_own_keeps_forget_undoes_it() {
        let key = RequestKey {
            worker: lamp_turn_owner::BootId::new([56; 16]).unwrap(),
            session: 1,
            request: 1,
        };
        let scope = RequestScope::new(key, ScopeSnapshot::of("A"));
        let lease = scope.lease();
        let own = serde_json::json!({"source_id": 391});
        assert!(!lease.undoes_own_keep(&own), "nothing marked");
        lease.mark_own_keep_undone(&crate::second_provider::own_keep_undone_for_test(), 391);
        assert!(lease.undoes_own_keep(&own));
        for other in [
            serde_json::json!({"source_id": 390}),
            serde_json::json!({"source_id": 391, "about": "flowers"}),
            serde_json::json!({"about": "flowers"}),
            serde_json::json!({}),
        ] {
            assert!(!lease.undoes_own_keep(&other), "{other}");
        }
    }

    #[test]
    fn a_one_face_line_with_reads_is_read_as_its_persons_and_forgets_need_the_mouth() {
        let key = RequestKey {
            worker: lamp_turn_owner::BootId::new([55; 16]).unwrap(),
            session: 1,
            request: 1,
        };
        let a_id = crate::remember::person_id("A");
        let scope = RequestScope::new(key, ScopeSnapshot::of("A"));
        let lease = scope.lease();
        assert!(!lease.forgets_need_mouth());
        assert!(lease.read_by_one_face());
        assert_eq!(
            lease.scope().unwrap().person(),
            Some(a_id.as_str()),
            "reads: A's"
        );
        assert_eq!(lease.kept_by_one_face(), Some(a_id.clone()), "keeps: A's");
        assert!(lease.forgets_need_mouth(), "no forget on it");
        lease.narrow_to_room();
        assert_eq!(
            lease.scope().unwrap().person(),
            None,
            "narrowed: the room's"
        );
        assert_eq!(lease.kept_by_one_face(), None);
        assert!(
            !lease.forgets_need_mouth(),
            "the room's, as without the rule"
        );
        assert!(!lease.read_by_one_face(), "never widened again");
        let off = RequestScope::new(key, ScopeSnapshot::of("A"));
        assert!(off.lease().take_by_one_face());
        assert!(
            !off.lease().forgets_need_mouth(),
            "the switch off: as before"
        );
        let carried = RequestScope::new(key, ScopeSnapshot::of("A"));
        assert!(carried.lease().carry_conversation(&a_id));
        assert!(!carried.lease().read_by_one_face(), "carried: no reads");
        let held = RequestScope::new(key, ScopeSnapshot::held_of("A"));
        assert!(!held.lease().read_by_one_face(), "held: no reads");
        let room = RequestScope::new(key, ScopeSnapshot::room());
        assert!(!room.lease().read_by_one_face(), "nobody's");
        assert!(room.lease().keep_for_one_face_recorded(&a_id), "named late");
        assert_eq!(
            room.lease().scope().unwrap().person(),
            None,
            "reads as told"
        );
        assert!(room.lease().forgets_need_mouth());
        let revoked = RequestScope::new(key, ScopeSnapshot::of("A"));
        let lease = revoked.lease();
        revoked.revoke();
        assert!(!lease.read_by_one_face(), "revoked");
    }
    /// #8570 (`LAMP_ONE_FACE_FORGETS_ON_YES`): only a line theirs by their
    /// own face alone in view is one their forget or correction is held on
    /// and their yes runs on; a carried, sticky, gap-held or narrowed line,
    /// one not read by one face, and the room's never are.
    #[test]
    fn in_view_by_one_face_is_false_on_carried_sticky_held_and_narrowed_lines() {
        let key = RequestKey {
            worker: lamp_turn_owner::BootId::new([0x86; 16]).unwrap(),
            session: 1,
            request: 1,
        };
        let a_id = crate::remember::person_id("A");
        let lone = RequestScope::new(key, ScopeSnapshot::of("A"));
        assert!(!lone.lease().in_view_by_one_face(), "not read by one face");
        assert!(lone.lease().read_by_one_face());
        assert!(
            lone.lease().in_view_by_one_face(),
            "their face alone in view"
        );
        lone.lease().narrow_to_room();
        assert!(!lone.lease().in_view_by_one_face(), "narrowed");
        let carried = RequestScope::new(key, ScopeSnapshot::of("A"));
        assert!(carried.lease().carry_conversation(&a_id));
        assert!(carried.lease().read_carried());
        assert!(carried.lease().forgets_need_mouth());
        assert!(!carried.lease().in_view_by_one_face(), "carried");
        let sticky = RequestScope::new(key, ScopeSnapshot::sticky_of("A"));
        assert!(sticky.lease().read_by_one_face());
        assert!(sticky.lease().forgets_need_mouth());
        assert!(!sticky.lease().in_view_by_one_face(), "sticky");
        let held = RequestScope::new(key, ScopeSnapshot::held_of("A"));
        assert!(!held.lease().read_by_one_face());
        assert!(!held.lease().in_view_by_one_face(), "held by a gap");
        let room = RequestScope::new(key, ScopeSnapshot::room());
        assert!(room.lease().keep_for_one_face_recorded(&a_id));
        assert!(room.lease().forgets_need_mouth());
        assert!(
            !room.lease().in_view_by_one_face(),
            "the room's, named late"
        );
    }

    /// `LAMP_OWNER_AWAY_KEEP` (#9374): a room's line kept for the owner away
    /// keeps and journals as the owner's, and its reads stay the room's. It
    /// is no one-face line: no yes, rename or reminder read is theirs by it,
    /// a forget on it reaches the owner's only to be refused there, as on a
    /// one-face line, and a correction is refused as a forget is (Seventh's
    /// P2 on #9382). A narrow ends it; a line admitted as someone's, held,
    /// carried, narrowed, revoked or already a face's keep takes none.
    /// deehw's P2 on #9382 (Tests HOLD at 8f8f70036f and 26e87c472f): the
    /// owner-away decision is made beside the turn, after the line's end plus
    /// [`KEEPER_WAIT`], and the keep's own [`ScopeLease::keeper_within`] may
    /// give up first. With `LAMP_OWNER_AWAY_KEEP` on, the keep then still
    /// reads the owner latch once that line's record is in, within
    /// [`OWNER_AWAY_WAIT`]; with no record by then it stays the room's.
    #[test]
    fn an_owner_away_keep_waits_for_the_latch_decided_after_the_keepers_wait() {
        let _desk = crate::at_desk::TEST_DESK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::at_desk::set_on_for_test(true);
        crate::at_desk::set_owner_away_for_test(true);
        let key = |request| RequestKey {
            worker: BootId::new([94; 16]).unwrap(),
            session: 1,
            request,
        };
        let owner = crate::remember::person_id("Owner Away Late");
        let cache = Arc::new(FaceCache::default());
        let late = RequestScope::looking_later(key(937_501), ScopeSnapshot::room(), cache.clone());
        let lease = late.lease();
        let decider = lease.clone();
        let latch = owner.clone();
        let decided = std::thread::spawn(move || {
            // The late look's task, finishing just past the keep's wait.
            std::thread::sleep(KEEPER_WAIT + Duration::from_millis(100));
            assert!(decider.keep_for_owner_away(&latch));
            decider.record_keeper(None);
        });
        assert_eq!(
            lease.keeper_within(KEEPER_WAIT),
            None,
            "the keep's wait gave up"
        );
        assert_eq!(
            lease.keeps_for(crate::remember::REMEMBER),
            Some(owner.clone()),
            "the keep reads the latch decided for its line"
        );
        decided.join().unwrap();
        // No record by the bound: the room's, never a wait past it.
        let silent = RequestScope::looking_later(key(937_502), ScopeSnapshot::room(), cache);
        let started = Instant::now();
        assert_eq!(silent.lease().keeps_for(crate::remember::REMEMBER), None);
        assert!(
            started.elapsed() < OWNER_AWAY_WAIT + Duration::from_millis(200),
            "bounded"
        );
        crate::at_desk::set_owner_away_for_test(false);
        crate::at_desk::set_on_for_test(false);
    }

    #[test]
    fn a_line_kept_for_the_owner_away_keeps_theirs_and_reads_the_rooms() {
        let key = |request| RequestKey {
            worker: BootId::new([93; 16]).unwrap(),
            session: 1,
            request,
        };
        let owner = crate::remember::person_id("Owner Away O");
        let room = RequestScope::new(key(937_401), ScopeSnapshot::room());
        let lease = room.lease();
        assert_eq!(lease.keeps_for(crate::remember::REMEMBER), None);
        assert!(lease.keep_for_owner_away(&owner));
        assert_eq!(lease.kept_for_owner_away(), Some(owner.as_str()));
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()), "reads");
        for (name, reached) in [
            (crate::remember::REMEMBER, Some(owner.clone())),
            (crate::remember::FORGET, Some(owner.clone())),
            (crate::remember::RECALL, None),
            (crate::remember::FORGET_EVERYTHING, None),
        ] {
            assert_eq!(lease.keeps_for(name), reached, "{name}");
        }
        assert_eq!(one_face_record(937_401), Some(owner.clone()), "journal");
        assert_eq!(one_face_line(937_401), Some(owner.clone()));
        assert_eq!(lease.kept_by_one_face(), None, "no one-face line");
        assert!(!lease.by_one_face());
        assert_eq!(lease.reached_by_one_face(crate::remember::REMEMBER), None);
        assert!(!lease.forgets_need_mouth(), "no one-face read");
        assert!(lease.corrections_need_mouth(), "no correction runs");
        lease.narrow_to_room();
        assert_eq!(lease.keeps_for(crate::remember::REMEMBER), None, "narrowed");
        assert_eq!(lease.kept_for_owner_away(), None);
        assert!(
            !lease.corrections_need_mouth(),
            "the room's correction runs"
        );
        assert_eq!(one_face_record(937_401), None, "nor journalled as theirs");
        let a_id = crate::remember::person_id("Owner Away A");
        let own = RequestScope::new(key(937_402), ScopeSnapshot::of("Owner Away A"));
        let held = RequestScope::new(key(937_403), ScopeSnapshot::held_of("Owner Away A"));
        let carried = RequestScope::new(key(937_404), ScopeSnapshot::room());
        assert!(carried.lease().carry_conversation(&owner));
        let narrowed = RequestScope::new(key(937_405), ScopeSnapshot::room());
        narrowed.lease().narrow_to_room();
        let named_late = RequestScope::new(key(937_406), ScopeSnapshot::room());
        assert!(named_late.lease().keep_for_one_face(&a_id));
        let revoked = RequestScope::new(key(937_407), ScopeSnapshot::room());
        let revoked_lease = revoked.lease();
        revoked.revoke();
        for (what, lease) in [
            ("someone's", own.lease()),
            ("held", held.lease()),
            ("carried", carried.lease()),
            ("narrowed", narrowed.lease()),
            ("a face's keep", named_late.lease()),
            ("revoked", revoked_lease),
        ] {
            assert!(!lease.keep_for_owner_away(&owner), "{what}");
            assert_eq!(lease.kept_for_owner_away(), None, "{what}");
        }
        assert_eq!(
            named_late.lease().keeps_for(crate::remember::REMEMBER),
            Some(a_id),
            "the face named late keeps"
        );
    }
    /// `LAMP_PERSON_SCOPE_ONE_FACE` (reviewer-three's P1 on #4584, option
    /// 2): a line A's only by the one-face rule reads the room's, and only
    /// its keep is A's. A narrow after it ends the keep; a revoked line, or
    /// one admitted as nobody's, takes none. A room's line named late keeps
    /// for that face, unless narrowed, carried or admitted as someone's.
    #[test]
    fn a_one_face_line_reads_the_room_and_keeps_only_for_its_person() {
        let a = ScopeSnapshot::of("A");
        let a_id = a.person().unwrap().to_owned();
        let own = RequestScope::new(key(21), a.clone());
        let lease = own.lease();
        assert_eq!(lease.kept_by_one_face(), None);
        assert!(lease.take_by_one_face());
        assert_eq!(
            lease.scope(),
            Some(&ScopeSnapshot::room()),
            "reads: the room's"
        );
        assert_eq!(lease.kept_by_one_face(), Some(a_id.clone()), "keeps: A's");
        for (name, reached) in [
            (crate::remember::REMEMBER, Some(a_id.clone())),
            (crate::remember::FORGET, Some(a_id.clone())),
            (crate::remember::RECALL, None),
            (crate::remember::FORGET_EVERYTHING, None),
        ] {
            assert_eq!(lease.reached_by_one_face(name), reached, "{name}");
        }
        assert!(lease.by_one_face());
        assert_eq!(lease.carried_for(), None);
        assert!(!lease.carry_conversation(&a_id), "never widened after");
        lease.narrow_to_room();
        assert_eq!(lease.kept_by_one_face(), None, "a narrow ends the keep");
        assert_eq!(
            lease.reached_by_one_face(crate::remember::FORGET),
            None,
            "a narrow ends the forget's reach too"
        );
        let room = RequestScope::new(key(22), ScopeSnapshot::room());
        assert!(!room.lease().take_by_one_face(), "nobody's");
        assert_eq!(room.lease().kept_by_one_face(), None);
        assert_eq!(
            room.lease().reached_by_one_face(crate::remember::FORGET),
            None,
            "no known face: the room's only"
        );
        assert!(room.lease().keep_for_one_face(&a_id), "named late");
        assert_eq!(room.lease().scope(), Some(&ScopeSnapshot::room()));
        assert_eq!(room.lease().kept_by_one_face(), Some(a_id.clone()));
        let carried = RequestScope::new(key(23), ScopeSnapshot::room());
        assert!(carried.lease().carry_conversation(&a_id));
        assert!(!carried.lease().keep_for_one_face(&a_id), "carried wins");
        let narrowed = RequestScope::new(key(24), ScopeSnapshot::room());
        narrowed.lease().narrow_to_room();
        assert!(!narrowed.lease().keep_for_one_face(&a_id), "narrowed");
        assert!(
            !own.lease().keep_for_one_face(&a_id),
            "admitted as someone's"
        );
        let revoked = RequestScope::new(key(25), a);
        let lease = revoked.lease();
        assert!(lease.take_by_one_face());
        revoked.revoke();
        assert_eq!(lease.kept_by_one_face(), None, "revoked");
        assert!(!lease.take_by_one_face(), "revoked");
    }
    /// `LAMP_CONVERSATION_CARRIED_SAVES` (#4339): only a carried line may
    /// save, and only into the carried person's scope; not one narrowed,
    /// revoked, never carried, or admitted held only by a face's gap. A
    /// narrow after it ends the save. A carried line's keep never goes to a
    /// face named late.
    #[test]
    fn only_a_carried_line_saves_and_only_as_the_carried_person() {
        let a = ScopeSnapshot::of("A");
        let a_id = a.person().unwrap().to_owned();
        let room = RequestScope::new(key(11), ScopeSnapshot::room());
        let lease = room.lease();
        assert!(!lease.save_carried(), "not carried");
        assert_eq!(lease.saves_carried(), None);
        assert!(lease.carry_conversation(&a_id));
        assert!(lease.save_carried());
        assert_eq!(lease.saves_carried(), Some(a_id.as_str()));
        assert!(lease.scope().unwrap().held(), "still held: no reads");
        lease.narrow_to_room();
        assert_eq!(lease.saves_carried(), None, "narrowed");
        let gap = RequestScope::new(key(12), ScopeSnapshot::held_of("A"));
        assert!(gap.lease().carry_conversation(&a_id));
        assert!(!gap.lease().save_carried(), "admitted held by a gap");
        assert_eq!(gap.lease().saves_carried(), None);
        let revoked = RequestScope::new(key(13), a.clone());
        let lease = revoked.lease();
        assert!(lease.carry_conversation(&a_id));
        revoked.revoke();
        assert!(!lease.save_carried(), "revoked");
        // A room's line looking later, its keeper recorded as B, carried as
        // A's: its keep is A's, never B's.
        let cache = Arc::new(FaceCache::default());
        let late = RequestScope::looking_later(key(14), ScopeSnapshot::room(), cache);
        let lease = late.lease();
        lease.record_keeper(Some(crate::remember::person_id("B")));
        assert!(lease.carry_conversation(&a_id));
        assert!(lease.save_carried());
        assert_eq!(lease.keeper_within(Duration::ZERO), None);
    }
    /// `LAMP_CONVERSATION_CARRIED_MEMORY` (the memory owner's decision of 9
    /// Nov): a line carried in full for A is read and kept as A's, as a lone
    /// known face's is, and needs the mouth for any forget; it is never B's,
    /// whoever else was named late, and a narrow after it makes it the
    /// room's. A line not carried, carried for a keep only, admitted as B's,
    /// held by a gap, narrowed or revoked takes none.
    #[test]
    fn a_carried_line_with_carried_memory_is_read_and_kept_as_its_person_only() {
        let a = ScopeSnapshot::of("A");
        let a_id = a.person().unwrap().to_owned();
        let b = ScopeSnapshot::of("B");
        for (worker, admitted) in [(21, ScopeSnapshot::room()), (22, a.clone())] {
            let scope = RequestScope::new(key(worker), admitted);
            let lease = scope.lease();
            assert!(!lease.read_carried(), "{worker}: not carried yet");
            assert!(!lease.forgets_need_mouth(), "{worker}");
            assert!(lease.carry_conversation(&a_id));
            assert!(lease.scope().unwrap().held(), "{worker}: held, as before");
            assert!(lease.read_carried(), "{worker}");
            assert_eq!(lease.scope(), Some(&a), "{worker}: A's, not held");
            assert!(lease.reads_carried(), "{worker}");
            assert_eq!(lease.kept_by_one_face().as_deref(), Some(a_id.as_str()));
            assert_eq!(
                lease
                    .reached_by_one_face(crate::remember::REMEMBER)
                    .as_deref(),
                Some(a_id.as_str())
            );
            assert!(lease.forgets_need_mouth(), "{worker}: no forget runs");
            assert_eq!(lease.carried_for(), Some(a_id.as_str()), "{worker}");
            assert_eq!(lease.saves_carried(), None, "{worker}: nothing held");
            lease.narrow_to_room();
            assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()), "{worker}");
            assert!(!lease.reads_carried(), "{worker}: narrowed");
            assert_eq!(lease.kept_by_one_face(), None, "{worker}: narrowed");
            assert!(!lease.forgets_need_mouth(), "{worker}: the room's");
        }
        let theirs = RequestScope::new(key(23), b.clone());
        assert!(!theirs.lease().carry_conversation(&a_id));
        assert!(!theirs.lease().read_carried(), "B's line is never A's");
        assert_eq!(theirs.lease().scope(), Some(&b));
        let keep_only = RequestScope::new(key(24), ScopeSnapshot::room());
        assert!(keep_only.lease().carry_keep_only(&a_id));
        assert!(!keep_only.lease().read_carried(), "keep only: no reads");
        assert!(keep_only.lease().scope().unwrap().held());
        let gap = RequestScope::new(key(25), ScopeSnapshot::held_of("A"));
        assert!(gap.lease().carry_conversation(&a_id));
        assert!(!gap.lease().read_carried(), "admitted held by a gap");
        let narrowed = RequestScope::new(key(26), a.clone());
        assert!(narrowed.lease().carry_conversation(&a_id));
        narrowed.lease().narrow_to_room();
        assert!(!narrowed.lease().read_carried(), "never widened");
        let revoked = RequestScope::new(key(27), a);
        let lease = revoked.lease();
        assert!(lease.carry_conversation(&a_id));
        revoked.revoke();
        assert!(!lease.read_carried(), "revoked");
        // A room's line looking later, its keeper recorded as B, carried as
        // A's: read and kept as A's, never B's.
        let cache = Arc::new(FaceCache::default());
        let late = RequestScope::looking_later(key(28), ScopeSnapshot::room(), cache);
        let lease = late.lease();
        lease.record_keeper(Some(crate::remember::person_id("B")));
        assert!(lease.carry_conversation(&a_id));
        assert!(lease.read_carried());
        assert_eq!(lease.keeper_within(Duration::ZERO), None);
        assert_eq!(
            lease.scope().and_then(ScopeSnapshot::person),
            Some(a_id.as_str())
        );
        assert_eq!(lease.kept_by_one_face().as_deref(), Some(a_id.as_str()));
    }
    /// S1, lamp-06c1, 10 Nov rerun (requests 83 to 85): a 0-word line that
    /// cut a line A's face was seen saying, carried for A's conversation,
    /// answers those words in A's scope, not held: no keep waits for a yes
    /// and a correction runs, as on the line A said them in. Carried with
    /// reads too, it drops the one-face refusals. A line carried for a keep
    /// only, for B, held by a gap, narrowed, revoked or not carried takes
    /// none, and a narrow after it makes it the room's.
    #[test]
    fn a_held_line_answering_words_seen_said_is_answered_in_their_scope() {
        let a = ScopeSnapshot::of("A");
        let a_id = a.person().unwrap().to_owned();
        for (worker, reads) in [(31, false), (32, true)] {
            let scope = RequestScope::new(key(worker), a.clone());
            let lease = scope.lease();
            assert!(!lease.answer_words_seen(&a_id), "{worker}: not carried");
            assert!(lease.carry_conversation(&a_id));
            assert!(lease.save_carried());
            if reads {
                assert!(lease.read_carried());
                assert!(lease.forgets_need_mouth());
            }
            assert!(lease.answer_words_seen(&a_id), "{worker}");
            assert_eq!(lease.scope(), Some(&a), "{worker}: A's, not held");
            assert!(!lease.forgets_need_mouth(), "{worker}: a correction runs");
            assert_eq!(lease.saves_carried(), None, "{worker}: kept at once");
            assert!(!lease.reads_carried(), "{worker}: journalled");
            assert_eq!(lease.carried_for(), None, "{worker}: a seen line's");
            assert_eq!(lease.kept_by_one_face(), None, "{worker}");
            assert!(!lease.read_carried(), "{worker}: never carried again");
            lease.narrow_to_room();
            assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()), "{worker}");
        }
        let b_id = ScopeSnapshot::of("B").person().unwrap().to_owned();
        let other = RequestScope::new(key(33), ScopeSnapshot::room());
        assert!(other.lease().carry_conversation(&b_id));
        assert!(!other.lease().answer_words_seen(&a_id), "carried for B");
        assert!(other.lease().scope().unwrap().held());
        let keep_only = RequestScope::new(key(34), ScopeSnapshot::room());
        assert!(keep_only.lease().carry_keep_only(&a_id));
        assert!(!keep_only.lease().answer_words_seen(&a_id), "keep only");
        let gap = RequestScope::new(key(35), ScopeSnapshot::held_of("A"));
        assert!(gap.lease().carry_conversation(&a_id));
        assert!(!gap.lease().answer_words_seen(&a_id), "held by a gap");
        let narrowed = RequestScope::new(key(36), a.clone());
        assert!(narrowed.lease().carry_conversation(&a_id));
        narrowed.lease().narrow_to_room();
        assert!(!narrowed.lease().answer_words_seen(&a_id), "narrowed");
        let revoked = RequestScope::new(key(37), a);
        let lease = revoked.lease();
        assert!(lease.carry_conversation(&a_id));
        revoked.revoke();
        assert!(!lease.answer_words_seen(&a_id), "revoked");
    }

    /// A line seen spoken is marked with whose face said it, and a narrow
    /// takes the mark off.
    #[test]
    fn a_line_seen_spoken_is_marked_until_a_narrow() {
        let request = 9_101;
        mark_seen_line(request, Some("p-a"));
        assert_eq!(seen_line(request).as_deref(), Some("p-a"));
        assert_eq!(seen_line(request + 1), None);
        let scope = RequestScope::new(
            RequestKey {
                worker: BootId::new([38; 16]).unwrap(),
                session: 1,
                request,
            },
            ScopeSnapshot::of("A"),
        );
        scope.lease().narrow_to_room();
        assert_eq!(seen_line(request), None, "a narrow takes it off");
        // Read as carried: said, not seen; a narrow takes it off too.
        mark_said_line(request, Some(("p-a", SaidAs::ReadCarried)));
        assert_eq!(
            said_line(request),
            Some(("p-a".to_owned(), SaidAs::ReadCarried))
        );
        assert_eq!(seen_line(request), None, "read, not seen");
        scope.lease().narrow_to_room();
        assert_eq!(said_line(request), None, "a narrow takes it off");
    }

    fn key(worker: u8) -> RequestKey {
        RequestKey {
            worker: BootId::new([worker; 16]).unwrap(),
            session: 1,
            request: 7,
        }
    }
    fn cached(cache: &FaceCache, name: &str, until: Instant) {
        cached_named(cache, name, until, Instant::now());
    }
    /// [`cached`], first named at `named_at`: a line's keeper without the
    /// eyes' view must be named within [`REFRESH_EVERY`] of the line's start,
    /// so a test naming one "at the start" takes that start from the line
    /// ([`line_start`]), not the real clock a loaded runner may stall past.
    fn cached_named(cache: &FaceCache, name: &str, until: Instant, named_at: Instant) {
        *cache.face.lock().unwrap() = Some(CachedFace {
            generation: cache.generation.load(Ordering::Acquire),
            scope: ScopeSnapshot {
                person: Some(Arc::from(crate::remember::person_id(name))),
                held: false,
                sticky: false,
                eyes_held: false,
            },
            valid_until: until,
            seen_until: until,
            named_at,
        });
    }
    /// When `lease`'s line began, as the line itself took it
    /// ([`RequestScope::looking_later`]).
    fn line_start(lease: &ScopeLease) -> Instant {
        lease
            .context
            .late
            .as_ref()
            .expect("a line looking later")
            .started
    }
    /// The face a refresh just named was first named at `at`, the line's
    /// start ([`line_start`]): the same naming however long the runner
    /// stalled before the refresh ran.
    fn first_named_at(cache: &FaceCache, at: Instant) {
        cache
            .face
            .lock()
            .unwrap()
            .as_mut()
            .expect("a face cached")
            .named_at = at;
    }
    #[test]
    fn cache_uses_latest_face_never_sticky_session_owner_and_expires() {
        let now = Instant::now();
        let cache = FaceCache::default();
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
        cached(&cache, "A", now + Duration::from_secs(1));
        let first = cache.snapshot(now);
        cached(&cache, "B", now + Duration::from_secs(1));
        assert_eq!(
            first.person(),
            Some(crate::remember::person_id("A").as_str())
        );
        assert_eq!(
            cache.snapshot(now).person(),
            Some(crate::remember::person_id("B").as_str())
        );
        assert_eq!(
            cache.snapshot(now + Duration::from_secs(1)),
            ScopeSnapshot::room()
        );
        cache.invalidate();
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
    }
    #[test]
    fn refreshed_observation_is_hashed_off_path_and_uses_its_original_expiry() {
        let path = std::env::temp_dir().join(format!("memory-scope-face-{}", std::process::id()));
        std::fs::write(&path, "  Example Name\n").unwrap();
        let cache = FaceCache::default();
        let token = cache.begin_refresh();
        let observation = FaceObservation::read(&path).unwrap();
        let until = observation.valid_until();
        assert!(cache.replace(token, Some(observation)));
        assert_eq!(
            cache.snapshot(Instant::now()).person(),
            Some(crate::remember::person_id("Example Name").as_str())
        );
        assert_eq!(cache.snapshot(until), ScopeSnapshot::room());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn contention_is_unknown_instead_of_waiting_or_reusing_an_old_person() {
        let cache = FaceCache::default();
        let now = Instant::now();
        cached(&cache, "A", now + Duration::from_secs(1));
        let held = cache.face.lock().unwrap();
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
        drop(held);
        assert!(cache.snapshot(now).person().is_some());
    }
    /// #9372: a refresh that passed its generation checks and then meets a
    /// privacy change before it feeds the desk never puts the person from
    /// before the change back at the desk.
    #[test]
    fn a_refresh_racing_a_privacy_change_leaves_nobody_at_the_desk() {
        let _desk = crate::at_desk::TEST_DESK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::at_desk::set_on_for_test(true);
        crate::at_desk::forget();
        let cache = FaceCache::default();
        let path =
            std::env::temp_dir().join(format!("memory-scope-desk-race-{}", std::process::id()));
        std::fs::write(&path, "A").unwrap();
        let old = cache.begin_refresh();
        BEFORE_DESK_SAW.set(Some(|cache: &FaceCache| cache.invalidate()));
        assert!(!cache.replace_seen(old, FaceObservation::read(&path), Some(1)));
        std::fs::remove_file(path).unwrap();
        let at_desk = crate::at_desk::now();
        crate::at_desk::set_on_for_test(false);
        assert_eq!(at_desk, crate::at_desk::AtDesk::Nobody);
    }

    /// #9372's done-when: with the owner held at the desk and a guest's face
    /// in view, a line is never the owner's. An unknown guest's is the room's
    /// (the gap hold needs no face in view); a known guest named is their own.
    #[test]
    fn a_guest_in_view_with_the_owner_held_at_the_desk_is_never_the_owners() {
        let _desk = crate::at_desk::TEST_DESK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::at_desk::set_on_for_test(true);
        crate::at_desk::forget();
        crate::known_faces::owner_for_test(Some(Some("Example Owner".into())));
        let owner = crate::known_faces::memory_person("Example Owner");
        let cache = FaceCache::holding_gaps(Some(GAP));
        let until = seen(&cache, "Example Owner", Some(1));
        talked_with(&cache, "Example Owner", until);
        // The owner looks away; an unknown guest is in view.
        lost(&cache, Some(1));
        let unknown_guest = (crate::at_desk::now(), whose(&cache, Instant::now()));
        // A known guest is named, the owner still held at the desk.
        seen(&cache, "Example Guest", Some(1));
        let known_guest = (crate::at_desk::now(), whose(&cache, Instant::now()));
        crate::known_faces::owner_for_test(None);
        crate::at_desk::set_on_for_test(false);
        assert_eq!(
            unknown_guest,
            (crate::at_desk::AtDesk::Owner(owner.clone()), None)
        );
        assert_eq!(
            known_guest,
            (
                crate::at_desk::AtDesk::Owner(owner),
                Some(crate::remember::person_id("Example Guest"))
            )
        );
    }

    #[test]
    fn invalidation_never_waits_for_a_refresh_lock_and_retires_inflight_reads() {
        let cache = FaceCache::default();
        let now = Instant::now();
        cached(&cache, "A", now + Duration::from_secs(1));
        let old = cache.begin_refresh();
        let locked = cache.face.lock().unwrap();
        cache.invalidate();
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
        drop(locked);
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
        // A stale missing-file result must not clear a newer observation.
        cached(&cache, "B", now + Duration::from_secs(1));
        assert!(!cache.replace(old, None));
        assert_eq!(
            cache.snapshot(now).person(),
            Some(crate::remember::person_id("B").as_str())
        );
        let path =
            std::env::temp_dir().join(format!("memory-scope-stale-read-{}", std::process::id()));
        std::fs::write(&path, "A").unwrap();
        let old = cache.begin_refresh();
        let observation = FaceObservation::read(&path).unwrap();
        cache.invalidate();
        assert!(!cache.replace(old, Some(observation)));
        assert_eq!(cache.snapshot(Instant::now()), ScopeSnapshot::room());
        let new = cache.begin_refresh();
        assert!(cache.replace(new, FaceObservation::read(&path)));
        assert!(cache.snapshot(Instant::now()).person().is_some());
        std::fs::remove_file(path).unwrap();
        cache.generation.store(u64::MAX, Ordering::Release);
        cache.invalidate();
        assert!(!cache.replace(cache.begin_refresh(), None));
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
    }

    /// A line found to be someone else's narrows every lease of it to the
    /// room, those already handed out too, and nothing widens it again; a
    /// revoked one stays revoked.
    #[test]
    fn a_narrowed_lease_reads_the_room_at_every_later_boundary() {
        let person = ScopeSnapshot {
            person: Some(Arc::from("p-0123456789abcdef")),
            held: false,
            sticky: false,
            eyes_held: false,
        };
        let owner = RequestScope::new(key(1), person.clone());
        let handed = owner.lease();
        assert_eq!(handed.scope(), Some(&person));
        owner.lease().narrow_to_room();
        assert_eq!(handed.scope(), Some(&ScopeSnapshot::room()));
        assert_eq!(owner.lease().scope(), Some(&ScopeSnapshot::room()));
        handed.narrow_to_room();
        assert_eq!(handed.scope(), Some(&ScopeSnapshot::room()));
        drop(owner);
        assert!(handed.scope().is_none());
    }

    /// lamp-3e83 (reviewer-three's P2 on #4090): a narrowed line named for
    /// its reply gives its admitted person's name only through
    /// `named_for_reply`; its scope is the room's at every boundary, and a
    /// revoked lease names no one. Not narrowed, or not named: no name.
    #[test]
    fn a_narrowed_line_named_for_its_reply_still_reads_the_room() {
        let person = ScopeSnapshot {
            person: Some(Arc::from("p-0123456789abcdef")),
            held: false,
            sticky: false,
            eyes_held: false,
        };
        let owner = RequestScope::new(key(1), person.clone());
        let lease = owner.lease();
        lease.name_for_reply();
        assert_eq!(lease.named_for_reply(), None, "not narrowed");
        assert_eq!(lease.scope(), Some(&person));
        lease.narrow_to_room();
        assert_eq!(lease.named_for_reply(), Some("p-0123456789abcdef"));
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()));
        let other = RequestScope::new(key(2), person.clone());
        other.lease().narrow_to_room();
        assert_eq!(other.lease().named_for_reply(), None, "not named");
        drop(owner);
        assert_eq!(lease.named_for_reply(), None, "revoked");
        assert!(lease.scope().is_none());
    }

    /// `LAMP_SECOND_NAME_ONE_FACE` (5 Nov): a narrowed line named by the
    /// one-face count is named through `named_by_one_face_for_reply` as well
    /// as `named_for_reply`; one named only by the mouth rule
    /// (`name_for_reply`) is not. Its scope stays the room's, a later narrow
    /// takes it back, and a revoked lease names no one.
    #[test]
    fn a_line_named_by_the_one_face_count_is_told_apart_from_the_mouth_rule() {
        let person = ScopeSnapshot {
            person: Some(Arc::from("p-0123456789abcdef")),
            held: false,
            sticky: false,
            eyes_held: false,
        };
        let owner = RequestScope::new(key(1), person.clone());
        let lease = owner.lease();
        lease.narrow_to_room();
        lease.name_for_reply();
        assert_eq!(
            lease.named_by_one_face_for_reply(),
            None,
            "the mouth rule only"
        );
        let other = RequestScope::new(key(2), person.clone());
        let by_count = other.lease();
        by_count.name_for_reply_by_one_face();
        assert_eq!(by_count.named_by_one_face_for_reply(), None, "not narrowed");
        // Taken after the narrow, as the judgement takes it.
        by_count.narrow_to_room();
        by_count.name_for_reply_by_one_face();
        assert_eq!(
            by_count.named_by_one_face_for_reply(),
            Some("p-0123456789abcdef")
        );
        assert_eq!(by_count.named_for_reply(), Some("p-0123456789abcdef"));
        assert_eq!(by_count.scope(), Some(&ScopeSnapshot::room()));
        // Any later narrow (another voice heard as it was judged) takes the
        // name back, as it does the hits fallback.
        by_count.narrow_to_room();
        assert_eq!(by_count.named_by_one_face_for_reply(), None, "undone");
        assert_eq!(by_count.named_for_reply(), None, "undone");
        by_count.name_for_reply_by_one_face();
        drop(other);
        assert_eq!(by_count.named_by_one_face_for_reply(), None, "revoked");
    }

    #[test]
    fn owner_drop_revokes_every_task_lease_without_revoking_a_new_request() {
        let owner = RequestScope::new(key(1), ScopeSnapshot::room());
        let first = owner.lease();
        let task = first.clone();
        assert!(task.scope().is_some_and(|scope| scope.person().is_none()));
        assert_eq!(task.key(), key(1));
        drop(owner);
        assert!(!first.is_current());
        assert!(task.scope().is_none());
        let next = RequestScope::new(key(2), ScopeSnapshot::room());
        assert!(next.lease().is_current());
        assert_ne!(task.key(), next.lease().key());
        next.revoke();
        assert!(next.lease().scope().is_none());
    }
    #[test]
    fn revocation_after_borrow_requires_a_fresh_boundary_check() {
        let owner = RequestScope::new(key(1), ScopeSnapshot::room());
        let task = owner.lease();
        let snapshot = task.scope().unwrap();
        owner.revoke();
        assert_eq!(snapshot.person(), None);
        assert!(!task.is_current());
        assert!(task.scope().is_none());
    }

    /// The known face as the eyes' file gives it, and its last fresh moment.
    fn seen(cache: &FaceCache, name: &str, faces_in_view: Option<usize>) -> Instant {
        // One file a call: the tests run at once.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "memory-scope-gap-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, name).unwrap();
        let observation = FaceObservation::read(&path).unwrap();
        let until = observation.valid_until();
        assert!(cache.replace_seen(cache.begin_refresh(), Some(observation), faces_in_view));
        std::fs::remove_file(path).unwrap();
        until
    }

    fn lost(cache: &FaceCache, faces_in_view: Option<usize>) {
        assert!(cache.replace_seen(cache.begin_refresh(), None, faces_in_view));
    }

    /// Whose a request admitted at `at` is, as the voice's memory calls read
    /// it (`ScopeLease::scope`, which `remember::run_scoped` sends with).
    fn whose(cache: &FaceCache, at: Instant) -> Option<String> {
        RequestScope::new(key(1), cache.snapshot(at))
            .lease()
            .scope()
            .and_then(ScopeSnapshot::person)
            .map(str::to_owned)
    }

    /// The lamp answered `name` at `at`.
    fn talked_with(cache: &FaceCache, name: &str, at: Instant) {
        let scope = ScopeSnapshot {
            person: Some(Arc::from(crate::remember::person_id(name))),
            held: false,
            sticky: false,
            eyes_held: false,
        };
        cache.answered(&scope, at);
    }

    /// #2176 row 5b, lamp-4ace's 12:13 case: someone known, mid-conversation,
    /// lost for a moment with no face in view, then the same line goes on.
    /// Their memory scope holds through the gap, up to `GAP` past their last
    /// fresh sighting and never renewed by holding; the room's after it.
    #[test]
    fn a_known_face_lost_with_no_face_in_view_keeps_its_scope_through_the_gap() {
        let cache = FaceCache::holding_gaps(Some(GAP));
        let known = Some(crate::remember::person_id("Example Name"));
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Example Name", until);
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, until + Duration::from_secs(4)), known);
        // Held again: still measured from the last sighting.
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, until + GAP - Duration::from_millis(1)), known);
        assert_eq!(whose(&cache, until + GAP), None);
        // Seen again: theirs, fresh.
        let until = seen(&cache, "Example Name", Some(1));
        assert_eq!(whose(&cache, until - Duration::from_millis(1)), known);
    }

    /// The first builder on #1722 (21 Oct 14:1x): lamp-c0a4's timeline,
    /// replayed. The known person is answered and looks away as the answer
    /// ends; the eyes' known file, last renewed then, stays fresh up to 4 s
    /// and then goes, with no face in view; the next line, from out of the
    /// picture, is decided 4 to 6 s after the answer. It is held, so it is
    /// told only ([`ScopeSnapshot::held`]); off, it is the room's.
    #[test]
    fn lamp_c0a4s_timeline_a_line_decided_4_to_6_s_after_the_answer_is_held() {
        let known = Some(crate::remember::person_id("Example Name"));
        for gap in [Some(GAP), None] {
            let cache = FaceCache::holding_gaps(gap);
            let until = seen(&cache, "Example Name", Some(1));
            let answer_ends = until - crate::known_faces::FRESH;
            talked_with(&cache, "Example Name", answer_ends);
            lost(&cache, Some(0));
            for decided in [4, 5, 6] {
                let at = answer_ends + Duration::from_secs(decided);
                let scope = cache.snapshot(at);
                if gap.is_some() {
                    assert!(scope.held(), "{decided} s");
                    assert_eq!(whose(&cache, at), known, "{decided} s");
                } else {
                    assert!(!scope.held());
                    assert_eq!(whose(&cache, at), None, "off: {decided} s");
                }
            }
            // The journal's account of it: ms and counts, never a name.
            let told = cache.gap_told(answer_ends + Duration::from_secs(5));
            match gap {
                Some(_) => {
                    let told = told.unwrap();
                    let ended = Duration::from_secs(5) - crate::known_faces::FRESH;
                    let held = format!("known face held, its sighting ends {}", ended.as_millis());
                    assert!(told.starts_with(&held), "{told}");
                    assert!(told.ends_with("ms ago, faces in view 0"), "{told}");
                    assert!(
                        told.contains("last answer to someone known 5000 ms ago"),
                        "{told}"
                    );
                    assert!(!told.contains("Example"), "{told}");
                }
                None => assert_eq!(told, None),
            }
        }
    }

    /// The first builder on #1722 (21 Oct): on lamp-c0a4 a person who
    /// turned away and asked again took 8 to 9 s from the end of the lamp's
    /// answer, and the turn-away's sound came first as a request of no words.
    /// That request, about 1.5 s after the answer, is admitted held but ends
    /// unanswered, so it marks no one: the gap neither starts again nor ends
    /// with it. The question admitted 9 s after the answer's end is still
    /// held and theirs; off, the room's; 12 s on, the room's.
    #[test]
    fn lamp_c0a4s_question_9_s_after_the_answer_is_held_past_a_sound_of_no_words() {
        let known = Some(crate::remember::person_id("Example Name"));
        for gap in [Some(GAP), None] {
            let cache = FaceCache::holding_gaps(gap);
            let until = seen(&cache, "Example Name", Some(1));
            let answer_ends = until - crate::known_faces::FRESH;
            talked_with(&cache, "Example Name", answer_ends);
            lost(&cache, Some(0));
            // The sound with no words: admitted, never answered.
            let sound = answer_ends + Duration::from_millis(1_500);
            assert_eq!(cache.snapshot(sound).held(), gap.is_some());
            // The eyes go on looking, and still see no face.
            lost(&cache, Some(0));
            let question = answer_ends + Duration::from_secs(9);
            let scope = cache.snapshot(question);
            if gap.is_some() {
                assert!(scope.held(), "9 s after the answer's end");
                assert_eq!(whose(&cache, question), known);
                let past = answer_ends + Duration::from_secs(12);
                assert_eq!(whose(&cache, past - Duration::from_millis(1)), known);
                assert!(!cache.snapshot(past).held());
                assert_eq!(whose(&cache, past), None, "12 s on");
            } else {
                assert!(!scope.held());
                assert_eq!(whose(&cache, question), None, "off");
            }
        }
    }

    /// Any face in view may be someone else's, and not knowing is not
    /// knowing that nobody is there: then nothing is held. Off, nothing is.
    /// A different known face is theirs at once, and a privacy change
    /// revokes a held face as it does a fresh one.
    #[test]
    fn a_face_in_view_or_no_look_or_the_switch_off_holds_nothing() {
        for (gap, in_view) in [(Some(GAP), Some(1)), (Some(GAP), None), (None, Some(0))] {
            let cache = FaceCache::holding_gaps(gap);
            let until = seen(&cache, "Example Name", Some(1));
            talked_with(&cache, "Example Name", until);
            lost(&cache, in_view);
            assert_eq!(whose(&cache, until), None, "{gap:?} {in_view:?}");
        }
        let cache = FaceCache::holding_gaps(Some(GAP));
        seen(&cache, "Example Name", Some(1));
        let other = seen(&cache, "Another Name", Some(1));
        assert_eq!(
            whose(&cache, other - Duration::from_millis(1)),
            Some(crate::remember::person_id("Another Name"))
        );
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Example Name", until);
        lost(&cache, Some(0));
        cache.invalidate();
        assert_eq!(whose(&cache, until + Duration::from_secs(1)), None);
        // Nor does a hold after the change bring back a face from before it.
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Example Name", until);
        cache.invalidate();
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, until + Duration::from_secs(1)), None);
    }

    /// The reviewer's P2 on #2265: someone known who gets up and goes, and
    /// someone else out of the picture speaking 5 s later. The gap is held
    /// only for someone the lamp answered within it: never answered, answered
    /// long ago, or answered as someone else, that line is the room's; and a
    /// hold ends the gap past the lamp's last answer to them, if that comes
    /// first.
    #[test]
    fn a_gap_is_held_only_for_someone_the_lamp_was_just_talking_with() {
        let known = Some(crate::remember::person_id("Example Name"));
        let five_on = |until: Instant| until + Duration::from_secs(5);
        let cache = FaceCache::holding_gaps(Some(GAP));
        let until = seen(&cache, "Example Name", Some(1));
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, five_on(until)), None, "never answered");
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Example Name", until - Duration::from_secs(20));
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, five_on(until)), None, "answered long ago");
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Another Name", until);
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, five_on(until)), None, "answered someone else");
        // Answered 10 s before the last sighting: held 2 s past it, not 12.
        let until = seen(&cache, "Example Name", Some(1));
        talked_with(&cache, "Example Name", until - Duration::from_secs(10));
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, until + Duration::from_secs(1)), known);
        assert_eq!(whose(&cache, until + Duration::from_secs(2)), None);
    }

    /// #2807: right after a voice restart, a remembered face's first line
    /// was admitted before the eyes' first answer, as the room's. Its keep
    /// looks again: the known face named by then, or within the wait, is
    /// the keeper. Its reads stay the room's.
    #[test]
    fn a_keep_in_a_line_admitted_before_the_eyes_answered_goes_to_their_face() {
        let cache = Arc::new(FaceCache::default());
        let owner =
            RequestScope::looking_later(key(1), cache.snapshot(Instant::now()), cache.clone());
        let lease = owner.lease();
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()));
        cached_named(
            &cache,
            "Ann",
            Instant::now() + Duration::from_secs(3),
            line_start(&lease),
        );
        ended(&lease);
        let ann = crate::remember::person_id("Ann");
        assert_eq!(lease.keeper_within(Duration::ZERO), Some(ann.clone()));
        assert_eq!(
            lease.scope(),
            Some(&ScopeSnapshot::room()),
            "reads stay the room's"
        );

        // The eyes answer during the wait.
        let cache = Arc::new(FaceCache::default());
        let owner = RequestScope::looking_later(key(2), ScopeSnapshot::room(), cache.clone());
        let lease = owner.lease();
        let later = {
            let cache = cache.clone();
            let start = line_start(&lease);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                // Named 60 ms in, within one refresh of the start, however
                // late a loaded runner gets here.
                cached_named(
                    &cache,
                    "Ann",
                    Instant::now() + Duration::from_secs(3),
                    start + Duration::from_millis(60),
                );
            })
        };
        ended(&lease);
        assert_eq!(lease.keeper_within(KEEPER_WAIT), Some(ann));
        later.join().unwrap();
    }

    /// The line's end, as the second voice decides it: the known face named
    /// by then plus [`KEEPER_WAIT`], recorded for the keep.
    fn ended(lease: &ScopeLease) {
        lease.record_keeper(lease.face_at_end(Instant::now()));
    }

    /// Eighth's P2 on #3108: the keeper is decided as of the line's end, not
    /// at the keep. A known face first named past the line's end plus
    /// [`KEEPER_WAIT`] (walking in while the lamp answers) never takes it.
    #[test]
    fn a_face_first_named_after_the_lines_end_and_the_wait_is_not_the_keeper() {
        // Nobody by the line's end and the wait; the face comes at the keep.
        let cache = Arc::new(FaceCache::default());
        let owner = RequestScope::looking_later(key(1), ScopeSnapshot::room(), cache.clone());
        let lease = owner.lease();
        let started = Instant::now();
        ended(&lease);
        assert!(started.elapsed() >= KEEPER_WAIT, "waited the bound");
        assert!(
            started.elapsed() < KEEPER_WAIT + Duration::from_millis(300),
            "bounded"
        );
        cached(&cache, "Ann", Instant::now() + Duration::from_secs(3));
        assert_eq!(lease.keeper_within(KEEPER_WAIT), None);

        // Decided late: a face cached now, past a line that ended earlier
        // than the bound, is not taken as the line's.
        let cache = Arc::new(FaceCache::default());
        let owner = RequestScope::looking_later(key(2), ScopeSnapshot::room(), cache.clone());
        let lease = owner.lease();
        cached(&cache, "Ann", Instant::now() + Duration::from_secs(3));
        let line_end = Instant::now() - KEEPER_WAIT - Duration::from_millis(100);
        assert_eq!(lease.face_at_end(line_end), None);

        // Recorded once: a later record does not replace the line's keeper.
        lease.record_keeper(None);
        lease.record_keeper(Some(crate::remember::person_id("Ann")));
        assert_eq!(lease.keeper_within(Duration::ZERO), None);
    }

    /// Nobody known by the end of the wait, a line narrowed to the room, a
    /// privacy change since admission, a revoked line, a face held only by
    /// its gap, a person's line or a plain room lease: no keeper, and the
    /// keep is the lease's own.
    #[test]
    fn a_keep_looks_again_only_for_a_room_line_admitted_with_nobody_known_yet() {
        let started = Instant::now();
        let cache = Arc::new(FaceCache::default());
        let nobody = RequestScope::looking_later(key(1), ScopeSnapshot::room(), cache.clone());
        assert_eq!(
            nobody.lease().keeper_within(Duration::from_millis(120)),
            None
        );
        assert!(started.elapsed() < Duration::from_millis(600), "bounded");

        let narrowed = RequestScope::looking_later(key(2), ScopeSnapshot::room(), cache.clone());
        narrowed.lease().narrow_to_room();
        let changed = RequestScope::looking_later(key(3), ScopeSnapshot::room(), cache.clone());
        let revoked = RequestScope::looking_later(key(4), ScopeSnapshot::room(), cache.clone());
        revoked.revoke();
        let held = RequestScope::looking_later(
            key(5),
            ScopeSnapshot {
                person: Some(Arc::from("p-0123456789abcdef")),
                held: true,
                sticky: false,
                eyes_held: false,
            },
            cache.clone(),
        );
        let theirs = RequestScope::looking_later(key(6), ScopeSnapshot::of("Bob"), cache.clone());
        let plain = RequestScope::new(key(7), ScopeSnapshot::room());
        cached_named(
            &cache,
            "Ann",
            Instant::now() + Duration::from_secs(3),
            line_start(&changed.lease()),
        );
        for (what, owner) in [
            ("narrowed", &narrowed),
            ("revoked", &revoked),
            ("held", &held),
            ("a person's", &theirs),
            ("plain", &plain),
        ] {
            ended(&owner.lease());
            assert_eq!(owner.lease().keeper_within(Duration::ZERO), None, "{what}");
        }
        ended(&changed.lease());
        assert!(changed.lease().keeper_within(Duration::ZERO).is_some());
        // A privacy change since admission: never, whatever is cached after.
        cache.invalidate();
        cached(&cache, "Ann", Instant::now() + Duration::from_secs(3));
        assert_eq!(changed.lease().keeper_within(Duration::ZERO), None);
        let after = RequestScope::looking_later(key(9), ScopeSnapshot::room(), cache.clone());
        ended(&after.lease());
        assert!(after.lease().keeper_within(Duration::ZERO).is_some());

        // A face held only by its gap names no keeper either.
        let cache = Arc::new(FaceCache::default());
        let line = RequestScope::looking_later(key(8), ScopeSnapshot::room(), cache.clone());
        *cache.face.lock().unwrap() = Some(CachedFace {
            generation: cache.generation(),
            scope: ScopeSnapshot {
                person: Some(Arc::from("p-0123456789abcdef")),
                held: true,
                sticky: false,
                eyes_held: false,
            },
            valid_until: Instant::now() + Duration::from_secs(3),
            seen_until: Instant::now(),
            named_at: Instant::now(),
        });
        ended(&line.lease());
        assert_eq!(line.lease().keeper_within(Duration::ZERO), None);
    }

    /// A fresh observation of `name`, read as the refresh reads the eyes'
    /// known file.
    fn observation(name: &str) -> FaceObservation {
        let path = std::env::temp_dir().join(format!(
            "observation-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&path, name).unwrap();
        let observation = FaceObservation::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        observation
    }

    /// El's P2 on #3108 and the #2807 run on lamp-c0a4: a late look is armed
    /// only for a line begun while the face cache is cold: within
    /// [`COLD_FOR`] of its going cold (start, a privacy change, a face
    /// remembered, a change in the eyes' known file), with no face named by
    /// a refresh begun since. A refresh naming nobody inside the window does
    /// not end it; one naming a face does; past the window a cache that
    /// named nobody arms none, so a known face first cached during a line
    /// someone off camera said never takes its keep.
    #[test]
    fn a_late_look_is_armed_only_while_the_cache_is_cold() {
        let armed = |cache: &Arc<FaceCache>, request: u8| {
            RequestScope::looking_later(key(request), ScopeSnapshot::room(), cache.clone())
                .lease()
                .looks_later()
        };
        let long_ago = || {
            Instant::now()
                .checked_sub(COLD_FOR + Duration::from_secs(1))
                .unwrap()
        };
        let cache = Arc::new(FaceCache::default());
        assert!(armed(&cache, 1), "cold before it is stamped");
        cache.went_cold(Instant::now());
        assert!(cache.replace(cache.begin_refresh(), None));
        assert!(
            armed(&cache, 2),
            "naming nobody inside the window: still cold"
        );
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        assert!(!cache.is_cold(Instant::now()), "a face named ends it");
        assert!(!armed(&cache, 3));

        // The window passing with nobody named ends it too (El's case).
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago());
        assert!(cache.replace(cache.begin_refresh(), None));
        assert!(
            !armed(&cache, 4),
            "warm: long after any change, nobody named"
        );
        assert!(cache.is_cold(Instant::now() - COLD_FOR - Duration::from_secs(1)));

        // A face remembered by the voice's tool: cold again, and a refresh
        // begun before it naming a face does not end it.
        let early = cache.begin_refresh();
        let line = RequestScope::looking_later(key(5), ScopeSnapshot::room(), cache.clone());
        assert!(!line.lease().looks_later());
        line.lease().face_remembered();
        cache.replace(early, Some(observation("Ann")));
        assert!(armed(&cache, 6), "cold after a face remembered");

        // A privacy change: cold for the new generation.
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago());
        assert!(!armed(&cache, 7));
        cache.invalidate();
        assert!(armed(&cache, 8), "cold after a privacy change");

        // A plain scope (camera not allowed) remembers into no cache.
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago());
        RequestScope::new(key(9), ScopeSnapshot::room())
            .lease()
            .face_remembered();
        assert!(!armed(&cache, 10));
    }

    /// The #2807 run on lamp-c0a4 at 05:13 on 23 October: the cache was warm
    /// as the line began, A's face in view (unknown); the eyes' known file
    /// changed mid-line (cold), and A was named after, before the line's end
    /// plus [`KEEPER_WAIT`]: A is the keeper, decided at the end. A cold
    /// event within the wait past the end counts too. Armed only mid-line,
    /// A's face first in view during the line (El's walk-in) or no eyes'
    /// view at all keeps for nobody. Cold at the start, it keeps for A with
    /// the eyes' view only if A was in view at the start, and without it
    /// only if A was named within one refresh of the start. A warm line with no cold event through it arms nothing, A cached
    /// mid-line or not (El's P2 on #3108).
    #[test]
    fn a_cache_gone_cold_during_the_line_arms_its_late_look_at_the_end() {
        let ann = crate::remember::person_id("Ann");
        let warm = || {
            let cache = Arc::new(FaceCache::default());
            cache.went_cold(
                Instant::now()
                    .checked_sub(COLD_FOR + Duration::from_secs(1))
                    .unwrap(),
            );
            assert!(cache.replace(cache.begin_refresh(), None));
            assert!(!cache.is_cold(Instant::now()));
            cache
        };

        // The eyes' view: whether `person`'s face was in view as the line
        // began, asked with when it was admitted, which must not be later
        // than `begun`.
        let view = |in_view: bool, begun: Instant| {
            let ann = ann.clone();
            move |person: &str, since: Instant| {
                assert!(since <= begun, "asked as of the line's start");
                in_view && person == ann
            }
        };
        let seen_end = |lease: &ScopeLease, eyes: Option<InView<'_>>| {
            lease.record_keeper(lease.face_at_end_seen(Instant::now(), eyes));
        };

        // Cold mid-line, A in view (unknown) since before the line, named
        // after the cold event: A.
        let cache = warm();
        let line = RequestScope::looking_later(key(1), ScopeSnapshot::room(), cache.clone());
        let begun = Instant::now();
        assert!(line.lease().may_look_later());
        assert!(!line.lease().looks_later(), "warm at its start");
        cache.went_cold(Instant::now());
        assert!(line.lease().looks_later(), "armed by the cold event");
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        assert!(!cache.is_cold(Instant::now()), "warm again by the end");
        seen_end(&line.lease(), Some(&view(true, begun)));
        assert_eq!(
            line.lease().keeper_within(Duration::ZERO),
            Some(ann.clone())
        );

        // Cold, and A named, only within the wait past the end, A in view
        // since the start: A.
        let cache = warm();
        let line = RequestScope::looking_later(key(2), ScopeSnapshot::room(), cache.clone());
        let begun = Instant::now();
        let later = {
            let cache = cache.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                cache.went_cold(Instant::now());
                assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
            })
        };
        seen_end(&line.lease(), Some(&view(true, begun)));
        later.join().unwrap();
        assert_eq!(
            line.lease().keeper_within(Duration::ZERO),
            Some(ann.clone())
        );

        // El's walk-in: cold mid-line because A walked in, A's face first in
        // view mid-line, nobody seen speaking: nobody.
        let cache = warm();
        let line = RequestScope::looking_later(key(5), ScopeSnapshot::room(), cache.clone());
        let begun = Instant::now();
        cache.went_cold(Instant::now());
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        seen_end(&line.lease(), Some(&view(false, begun)));
        assert_eq!(line.lease().keeper_within(Duration::ZERO), None);

        // The eyes' speaking off: a cold event mid-line arms nobody.
        let cache = warm();
        let line = RequestScope::looking_later(key(6), ScopeSnapshot::room(), cache.clone());
        cache.went_cold(Instant::now());
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        seen_end(&line.lease(), None);
        assert_eq!(line.lease().keeper_within(Duration::ZERO), None);

        // Cold at its start: A with the eyes' view and A in view at the
        // start, or without the view and A named within one refresh of the
        // start; with the view and A first in view mid-line, nobody
        // (reviewer-three's P2 on #3108).
        for (index, eyes, keeper) in [
            (0, None, Some(ann.clone())),
            (1, Some(true), Some(ann.clone())),
            (2, Some(false), None),
        ] {
            let cache = warm();
            cache.went_cold(Instant::now());
            let line =
                RequestScope::looking_later(key(8 + index), ScopeSnapshot::room(), cache.clone());
            let begun = Instant::now();
            assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
            // Named at the start, as the line took it.
            first_named_at(&cache, line_start(&line.lease()));
            let view = eyes.map(|in_view| view(in_view, begun));
            seen_end(
                &line.lease(),
                view.as_ref()
                    .map(|view| view as &dyn Fn(&str, Instant) -> bool),
            );
            assert_eq!(
                line.lease().keeper_within(Duration::ZERO),
                keeper,
                "{eyes:?}"
            );
        }

        // Warm, no cold event through the line, A cached mid-line: nobody.
        let cache = warm();
        let line = RequestScope::looking_later(key(3), ScopeSnapshot::room(), cache.clone());
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        ended(&line.lease());
        assert!(!line.lease().looks_later());
        assert_eq!(line.lease().keeper_within(Duration::ZERO), None);

        // A cold event past the end and the wait arms nothing.
        let cache = warm();
        let line = RequestScope::looking_later(key(4), ScopeSnapshot::room(), cache.clone());
        ended(&line.lease());
        cache.went_cold(Instant::now());
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        assert_eq!(line.lease().keeper_within(Duration::ZERO), None);
    }

    /// Reviewer-three's P2 on #3108 and the first builder's 06:50 ruling: a
    /// line begun while the cache is cold (here a privacy change, an unmute)
    /// by someone off camera, while known A walks in and is named mid-line,
    /// never keeps for A. With the eyes' view, A must have been in view at
    /// the line's start; without it, A must have been named within one
    /// refresh ([`REFRESH_EVERY`]) of the start, not anywhere in
    /// [`COLD_FOR`].
    #[test]
    fn a_line_begun_cold_keeps_only_for_a_face_seen_or_named_at_its_start() {
        let ann = crate::remember::person_id("Ann");
        let in_view_at_start = |at_start: bool| move |_: &str, _: Instant| -> bool { at_start };
        let past_one_refresh = || std::thread::sleep(REFRESH_EVERY + Duration::from_millis(50));

        // The probe: invalidate, a line begun cold, A cached mid-line, no
        // eyes' view: nobody. With the view and A not in view at the start:
        // nobody either.
        let cache = Arc::new(FaceCache::default());
        cache.invalidate();
        let line = RequestScope::looking_later(key(1), ScopeSnapshot::room(), cache.clone());
        assert!(line.lease().looks_later(), "begun cold");
        past_one_refresh();
        cached(&cache, "Ann", Instant::now() + Duration::from_secs(3));
        assert_eq!(line.lease().face_at_end_seen(Instant::now(), None), None);
        let not_seen = in_view_at_start(false);
        assert_eq!(
            line.lease()
                .face_at_end_seen(Instant::now(), Some(&not_seen)),
            None
        );
        // With the view and A in view at the start: A, however late named.
        let seen = in_view_at_start(true);
        assert_eq!(
            line.lease().face_at_end_seen(Instant::now(), Some(&seen)),
            Some(ann.clone())
        );

        // No view, A named within one refresh of the start: A.
        let cache = Arc::new(FaceCache::default());
        cache.invalidate();
        let line = RequestScope::looking_later(key(2), ScopeSnapshot::room(), cache.clone());
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        // Named at the start, as the line took it.
        first_named_at(&cache, line_start(&line.lease()));
        past_one_refresh();
        // Named on by later refreshes: still first named at the start.
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        assert_eq!(
            line.lease().face_at_end_seen(Instant::now(), None),
            Some(ann.clone())
        );

        // No view, A first named past one refresh of the start: nobody.
        let cache = Arc::new(FaceCache::default());
        cache.invalidate();
        let line = RequestScope::looking_later(key(3), ScopeSnapshot::room(), cache.clone());
        past_one_refresh();
        assert!(cache.replace(cache.begin_refresh(), Some(observation("Ann"))));
        assert_eq!(line.lease().face_at_end_seen(Instant::now(), None), None);
    }

    /// The #2807 run on lamp-c0a4 at `39a68c91b`: a face remembered through
    /// the eyes' own socket, not the voice's tool, changes the eyes' known
    /// file; the refresh that reads the change makes the cache cold,
    /// whoever wrote it. The first read only sets the mark; the known
    /// file's mtime alone (rewritten each look) is no change; the eyes'
    /// names file rewritten (a face remembered) is one.
    #[test]
    fn a_change_in_the_eyes_known_file_makes_the_cache_cold() {
        let directory = std::env::temp_dir().join(format!(
            "known-mark-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let known = directory.join("known");
        let tellable = directory.join("tellable");
        let _ = std::fs::remove_file(&known);
        let _ = std::fs::remove_file(&tellable);
        let long_ago = Instant::now()
            .checked_sub(COLD_FOR + Duration::from_secs(1))
            .unwrap();
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago);
        let read = |cache: &FaceCache| {
            let mut token = cache.begin_refresh();
            let changed = cache.known_file_read(
                &mut token,
                crate::known_faces::KnownMark::read(&known),
                Instant::now(),
            );
            assert!(cache.replace(token, None));
            changed
        };
        assert!(!read(&cache), "the first read sets the mark");
        assert!(!read(&cache), "unchanged");
        assert!(!cache.is_cold(Instant::now()), "warm, nobody named");

        // Another writer names A: cold, though this refresh named nobody.
        std::fs::write(&known, "A\n").unwrap();
        assert!(read(&cache));
        assert!(cache.is_cold(Instant::now()));
        // The same words rewritten later: no change.
        std::fs::write(&known, "A\n").unwrap();
        assert!(!read(&cache));

        // A refresh that read the change and names A ends it at once.
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago);
        cache.known_file_read(
            &mut cache.begin_refresh(),
            crate::known_faces::KnownMark::read(&known),
            Instant::now(),
        );
        std::fs::remove_file(&known).unwrap();
        let mut token_b = cache.begin_refresh();
        assert!(cache.known_file_read(
            &mut token_b,
            crate::known_faces::KnownMark::read(&known),
            Instant::now(),
        ));
        assert!(cache.replace(token_b, Some(observation("A"))));
        assert!(
            !cache.is_cold(Instant::now()),
            "named by the refresh that saw it"
        );

        // The eyes' names file rewritten after a face remembered: a change.
        let cache = Arc::new(FaceCache::default());
        cache.went_cold(long_ago);
        std::fs::write(&tellable, "A\n").unwrap();
        assert!(!read(&cache));
        let file = std::fs::File::options()
            .write(true)
            .open(&tellable)
            .unwrap();
        file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert!(read(&cache));
        assert!(cache.is_cold(Instant::now()));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// #7331: the eyes renew the known file each look by its mtime alone
    /// (`renew_known`), and may rewrite the same bytes through a temporary
    /// file and a rename; neither is a change, so neither makes the cache
    /// cold. The file removed (nobody known near) is one. Pins the
    /// journal's reading on lamp-74ff; no switch.
    #[test]
    fn a_known_file_renewed_or_rewritten_same_is_no_change() {
        let directory = std::env::temp_dir().join(format!(
            "known-same-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let known = directory.join("known");
        let _ = std::fs::remove_file(directory.join("tellable"));
        std::fs::write(&known, "Ada\n").unwrap();
        let cache = FaceCache::default();
        let read = |cache: &FaceCache| {
            let mut token = cache.begin_refresh();
            cache.known_file_read(
                &mut token,
                crate::known_faces::KnownMark::read(&known),
                Instant::now(),
            )
        };
        assert!(!read(&cache), "the first read sets the mark");
        // (1) Only its mtime set, as the eyes' renew does.
        std::fs::File::options()
            .write(true)
            .open(&known)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert!(!read(&cache), "renewed: no change");
        // (2) The same bytes written through a temporary file and a rename.
        let tmp = directory.join("known.tmp");
        std::fs::write(&tmp, "Ada\n").unwrap();
        std::fs::rename(&tmp, &known).unwrap();
        assert!(!read(&cache), "rewritten the same: no change");
        // Removed: a change.
        std::fs::remove_file(&known).unwrap();
        assert!(read(&cache), "removed: a change");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A refresh as the worker runs it: the known file's mark, then its
    /// observation, both from the file (#4493).
    fn refresh_from(cache: &FaceCache, known: &std::path::Path) -> bool {
        let mut token = cache.begin_refresh();
        let changed = cache.known_file_read(
            &mut token,
            crate::known_faces::KnownMark::read(known),
            Instant::now(),
        );
        cache.replace_seen(
            token,
            crate::known_faces::FaceObservation::read(known),
            None,
        );
        changed
    }

    fn known_in(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let directory = std::env::temp_dir().join(format!(
            "known-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let known = directory.join("known");
        (directory, known)
    }

    /// #4493's guard: the eyes renewing a held name (its time only, the same
    /// words) is no change, so the cache stays warm and names them.
    #[test]
    fn the_same_words_renewed_keep_the_face_cache_warm() {
        let (directory, known) = known_in("renewed");
        std::fs::write(&known, "Alpha\n").unwrap();
        let cache = FaceCache::default();
        cache.went_cold(Instant::now());
        assert!(
            !refresh_from(&cache, &known),
            "the first read sets the mark"
        );
        assert!(!cache.is_cold(Instant::now()));
        for _ in 0..10 {
            std::fs::File::options()
                .write(true)
                .open(&known)
                .unwrap()
                .set_modified(std::time::SystemTime::now())
                .unwrap();
            assert!(!refresh_from(&cache, &known));
            assert!(!cache.is_cold(Instant::now()));
            assert!(cache.snapshot(Instant::now()).person().is_some());
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// #4493's guard: a known file removed (a missed check) names nobody,
    /// and it and the write back are two changes, each making the cache cold.
    #[test]
    fn a_removed_known_file_names_nobody_and_goes_cold_twice() {
        let (directory, known) = known_in("removed");
        std::fs::write(&known, "Alpha\n").unwrap();
        let cache = FaceCache::default();
        cache.went_cold(Instant::now());
        assert!(!refresh_from(&cache, &known));
        assert!(cache.snapshot(Instant::now()).person().is_some());
        std::fs::remove_file(&known).unwrap();
        assert!(refresh_from(&cache, &known), "the removal");
        assert!(cache.is_cold(Instant::now()));
        assert_eq!(cache.snapshot(Instant::now()), ScopeSnapshot::room());
        std::fs::write(&known, "Alpha\n").unwrap();
        assert!(refresh_from(&cache, &known), "the write back");
        assert!(cache.snapshot(Instant::now()).person().is_some());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// [`seen`], the name read with the eyes' held mark (`LAMP_FACE_STICKY`).
    fn seen_held(cache: &FaceCache, name: &str, faces_in_view: Option<usize>) -> Instant {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "memory-scope-held-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, name).unwrap();
        let observation = FaceObservation::read(&path).unwrap();
        let until = observation.valid_until();
        assert!(cache.replace_marked(
            cache.begin_refresh(),
            Some(observation),
            faces_in_view,
            Naming::HeldSticky
        ));
        std::fs::remove_file(path).unwrap();
        until
    }

    /// S5 (#9374): the face cache feeds the desk (`LAMP_DESK_OWNER_HOLD`) a
    /// sticky name (the eyes' held mark) as no name: the owner's name held on
    /// the one face in view never names the owner, or anyone, at the desk.
    #[test]
    fn a_sticky_name_never_names_anyone_at_the_desk() {
        crate::at_desk::set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(Some("Desk Sticky W".into())));
        crate::at_desk::forget();
        let cache = FaceCache::default();
        seen_held(&cache, "Desk Sticky W", Some(1));
        let at = crate::at_desk::now();
        crate::known_faces::owner_for_test(None);
        crate::at_desk::set_on_for_test(false);
        assert!(
            !matches!(
                at,
                crate::at_desk::AtDesk::Owner(_) | crate::at_desk::AtDesk::Known(_)
            ),
            "{at:?}"
        );
    }

    /// S5 (#9374): a look names freshly only from the known file with no
    /// held mark. The eyes' held mark (`LAMP_FACE_STICKY` on) or their
    /// unsure hold's name moved aside (#5738, whatever the sticky switch)
    /// is a name held, never a naming at the desk.
    #[test]
    fn a_look_names_freshly_only_an_unheld_known_file() {
        let (directory, known) = known_in("naming");
        let (held_mark, aside) = (
            crate::known_faces::known_held_of(&known),
            crate::speaking_faces::known_unsure_of(&known),
        );
        std::fs::write(&known, "Alpha\n").unwrap();
        assert_eq!(Naming::read(&known, true), (Naming::Fresh, known.clone()));
        std::fs::write(&held_mark, "").unwrap();
        assert_eq!(
            Naming::read(&known, true),
            (Naming::HeldSticky, known.clone())
        );
        assert_eq!(
            Naming::read(&known, false),
            (Naming::Fresh, known.clone()),
            "the sticky switch off"
        );
        std::fs::remove_file(&held_mark).unwrap();
        std::fs::rename(&known, &aside).unwrap();
        for sticky in [true, false] {
            assert_eq!(
                Naming::read(&known, sticky),
                (Naming::HeldUnsure, aside.clone()),
                "sticky {sticky}"
            );
        }
        assert!(!Naming::Fresh.held());
        assert!(Naming::HeldSticky.held() && Naming::HeldUnsure.held());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// S5 (#9374), V2's ask: the eyes' unsure hold (#5738) moves the name
    /// aside and the face cache still reads it, but it is held, not matched:
    /// the owner's name held unsure on the one face in view never names the
    /// owner, or anyone, at the desk. The scope is as before: theirs, not
    /// sticky.
    #[test]
    fn an_unsure_held_name_never_names_anyone_at_the_desk() {
        crate::at_desk::set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(Some("Desk Unsure W".into())));
        crate::at_desk::forget();
        let (directory, known) = known_in("unsure-desk");
        let aside = crate::speaking_faces::known_unsure_of(&known);
        std::fs::write(&aside, "Desk Unsure W\n").unwrap();
        let (naming, from) = Naming::read(&known, true);
        let cache = FaceCache::default();
        assert!(cache.replace_marked(
            cache.begin_refresh(),
            crate::known_faces::FaceObservation::read(&from),
            Some(1),
            naming
        ));
        let at = crate::at_desk::now();
        let scope = cache.snapshot(Instant::now());
        crate::known_faces::owner_for_test(None);
        crate::at_desk::set_on_for_test(false);
        std::fs::remove_dir_all(&directory).unwrap();
        assert_eq!((naming, from), (Naming::HeldUnsure, aside));
        assert!(
            !matches!(
                at,
                crate::at_desk::AtDesk::Owner(_) | crate::at_desk::AtDesk::Known(_)
            ),
            "{at:?}"
        );
        assert!(scope.person().is_some() && !scope.sticky(), "{scope:?}");
    }

    /// The sticky plan's T1 under `LAMP_FACE_NO_FACE_HOLD` ((a)-(e), the
    /// owner's call on #7933, 20 Nov 01:55, overruling #7814's held-only
    /// condition): the person is matched and answered, then the eyes have
    /// nobody for 25 s mid-conversation: the line stays theirs, read, kept
    /// and journalled as theirs, but sticky, so no forget, correction, rule
    /// or yes runs on it (d); past 30 s with no face, or 2 min with nothing
    /// said, the room's (b); another known face, theirs at once (c).
    #[test]
    fn with_the_no_face_hold_a_known_person_out_of_view_keeps_their_conversation() {
        let cache = FaceCache::holding(Some(Gap::no_face()));
        let a = crate::remember::person_id("Ann");
        let until = seen(&cache, "Ann", Some(1));
        talked_with(&cache, "Ann", until);
        lost(&cache, Some(0));
        let held = cache.snapshot(until + Duration::from_secs(25));
        assert_eq!(held.person(), Some(a.as_str()));
        assert!(!held.held() && held.sticky(), "theirs, read and kept");
        let request = RequestScope::new(key(40), held);
        let lease = request.lease();
        // (a) Recall and keep are theirs; (d) no forget, correction or yes.
        assert!(lease.read_by_one_face(), "read as theirs");
        assert_eq!(lease.kept_by_one_face(), Some(a.clone()), "kept as theirs");
        assert!(
            lease.sticky_held() && lease.forgets_need_mouth(),
            "no forget"
        );
        // Journalled as theirs: not kept out as a held line.
        assert!(!lease.scope().unwrap().held());
        // 30 s with no face: the room's.
        lost(&cache, Some(0));
        assert_eq!(whose(&cache, until + NO_FACE_SEEN), None);
        // 2 min with nothing said ends it first when it is shorter: answered
        // long ago, held to that bound only.
        let quiet = FaceCache::holding(Some(Gap::no_face()));
        let until = seen(&quiet, "Ann", Some(1));
        talked_with(
            &quiet,
            "Ann",
            until - NO_FACE_QUIET + Duration::from_secs(5),
        );
        lost(&quiet, Some(0));
        assert_eq!(
            whose(&quiet, until + Duration::from_secs(4)),
            Some(a.clone())
        );
        assert_eq!(whose(&quiet, until + Duration::from_secs(6)), None);
        // A face in view (someone else, unknown): nothing held.
        let other = FaceCache::holding(Some(Gap::no_face()));
        let until = seen(&other, "Ann", Some(1));
        talked_with(&other, "Ann", until);
        lost(&other, Some(1));
        assert_eq!(whose(&other, until + Duration::from_secs(1)), None);
        // (c) Another known face: theirs at once.
        let b = crate::remember::person_id("Bea");
        let switched = FaceCache::holding(Some(Gap::no_face()));
        let until = seen(&switched, "Ann", Some(1));
        talked_with(&switched, "Ann", until);
        lost(&switched, Some(0));
        let until = seen(&switched, "Bea", Some(1));
        assert_eq!(whose(&switched, until - Duration::from_millis(1)), Some(b));
    }

    /// (k) and (f): the switches as read, and nobody ever known unchanged.
    #[test]
    fn the_no_face_hold_is_on_only_for_exactly_on_and_nobody_known_holds_nothing() {
        let with = |pairs: &'static [(&'static str, &'static str)]| {
            gap_from(move |name| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        assert_eq!(with(&[]), None);
        assert_eq!(with(&[(GAP_ENVIRONMENT, "on")]), Some(Gap::both(GAP)));
        assert_eq!(
            with(&[(NO_FACE_HOLD_ENVIRONMENT, "on")]),
            Some(Gap::no_face())
        );
        assert_eq!(
            with(&[(NO_FACE_HOLD_ENVIRONMENT, "On"), (GAP_ENVIRONMENT, "on")]),
            Some(Gap::both(GAP))
        );
        assert_eq!(with(&[(NO_FACE_HOLD_ENVIRONMENT, "1")]), None);
        // Nobody ever known: the room's, and its reason said so.
        let cache = FaceCache::holding(Some(Gap::no_face()));
        lost(&cache, Some(0));
        let now = Instant::now();
        assert_eq!(cache.snapshot(now), ScopeSnapshot::room());
        let told = cache.room_told(now).unwrap();
        assert!(
            told.starts_with("snapshot empty: never known this conversation (lines"),
            "{told}"
        );
    }

    /// The sticky plan's T3 on the voice: a name the eyes hold, not match,
    /// with a face in view, is read and kept as theirs, but no forget,
    /// correction, rule or yes runs on it (d); any narrow makes it the
    /// room's. With no face in view, the same (the owner's call on #7933,
    /// 20 Nov 01:55). Without the mark (the switch off), a fresh face as
    /// before (k).
    #[test]
    fn a_name_the_eyes_hold_reads_and_keeps_with_a_face_in_view_and_runs_no_forget() {
        let a = crate::remember::person_id("Ann");
        let cache = FaceCache::holding_gaps(None);
        let until = seen_held(&cache, "Ann", Some(1));
        let scope = cache.snapshot(until - Duration::from_millis(1));
        assert_eq!(scope, ScopeSnapshot::sticky_of("Ann"));
        let request = RequestScope::new(key(41), scope);
        let lease = request.lease();
        assert_eq!(
            lease.scope().and_then(ScopeSnapshot::person),
            Some(a.as_str())
        );
        assert!(!lease.scope().unwrap().held(), "read as theirs");
        assert!(lease.sticky_held());
        assert!(lease.forgets_need_mouth(), "no forget or yes");
        assert!(
            lease.by_one_face(),
            "a held forget's yes is never one on it"
        );
        assert_eq!(lease.kept_by_one_face(), Some(a.clone()), "kept as theirs");
        // No carried line's seen words lift it.
        assert!(lease.carry_conversation(&a));
        assert!(!lease.answer_words_seen(&a));
        lease.narrow_to_room();
        assert!(!lease.sticky_held() && !lease.forgets_need_mouth());
        assert_eq!(lease.scope(), Some(&ScopeSnapshot::room()));
        // No face in view, or no view: read and kept as theirs too (the
        // plan's accepted risk), still no forget.
        for faces in [Some(0), None] {
            let none = FaceCache::holding_gaps(None);
            let until = seen_held(&none, "Ann", faces);
            let scope = none.snapshot(until - Duration::from_millis(1));
            assert!(!scope.held() && scope.sticky(), "{faces:?}");
            let request = RequestScope::new(key(42), scope);
            let lease = request.lease();
            assert!(lease.read_by_one_face() && lease.sticky_held(), "{faces:?}");
        }
        // Off: no mark read, a fresh face.
        let off = FaceCache::holding_gaps(None);
        let until = seen(&off, "Ann", Some(1));
        let scope = off.snapshot(until - Duration::from_millis(1));
        assert_eq!(scope, ScopeSnapshot::of("Ann"));
        let lease = RequestScope::new(key(43), scope).lease();
        assert!(!lease.sticky_held() && !lease.forgets_need_mouth());
    }

    /// S5 (#9389): a name the eyes hold (`LAMP_FACE_STICKY`'s held mark) is
    /// told no person's note, with a face in view, none or no view; the
    /// same name freshly matched is told theirs.
    #[test]
    fn a_name_the_eyes_hold_is_told_no_persons_note() {
        crate::person::set_private_room_for_test(Some(false));
        let a = crate::remember::person_id("Ann");
        for faces in [Some(1), Some(0), None] {
            let cache = FaceCache::holding_gaps(None);
            let until = seen_held(&cache, "Ann", faces);
            let scope = cache.snapshot(until - Duration::from_millis(1));
            assert_eq!(scope.person(), Some(a.as_str()), "{faces:?}");
            assert_eq!(scope.note_person(), None, "{faces:?}");
        }
        assert_eq!(ScopeSnapshot::sticky_of("Ann").note_person(), None);
        let fresh = FaceCache::holding_gaps(None);
        let until = seen(&fresh, "Ann", Some(1));
        let scope = fresh.snapshot(until - Duration::from_millis(1));
        assert_eq!(scope.note_person(), Some(a.as_str()));
        crate::person::set_private_room_for_test(None);
    }

    /// #9389, First's ruling (#7570): with `LAMP_PRIVATE_ROOM` on, whoever
    /// speaks is the owner, so a name the eyes hold keeps its person's note
    /// as before; the S5 rule above holds only with it off.
    #[test]
    fn in_the_private_room_a_name_the_eyes_hold_keeps_its_note() {
        crate::person::set_private_room_for_test(Some(true));
        let a = crate::remember::person_id("Ann");
        assert_eq!(
            ScopeSnapshot::sticky_of("Ann").note_person(),
            Some(a.as_str())
        );
        crate::person::set_private_room_for_test(None);
    }

    /// S5 (#9389): a line the lamp begins itself to its owner (#9373's
    /// `lamp_line_of`) is sticky, but no name the eyes hold: no guest's
    /// face is in it, so it keeps the owner's note.
    #[test]
    fn the_lamps_own_line_keeps_the_owners_note() {
        let a = crate::remember::person_id("Ann");
        let scope = ScopeSnapshot::lamp_line_for_test(&a);
        assert!(scope.sticky() && !scope.held());
        assert_eq!(scope.note_person(), Some(a.as_str()));
    }

    /// Condition A on #7814, the voice's side: the eyes let go of a print
    /// clearly someone else's on the owner's own followed box, so the known
    /// file goes with a face still in view: the next line reads nothing of
    /// the owner's, no-face hold or not.
    #[test]
    fn after_the_eyes_let_go_of_someone_else_the_next_line_is_the_rooms() {
        for gap in [None, Some(Gap::no_face())] {
            let cache = FaceCache::holding(gap);
            let until = seen(&cache, "Ann", Some(1));
            talked_with(&cache, "Ann", until);
            lost(&cache, Some(1));
            assert_eq!(whose(&cache, until), None, "{gap:?}");
            let told = cache.room_told(until).unwrap();
            assert!(
                told.contains("no known") || told.contains("known stale"),
                "{told}"
            );
        }
    }

    /// (h) T0: the room's line says its reason, ms and counts, never a name.
    #[test]
    fn the_rooms_line_has_a_reason_and_counts_only() {
        let reasons = RoomReasons::new();
        assert_eq!(reasons.count(RoomReason::NoKnown), (0, 1, 0));
        assert_eq!(reasons.count(RoomReason::KnownStale), (1, 1, 0));
        let line = room_line(
            RoomReason::KnownStale,
            Some(Duration::from_millis(4200)),
            (1, 1, 0),
        );
        assert_eq!(
            line,
            "snapshot empty: known stale, a known face last fresh 4200 ms ago (lines the room's so far: known stale 1, no known 1, never known 0)"
        );
        assert_eq!(
            room_line(RoomReason::NeverKnown, None, (0, 0, 3)),
            "snapshot empty: never known this conversation (lines the room's so far: known stale 0, no known 0, never known 3)"
        );
        // A known face's name never reaches it: the cache's line for a
        // named person's loss has no name in it.
        let cache = FaceCache::holding_gaps(None);
        let until = seen(&cache, "Zebediah Name", Some(1));
        lost(&cache, Some(1));
        let told = cache.room_told(until).unwrap();
        assert!(
            !told.contains("Zebediah")
                && !told.contains(&crate::remember::person_id("Zebediah Name")),
            "{told}"
        );
    }
}
