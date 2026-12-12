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
//!
//! With [`OWNER_AWAY_ENVIRONMENT`] too (#9374), [`owner_away`] names the
//! owner when they were named within [`DESK_HOLD`] and no other face, known
//! or not, was seen since: a faceless line's keep is then theirs
//! (`memory_scope::ScopeLease::keep_for_owner_away`). Only a fresh match
//! names anyone: a name the eyes hold (`LAMP_FACE_STICKY`) is a face named
//! nobody, so any face in view not freshly the owner's ends it (S5), and so
//! does a look with the faces in view not known.
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// Only the exact value `on`.
pub const ENVIRONMENT: &str = "LAMP_DESK_OWNER_HOLD";

/// Only the exact value `on`, with [`ENVIRONMENT`] on too: a line with no
/// face named is kept for the owner away ([`owner_away`], #9374).
pub const OWNER_AWAY_ENVIRONMENT: &str = "LAMP_OWNER_AWAY_KEEP";

/// How long a person stays at the desk after their face was last named
/// (the lead's 5 min, #9372).
pub const DESK_HOLD: Duration = Duration::from_secs(300);

/// How long the latest look's unnamed face counts as someone unknown at the
/// desk: the voice's `known_faces::GONE_AFTER`.
pub const STRANGER_FRESH: Duration = crate::known_faces::GONE_AFTER;

/// The most people held: the eyes keep 20.
const PEOPLE: usize = 20;

static ON: OnceLock<bool> = OnceLock::new();
static OWNER_AWAY_ON: OnceLock<bool> = OnceLock::new();
static DESK: Mutex<Desk> = Mutex::new(Desk::new());

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OWNER_AWAY_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

