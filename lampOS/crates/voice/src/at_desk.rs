//! Who is at the lamp's desk (`LAMP_DESK_OWNER_HOLD`, #9372): V1's
//! `current_user` (`hal/.../faceid/perception.py` `current_user_with_age`)
//! rebuilt for a personal lamp, the owner first.
//!
//! - **The owner**, while their face is named and for [`DESK_HOLD`] after
//!   it was last named.
//! - Else **a known person**, by the same rule: the one named last.
//! - Else **someone unknown**, while the latest look saw a face the eyes
//!   named nobody for, within [`STRANGER_FRESH`].
//! - Else **nobody**.
//!
//! Fed by the face cache's own refresh ([`crate::memory_scope::FaceCache`]:
//! the one known face it names and the faces the eyes count in view), so
//! there is no new reader. Held in this process's memory only, never on
//! disk, and emptied on a privacy change ([`forget`]). By itself it changes
//! no memory scope: its uses are their own switches (#9373, #9374, #9375,
//! and #9508's `LAMP_MEMORY_REOPEN`, by [`owner_alone`]).
//! Off, nothing is fed or held.
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// Only the exact value `on`.
pub const ENVIRONMENT: &str = "LAMP_DESK_OWNER_HOLD";

/// How long a person stays at the desk after their face was last named
/// (the lead's 5 min, #9372).
pub const DESK_HOLD: Duration = Duration::from_secs(300);

/// How long the latest look's unnamed face counts as someone unknown at the
/// desk: the voice's `known_faces::GONE_AFTER`.
pub const STRANGER_FRESH: Duration = crate::known_faces::GONE_AFTER;

/// The most people held: the eyes keep 20.
const PEOPLE: usize = 20;

