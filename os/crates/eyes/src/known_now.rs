//! The one known at the lamp, as the eyes answer it on their who socket
//! (`{"known":true}`, [`pai_msgs::known::KNOWN_ASK`], and
//! `{"tellable_check":[ids]}`), in this process's memory alone (#10152).
//!
//! It replaces the `known` file and its siblings the eyes kept in
//! `/run/pai-eyes` (`--known-file`): the name and id (`known`), the face
//! beside it (`known-face`), the held mark (`known-held`), the name moved
//! aside while held unsure (`known-unsure`, `known-unsure-face`) and the
//! names of those who said yes to being named (`tellable`). The required-face
//! v2 record (`known-required-face-v2`) went with the eyes' required-face
//! trial, so the answer's `v2` is never given here. Each part keeps the
//! `Instant` it was written or renewed at, as each file kept its modified
//! time, so every reader keeps the bounds it had: a name is answered with
//! its age, and the reader decides ([`pai_msgs::known::FRESH`]). The
//! changes are the files' own, made at once: no reader ever sees half of
//! one, so the order the files were written in (the name before the face,
//! the held mark before the name) no longer matters.
use pai_msgs::known::{FRESH, KnownAnswer, KnownUnsure};
use std::time::Instant;

/// One name kept: the old `known` file's words and the face beside them.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    name: String,
    id: Option<String>,
    face: Option<String>,
    /// When it was written or last renewed.
    at: Instant,
}

impl Record {
    fn new(name: &str, id: Option<&str>, face: Option<&str>) -> Self {
        Self {
            name: name.to_owned(),
            id: id.map(str::to_owned),
            face: face.map(str::to_owned),
            at: Instant::now(),
        }
    }
}

/// The one known at the lamp, and the names that may be said.
#[derive(Debug, Default)]
pub struct KnownNow {
    /// The name of the one known at the lamp (the old `known`).
    record: Option<Record>,
    /// The one known held unsure, moved aside so no reader of the name sees
    /// them (the old `known-unsure`, [`Self::hold_unsure`]).
    unsure: Option<Record>,
    /// The held mark: the name kept by a hold, not matched (the old
    /// `known-held`, [`Self::mark_held`]).
    held: Option<Instant>,
    /// The names of those who said yes to being named (the old `tellable`).
    tellable: Vec<String>,
    /// Each change of `tellable` counted (the old file's modified time).
    names_rev: u64,
}

impl KnownNow {
    /// The name of the one known at the lamp, replaced whole, or nobody;
    /// and while speaking is judged their face's passing id, which goes
    /// with the name. With `PAI_MEMORY_STABLE_ID=on`, their memory id
    /// beside it. A let-go also ends an unsure hold and the held mark; a
    /// match or a print's keep decides an unsure hold and clears the held
    /// mark.
    pub fn keep(&mut self, name: Option<&str>, id: Option<&str>, face: Option<&str>) {
        self.record = name.map(|name| Record::new(name, id, face));
        self.unsure = None;
        self.held = None;
    }

    /// [`Self::keep`] for a name kept by a hold (`PAI_FACE_STICKY`): the
    /// held mark set and left in place.
    pub fn keep_held(&mut self, name: &str, id: Option<&str>, face: Option<&str>) {
        self.mark_held();
        self.record = Some(Record::new(name, id, face));
        self.unsure = None;
    }

    /// A check's named person: a real match with [`Self::keep`], a T7
    /// rematch (`rematched`) with [`Self::keep_held`], read and kept as
    /// theirs but never a forget, correction or rule (Friday's P1 on #7933).
    /// Nobody: let go.
    pub fn keep_found(
        &mut self,
        name: Option<&str>,
        id: Option<&str>,
        face: Option<&str>,
        rematched: bool,
    ) {
        match name {
            Some(name) if rematched => self.keep_held(name, id, face),
            _ => self.keep(name, id, face),
        }
    }

    /// An unsure check (`who::Unprinted::Unsure`, #5738): the name and its
    /// face move aside, so no reader of the name sees the one held; already
    /// unsure, renewed. Nobody known, nothing to hold.
    pub fn hold_unsure(&mut self) {
        if self.unsure.is_none() {
            let Some(record) = self.record.take() else {
                return;
            };
            self.unsure = Some(record);
        }
        if let Some(unsure) = self.unsure.as_mut() {
            unsure.at = Instant::now();
        }
    }

    /// Whether the one known is held unsure now ([`Self::hold_unsure`]).
    pub fn is_unsure(&self) -> bool {
        self.unsure.is_some()
    }

    /// The held face's passing id while unsure, for a print that keeps
    /// them on it.
    pub fn unsure_face(&self) -> Option<String> {
        self.unsure
            .as_ref()
            .and_then(|unsure| unsure.face.clone())
            .filter(|face| !face.is_empty())
    }

    /// A held check (a miss within the hold): the name and its face stay
    /// as they are, renewed now, so a reader keeps naming the one held
    /// until the hold lets them go (#7146).
    pub fn renew(&mut self) {
        if let Some(record) = self.record.as_mut() {
            record.at = Instant::now();
        }
    }

    /// The held mark set or renewed, with the name's renewal.
    pub fn mark_held(&mut self) {
        self.held = Some(Instant::now());
    }

    /// The names of those who said yes to being named, as they are now;
    /// counted only when they change (#4493).
    pub fn keep_tellable(&mut self, names: &[String]) {
        if self.tellable != names {
            self.tellable = names.to_vec();
            self.names_rev += 1;
        }
    }