/// Whether [`OWNER_AWAY_ENVIRONMENT`] is on in this process, read once.
fn owner_away_on() -> bool {
    #[cfg(test)]
    if OWNER_AWAY_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    *OWNER_AWAY_ON
        .get_or_init(|| std::env::var(OWNER_AWAY_ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// Whether [`OWNER_AWAY_ENVIRONMENT`] and [`ENVIRONMENT`] are both on: the
/// switches alone, never the desk ([`owner_away`]).
pub fn owner_away_switched() -> bool {
    owner_away_on() && on()
}

/// [`OWNER_AWAY_ENVIRONMENT`] on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_owner_away_for_test(on: bool) {
    OWNER_AWAY_FOR_TEST.with(|cell| cell.set(on));
}

/// Who is at the desk, by memory id, never a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtDesk {
    Owner(String),
    Known(String),
    Unknown,
    Nobody,
}

/// The people named at the desk and when each was last named, when the
/// latest look last saw a face named nobody, and when any look last did (or
/// had the faces in view not known).
#[derive(Debug)]
pub struct Desk {
    people: Vec<(String, Instant)>,
    stranger_seen: Option<Instant>,
    unnamed_seen: Option<Instant>,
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
            unnamed_seen: None,
            latest: None,
        }
    }

    /// A look at `now`: `known` the memory id of the known face freshly
    /// matched, if any, and how many faces the eyes count in view (`None`:
    /// not known).
    pub fn saw(&mut self, now: Instant, known: Option<&str>, faces_in_view: Option<usize>) {
        self.saw_marked(now, known, false, faces_in_view);
    }

    /// [`Self::saw`], told whether `known` is a name the eyes hold rather
    /// than match (`held`: `LAMP_FACE_STICKY`'s held mark, S5 on #9374). A
    /// held name is never a naming at the desk: its face in view counts as
    /// one the eyes named nobody for, so it ends [`Self::owner_away`].
    pub fn saw_marked(
        &mut self,
        now: Instant,
        known: Option<&str>,
        held: bool,
        faces_in_view: Option<usize>,
    ) {
        let known = known.filter(|_| !held);
        // A held name is no naming: the latest look then names nobody, so
        // `owner_alone` fails closed for it.
        self.latest = Some((now, known.map(str::to_owned), faces_in_view));
        if let Some(person) = known {
            self.people.retain(|(was, _)| was != person);
            self.people.push((person.to_owned(), now));
        }
        // A face in view beyond the one named is someone the eyes don't
        // name; a look that counts none or only the named one clears it.
        // A look with the faces not known (the eyes not reporting) can't
        // show nobody else came: it ends owner away, failing closed
        // (Fifth's P3 on #9382), and leaves who is at the desk as it was.
        match faces_in_view {
            Some(faces) if faces > usize::from(known.is_some()) => {
                self.stranger_seen = Some(now);
                self.unnamed_seen = Some(now);
            }
            Some(_) => self.stranger_seen = None,
            None => self.unnamed_seen = Some(now),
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

    /// Whether a line with no face named is `owner`'s at `now` (#9374): they
    /// were named within [`DESK_HOLD`], and no other face, known or one the
    /// eyes named nobody for (a held name among them, [`Self::saw_marked`]),
    /// was seen since (or beside them then), and no look since (or then)
    /// had the faces in view not known.
    pub fn owner_away(&self, now: Instant, owner: &str) -> bool {
        let Some(&(_, named)) = self.people.iter().find(|(person, _)| person == owner) else {
            return false;
        };
        now.saturating_duration_since(named) <= DESK_HOLD
            && !self
                .people
                .iter()
                .any(|(person, at)| person != owner && *at >= named)
            && self.unnamed_seen.is_none_or(|at| at < named)
    }

    /// Whether the latest look, within [`STRANGER_FRESH`] of `now`, named
    /// `owner` and counted one face in view: theirs, alone (#9508).
    pub fn owner_alone(&self, now: Instant, owner: &str) -> bool {
        matches!(&self.latest, Some((at, Some(named), Some(1)))
            if named == owner && now.saturating_duration_since(*at) <= STRANGER_FRESH)
    }
}

/// The face cache's refresh saw `known` named (`held`: a name the eyes
/// hold, not a fresh match, [`Desk::saw_marked`]) and `faces_in_view`
/// faces: held, with the switch on.
pub fn saw(known: Option<&str>, held: bool, faces_in_view: Option<usize>) {
    if on() {
        DESK.lock().unwrap_or_else(|e| e.into_inner()).saw_marked(
            Instant::now(),
            known,
            held,
            faces_in_view,
        );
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

/// The owner's memory id when a line with no face named is theirs now
/// ([`Desk::owner_away`]); `None` with [`OWNER_AWAY_ENVIRONMENT`] or
/// [`ENVIRONMENT`] off, or with no owner.
pub fn owner_away() -> Option<String> {
    if !owner_away_on() || !on() {
        return None;
    }
    let owner = crate::known_faces::owner_snapshot()
        .map(|owner| crate::known_faces::memory_person(&owner.name))?;
    DESK.lock()
        .unwrap_or_else(|e| e.into_inner())
        .owner_away(Instant::now(), &owner)
        .then_some(owner)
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
        // A name the eyes hold, not match, is no naming (S5).
        desk.saw_marked(later(10), Some(OWNER), true, Some(1));
        assert!(!desk.owner_alone(later(11), OWNER));
    }

    /// The real `owner_alone`: the bound owner's memory id against the
    /// desk the face cache feeds; never another person, a second face, or
    /// with the switch off (the Reviewer-lead's P3 on #9627).
    #[test]
    fn the_owner_alone_is_the_bound_owner_with_one_face_and_the_switch() {
        let _desk = TEST_DESK.lock().unwrap_or_else(|e| e.into_inner());
        set_on_for_test(true);
        forget();
        crate::known_faces::owner_for_test(Some(Some("Example Owner".into())));
        let owner = crate::known_faces::memory_person("Example Owner");
        saw(Some(&owner), false, Some(1));
        let alone = (owner_alone(&owner), owner_alone(ELVIS));
        saw(Some(&owner), false, Some(2));
        let second_face = owner_alone(&owner);
        saw(Some(&owner), false, Some(1));
        set_on_for_test(false);
        let off = owner_alone(&owner);
        set_on_for_test(true);
        crate::known_faces::owner_for_test(Some(None));
        let no_owner = owner_alone(&owner);
        crate::known_faces::owner_for_test(None);
        forget();
        set_on_for_test(false);
        assert_eq!(alone, (true, false));
        assert!(!second_face);
        assert!(!off);
        assert!(!no_owner);
    }

    #[test]
    fn off_it_holds_nobody_and_feeds_nothing() {
        let _desk = TEST_DESK.lock().unwrap_or_else(|e| e.into_inner());
        set_on_for_test(false);
        forget();
        saw(Some(OWNER), false, Some(1));
        assert_eq!(now(), AtDesk::Nobody);
        assert!(DESK.lock().unwrap().people.is_empty());
    }

    fn secs(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    /// #9374: the owner turned away, no face in view since: a line 2 min
    /// after they were last named is theirs, one 6 min after is the room's.
    #[test]
    fn a_faceless_line_is_the_owners_within_five_minutes_of_last_seen() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(secs(base, 10), None, Some(0));
        assert!(desk.owner_away(secs(base, 120), OWNER), "away 2 min");
        assert!(desk.owner_away(secs(base, 300), OWNER), "away 5 min");
        assert!(!desk.owner_away(secs(base, 301), OWNER), "past 5 min");
        assert!(!desk.owner_away(secs(base, 360), OWNER), "away 6 min");
        // Never named: nobody's.
        assert!(!Desk::new().owner_away(base, OWNER));
    }

    /// #9374: a face the eyes named nobody for, seen since the owner was last
    /// named (or beside them then), makes the line the room's, even once it
    /// has gone; the owner named alone again after it makes it theirs again.
    #[test]
    fn a_stranger_seen_since_the_owner_makes_the_line_the_rooms() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(secs(base, 5), None, Some(1));
        desk.saw(secs(base, 10), None, Some(0));
        assert!(!desk.owner_away(secs(base, 120), OWNER), "a stranger since");
        let mut beside = Desk::new();
        beside.saw(base, Some(OWNER), Some(2));
        beside.saw(secs(base, 10), None, Some(0));
        assert!(
            !beside.owner_away(secs(base, 60), OWNER),
            "beside the owner"
        );
        desk.saw(secs(base, 20), Some(OWNER), Some(1));
        assert!(
            desk.owner_away(secs(base, 120), OWNER),
            "the owner alone again"
        );
    }

    /// #9374: another known face named since the owner was last named makes
    /// the line not the owner's; one named before it does not.
    #[test]
    fn another_known_face_seen_since_makes_the_line_not_the_owners() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(secs(base, 30), Some(ELVIS), Some(1));
        desk.saw(secs(base, 40), None, Some(0));
        assert!(!desk.owner_away(secs(base, 120), OWNER), "Elvis since");
        let mut before = Desk::new();
        before.saw(base, Some(ELVIS), Some(1));
        before.saw(secs(base, 30), Some(OWNER), Some(1));
        before.saw(secs(base, 40), None, Some(0));
        assert!(before.owner_away(secs(base, 120), OWNER), "Elvis before");
    }

    /// Fifth's P3 on #9382: a look whose faces in view are not known (the
    /// eyes not reporting, `None`) can't show nobody else came: it ends the
    /// away window, failing closed, as a face named nobody does. The owner
    /// named again on a look that counts the faces opens it again.
    #[test]
    fn a_look_with_faces_not_known_ends_owner_away() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(secs(base, 10), None, Some(0));
        assert!(desk.owner_away(secs(base, 20), OWNER), "away");
        desk.saw(secs(base, 30), None, None);
        assert!(
            !desk.owner_away(secs(base, 40), OWNER),
            "the eyes not reporting"
        );
        desk.saw(secs(base, 50), Some(OWNER), Some(1));
        assert!(desk.owner_away(secs(base, 60), OWNER), "the owner again");
        // Named only on a look with no count: never away.
        let mut uncounted = Desk::new();
        uncounted.saw(base, Some(OWNER), None);
        assert!(!uncounted.owner_away(secs(base, 10), OWNER), "uncounted");
        // Who is at the desk (#9372) is as before.
        assert_eq!(at(&desk, base, 60), AtDesk::Owner(OWNER.into()));
    }

    /// #9374: `LAMP_OWNER_AWAY_KEEP` off, or on without the desk's own
    /// switch, keeps no line for the owner.
    #[test]
    fn off_no_line_is_kept_for_the_owner() {
        set_owner_away_for_test(false);
        set_on_for_test(true);
        assert_eq!(owner_away(), None, "off");
        set_owner_away_for_test(true);
        set_on_for_test(false);
        assert_eq!(owner_away(), None, "no desk held");
        set_owner_away_for_test(false);
    }

    /// S5 (#9374): a name the eyes hold (`LAMP_FACE_STICKY`'s held mark), not
    /// one they match, is never a naming at the desk: its face in view is a
    /// face the eyes named nobody for. A guest's face swapped in where the
    /// owner's was, the owner's name held on it, never keeps the owner at
    /// the desk past their last fresh naming.
    #[test]
    fn a_held_name_with_a_face_in_view_is_an_unnamed_face() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        for at in [10, 200, 290] {
            desk.saw_marked(secs(base, at), Some(OWNER), true, Some(1));
        }
        assert!(!desk.owner_away(secs(base, 295), OWNER), "held since");
        // The fresh naming's 5 min are over: someone unknown, never the owner.
        assert_eq!(at(&desk, base, 301), AtDesk::Unknown);
        // A held name with no face in view names nobody and sees nobody.
        let mut gone = Desk::new();
        gone.saw_marked(base, Some(OWNER), true, Some(0));
        assert_eq!(at(&gone, base, 1), AtDesk::Nobody);
    }

    /// S5 (#9374): owner away ends at the first look with a face in view
    /// that is not freshly the owner's, from that same look: a face named
    /// nobody, or the owner's name only held on it. The owner named alone
    /// again makes a faceless line theirs again.
    #[test]
    fn owner_away_ends_when_an_unnamed_face_is_in_view() {
        let base = Instant::now();
        let mut desk = Desk::new();
        desk.saw(base, Some(OWNER), Some(1));
        desk.saw(secs(base, 10), None, Some(0));
        assert!(desk.owner_away(secs(base, 20), OWNER), "away");
        desk.saw_marked(secs(base, 30), Some(OWNER), true, Some(1));
        assert!(
            !desk.owner_away(secs(base, 30), OWNER),
            "the owner's name held"
        );
        desk.saw(secs(base, 40), Some(OWNER), Some(1));
        assert!(desk.owner_away(secs(base, 50), OWNER), "the owner again");
        desk.saw(secs(base, 60), None, Some(1));
        assert!(
            !desk.owner_away(secs(base, 60), OWNER),
            "a face named nobody"
        );
    }
}