static ON: OnceLock<bool> = OnceLock::new();
static DESK: Mutex<Desk> = Mutex::new(Desk::new());

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the switch is on in this process, read once.
pub fn on() -> bool {
    #[cfg(test)]
    if ON_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    *ON.get_or_init(|| std::env::var(ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// Held by a test that reads or feeds the process-wide desk.
#[cfg(test)]
pub(crate) static TEST_DESK: Mutex<()> = Mutex::new(());

/// The switch on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: bool) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// Who is at the desk, by memory id, never a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtDesk {
    Owner(String),
    Known(String),
    Unknown,
    Nobody,
}

/// The people named at the desk and when each was last named, and when the
/// latest look last saw a face named nobody.
#[derive(Debug)]
pub struct Desk {
    people: Vec<(String, Instant)>,
    stranger_seen: Option<Instant>,
    /// The latest look: when, the known face it named, the faces counted.
    latest: Option<(Instant, Option<String>, Option<usize>)>,
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    pub const fn new() -> Self {
        Self {
            people: Vec::new(),
            stranger_seen: None,
            latest: None,
        }
    }

    /// A look at `now`: `known` the memory id of the known face named, if
    /// any, and how many faces the eyes count in view (`None`: not known).
    pub fn saw(&mut self, now: Instant, known: Option<&str>, faces_in_view: Option<usize>) {
        self.latest = Some((now, known.map(str::to_owned), faces_in_view));
        if let Some(person) = known {
            self.people.retain(|(was, _)| was != person);
            self.people.push((person.to_owned(), now));
        }
        // A face in view beyond the one named is someone the eyes don't
        // name; a look that counts none or only the named one clears it.
        match faces_in_view {
            Some(faces) if faces > usize::from(known.is_some()) => self.stranger_seen = Some(now),
            Some(_) => self.stranger_seen = None,
            None => {}
        }
        self.people
            .retain(|(_, at)| now.saturating_duration_since(*at) <= DESK_HOLD);
        if self.people.len() > PEOPLE {
            self.people.remove(0);
        }
    }

    /// Who is at the desk at `now`, `owner` the owner's memory id if the
    /// lamp has one.
    pub fn at(&self, now: Instant, owner: Option<&str>) -> AtDesk {
        let held = |at: &Instant| now.saturating_duration_since(*at) <= DESK_HOLD;
        if let Some(owner) = owner
            && self
                .people
                .iter()
                .any(|(person, at)| person == owner && held(at))
        {
            return AtDesk::Owner(owner.to_owned());
        }
        if let Some((person, _)) = self.people.iter().rev().find(|(_, at)| held(at)) {
            return AtDesk::Known(person.clone());
        }
        if self
            .stranger_seen
            .is_some_and(|at| now.saturating_duration_since(at) <= STRANGER_FRESH)
        {
            return AtDesk::Unknown;
        }
        AtDesk::Nobody
    }

    /// Whether the latest look, within [`STRANGER_FRESH`] of `now`, named
    /// `owner` and counted one face in view: theirs, alone (#9508).
    pub fn owner_alone(&self, now: Instant, owner: &str) -> bool {
        matches!(&self.latest, Some((at, Some(named), Some(1)))
            if named == owner && now.saturating_duration_since(*at) <= STRANGER_FRESH)
    }
}

/// The face cache's refresh saw `known` named and `faces_in_view` faces:
/// held, with the switch on.
pub fn saw(known: Option<&str>, faces_in_view: Option<usize>) {
    if on() {
        DESK.lock()
            .unwrap_or_else(|e| e.into_inner())
            .saw(Instant::now(), known, faces_in_view);
    }
}

/// A privacy change: nobody held from before it.
pub fn forget() {
    *DESK.lock().unwrap_or_else(|e| e.into_inner()) = Desk::new();
}

/// Who is at the desk now; [`AtDesk::Nobody`] with the switch off.
pub fn now() -> AtDesk {
    if !on() {
        return AtDesk::Nobody;
    }
    let owner = crate::known_faces::owner_snapshot()
        .map(|owner| crate::known_faces::memory_person(&owner.name));
    DESK.lock()
        .unwrap_or_else(|e| e.into_inner())
        .at(Instant::now(), owner.as_deref())
}

/// Whether `person` is the owner and their face is alone in view now
/// (`LAMP_MEMORY_REOPEN`, #9508); never with the switch off or no owner.
pub fn owner_alone(person: &str) -> bool {
    if !on() {
        return false;
    }
    let Some(owner) = crate::known_faces::owner_snapshot()
        .map(|owner| crate::known_faces::memory_person(&owner.name))
    else {
        return false;
    };
    owner == person
        && DESK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .owner_alone(Instant::now(), &owner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "p-owner";
    const ELVIS: &str = "p-elvis";

    fn at(desk: &Desk, base: Instant, secs: u64) -> AtDesk {
        desk.at(base + Duration::from_secs(secs), Some(OWNER))
    }

    #[test]
    fn the_owner_stays_at_the_desk_five_minutes_after_last_seen() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(base + Duration::from_secs(10), None, Some(0));
        assert_eq!(at(&desk, base, 120), AtDesk::Owner(OWNER.into()));
        assert_eq!(at(&desk, base, 300), AtDesk::Owner(OWNER.into()));
        assert_eq!(at(&desk, base, 301), AtDesk::Nobody);
    }

    #[test]
    fn the_owner_ranks_over_a_known_person_who_came_later() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(base + Duration::from_secs(60), Some(ELVIS), Some(1));
        assert_eq!(at(&desk, base, 120), AtDesk::Owner(OWNER.into()));
        // The owner's 5 min are over, Elvis's are not.
        assert_eq!(at(&desk, base, 330), AtDesk::Known(ELVIS.into()));
        assert_eq!(at(&desk, base, 361), AtDesk::Nobody);
    }

    #[test]
    fn the_owner_coming_back_is_the_owner_again() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(ELVIS), Some(1));
        desk.saw(base + Duration::from_secs(400), Some(OWNER), Some(1));
        assert_eq!(at(&desk, base, 401), AtDesk::Owner(OWNER.into()));
    }

    #[test]
    fn a_known_person_is_the_one_named_last() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some("p-a"), Some(1));
        desk.saw(base + Duration::from_secs(5), Some(ELVIS), Some(1));
        assert_eq!(at(&desk, base, 10), AtDesk::Known(ELVIS.into()));
        // No owner on this lamp: a known person all the same.
        assert_eq!(
            desk.at(base + Duration::from_secs(10), None),
            AtDesk::Known(ELVIS.into())
        );
    }

    #[test]
    fn a_stranger_in_view_is_unknown_only_with_nobody_known_held() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, None, Some(1));
        assert_eq!(at(&desk, base, 1), AtDesk::Unknown);
        assert_eq!(at(&desk, base, 31), AtDesk::Nobody);
        desk.saw(base + Duration::from_secs(40), Some(OWNER), Some(2));
        assert_eq!(at(&desk, base, 41), AtDesk::Owner(OWNER.into()));
        // The stranger leaves: a look with no face clears them.
        desk.saw(base + Duration::from_secs(400), None, Some(0));
        assert_eq!(at(&desk, base, 401), AtDesk::Nobody);
    }

    /// #9508: the owner is alone only while the latest fresh look named
    /// them and counted one face; a second face, another known face, an
    /// uncounted look or a stale one is not alone.
    #[test]
    fn the_owner_is_alone_only_with_one_face_their_own_in_the_latest_look() {
        let base = Instant::now();
        let later = |secs| base + Duration::from_secs(secs);
        let mut desk = Desk::new();
        assert!(!desk.owner_alone(base, OWNER));
        desk.saw(base, Some(OWNER), Some(1));
        assert!(desk.owner_alone(later(1), OWNER));
        assert!(!desk.owner_alone(later(1), ELVIS));
        assert!(!desk.owner_alone(later(31), OWNER));
        desk.saw(later(2), Some(OWNER), Some(2));
        assert!(!desk.owner_alone(later(3), OWNER));
        desk.saw(later(4), Some(ELVIS), Some(1));
        assert!(!desk.owner_alone(later(5), OWNER));
        desk.saw(later(6), Some(OWNER), None);
        assert!(!desk.owner_alone(later(7), OWNER));
        desk.saw(later(8), None, Some(1));
        assert!(!desk.owner_alone(later(9), OWNER));
    }

    #[test]
    fn off_it_holds_nobody_and_feeds_nothing() {
        let _desk = TEST_DESK.lock().unwrap_or_else(|e| e.into_inner());
        set_on_for_test(false);
        forget();
        saw(Some(OWNER), Some(1));
        assert_eq!(now(), AtDesk::Nobody);
        assert!(DESK.lock().unwrap().people.is_empty());
    }
}