    /// Whether each of `named`, memory ids, is still someone who said yes
    /// ([`pai_msgs::known::tellable_among`]), as the names are now.
    pub fn tellable_check(&self, named: &[String]) -> bool {
        pai_msgs::known::tellable_among(&self.tellable, named)
    }

    /// The answer to `{"known":true}` at `now`, in full: the voice's (and
    /// root's by hand). Each part with its age as of `now`.
    pub fn answer(&self, now: Instant) -> KnownAnswer {
        let age_ms = |at: Instant| {
            u64::try_from(now.saturating_duration_since(at).as_millis()).unwrap_or(u64::MAX)
        };
        KnownAnswer {
            name: self.record.as_ref().map(|record| record.name.clone()),
            id: self.record.as_ref().and_then(|record| record.id.clone()),
            face: self.record.as_ref().and_then(|record| record.face.clone()),
            held: self
                .held
                .is_some_and(|at| now.saturating_duration_since(at) < FRESH),
            unsure: self.unsure.as_ref().map(|unsure| KnownUnsure {
                name: unsure.name.clone(),
                id: unsure.id.clone(),
                face: unsure.face.clone(),
                age_ms: age_ms(unsure.at),
            }),
            v2: None,
            age_ms: self.record.as_ref().map(|record| age_ms(record.at)),
            names_rev: self.names_rev,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A match, its renewal, a let-go: the name and face together, aged
    /// from their last write; the held mark and an unsure hold end with a
    /// match or a let-go.
    #[test]
    fn the_one_known_is_kept_renewed_and_let_go_as_the_files_were() {
        let mut known = KnownNow::default();
        let now = Instant::now();
        assert_eq!(known.answer(now), KnownAnswer::default(), "nobody");
        known.keep(
            Some("Generated Person"),
            Some("p-0000000000000001"),
            Some("f3"),
        );
        let said = known.answer(Instant::now());
        assert_eq!(said.name.as_deref(), Some("Generated Person"));
        assert_eq!(said.id.as_deref(), Some("p-0000000000000001"));
        assert_eq!(said.face.as_deref(), Some("f3"));
        assert!(!said.held && said.unsure.is_none());
        let later = Instant::now() + Duration::from_secs(3);
        assert!(known.answer(later).age_ms.unwrap() >= 3_000, "aged");
        known.renew();
        assert!(
            known.answer(Instant::now()).age_ms.unwrap() < 1_000,
            "renewed"
        );
        // Held: the mark with the renewal, cleared by a match.
        known.mark_held();
        known.renew();
        assert!(known.answer(Instant::now()).held);
        assert!(!known.answer(Instant::now() + FRESH).held, "a stale mark");
        known.keep(Some("Generated Person"), None, None);
        assert!(!known.answer(Instant::now()).held, "a match clears it");
        assert_eq!(known.answer(Instant::now()).face, None, "no face given");
        known.keep_found(Some("Generated Person"), None, Some("f4"), true);
        assert!(known.answer(Instant::now()).held, "a rematch is held");
        known.keep(None, None, None);
        assert_eq!(known.answer(Instant::now()), KnownAnswer::default());
    }

    /// Unsure: the name moves aside, so no reader of the name sees it, with
    /// its face; renewed while unsure; a print's keep or a let-go decides.
    #[test]
    fn an_unsure_hold_moves_the_name_aside_until_a_print_decides() {
        let mut known = KnownNow::default();
        known.hold_unsure();
        assert!(!known.is_unsure(), "nobody known, nothing to hold");
        known.keep(Some("Generated Person"), None, Some("f3"));
        known.hold_unsure();
        assert!(known.is_unsure());
        let said = known.answer(Instant::now());
        assert_eq!((said.name, said.face, said.age_ms), (None, None, None));
        let unsure = said.unsure.expect("held aside");
        assert_eq!(unsure.name, "Generated Person");
        assert_eq!(unsure.face.as_deref(), Some("f3"));
        assert_eq!(known.unsure_face().as_deref(), Some("f3"));
        known.renew();
        assert!(
            known.is_unsure(),
            "a renewal of the name renews nothing aside"
        );
        known.hold_unsure();
        assert!(known.answer(Instant::now()).unsure.unwrap().age_ms < 1_000);
        known.keep(Some("Generated Person"), None, Some("f3"));
        assert!(!known.is_unsure(), "a print decides");
        assert_eq!(
            known.answer(Instant::now()).name.as_deref(),
            Some("Generated Person")
        );
        known.hold_unsure();
        known.keep(None, None, None);
        assert!(!known.is_unsure() && known.answer(Instant::now()).unsure.is_none());
    }

    /// The names that may be said change the count only when they change;
    /// a check is every one named among them, never an empty or unbounded
    /// one.
    #[test]
    fn the_names_that_may_be_said_are_counted_and_checked_without_a_name_out() {
        let mut known = KnownNow::default();
        let rev = |known: &KnownNow| known.answer(Instant::now()).names_rev;
        assert_eq!(rev(&known), 0);
        let names = vec!["Generated Person".to_owned()];
        known.keep_tellable(&names);
        assert_eq!(rev(&known), 1);
        known.keep_tellable(&names);
        assert_eq!(rev(&known), 1, "the same names: no change");
        let id = pai_msgs::known::person_id("Generated Person");
        assert!(known.tellable_check(std::slice::from_ref(&id)));
        assert!(!known.tellable_check(&[]));
        assert!(!known.tellable_check(&[pai_msgs::known::person_id("Other")]));
        known.keep_tellable(&[]);
        assert_eq!(rev(&known), 2, "taken back");
        assert!(!known.tellable_check(&[id]));
    }
}
