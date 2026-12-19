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
//!
//! A reader that must hear a change as soon as the file would have shown
//! it subscribes (`{"known_subscribe":true}`, [`Subscribers`]): the eyes
//! send it the answer at once, again as soon as any part changes or is
//! renewed, and at least every [`pai_msgs::known::SUBSCRIBE_HEARTBEAT`].
use pai_msgs::known::{FRESH, KnownAnswer, KnownUnsure, SUBSCRIBE_HEARTBEAT};
use std::time::Instant;

/// The most subscribers kept, each caller's share of them ([`Of::most`])
/// put together: a caller that subscribes past its own share (a buggy
/// pai-skills reconnecting in a loop) is refused, and never takes the
/// room the others keep.
pub const MOST_SUBSCRIBERS: usize = Of::Voice.most() + Of::Skills.most() + Of::ByHand.most();

/// Whose a subscription is, as the who socket's caller check named it
/// (`who_callers::Asker`): its share of the room, and how much it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// pai-voice: its few processes (three read today), with room for a
    /// restart's new ones before the old are dropped.
    Voice,
    /// pai-skills: its one subscription, and one for a restart.
    Skills,
    /// Root by hand (a person's check, the lamp kit's count).
    ByHand,
}

impl Of {
    /// The most subscribers of this caller kept at once.
    pub const fn most(self) -> usize {
        match self {
            Self::Voice => 5,
            Self::Skills => 2,
            Self::ByHand => 1,
        }
    }

    /// Whether it is told in full (`who_callers::known_in_full`): the
    /// skills are given the name, its id and its age alone
    /// ([`KnownAnswer::for_skills`]).
    pub fn in_full(self) -> bool {
        !matches!(self, Self::Skills)
    }
}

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
    /// Each change or renewal of any part counted: a subscriber is sent
    /// the answer again when it moves ([`Subscribers::turn`]).
    revision: u64,
    /// What who is known was at the last change, renewals aside, and when
    /// it changed (`pai_ipc::monotonic_us`).
    said: Option<Said>,
    changed_us: Option<u64>,
}

/// The parts of the answer a change is told by: not their ages.
type Said = (
    Option<(String, Option<String>, Option<String>)>,
    Option<(String, Option<String>, Option<String>)>,
    bool,
    u64,
);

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
        self.touched();
    }

    /// [`Self::keep`] for a name kept by a hold (`PAI_FACE_STICKY`): the
    /// held mark set and left in place.
    pub fn keep_held(&mut self, name: &str, id: Option<&str>, face: Option<&str>) {
        self.mark_held();
        self.record = Some(Record::new(name, id, face));
        self.unsure = None;
        self.touched();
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
        self.touched();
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
            self.touched();
        }
    }

    /// The held mark set or renewed, with the name's renewal.
    pub fn mark_held(&mut self) {
        self.held = Some(Instant::now());
        self.touched();
    }

    /// The names of those who said yes to being named, as they are now;
    /// counted only when they change (#4493).
    pub fn keep_tellable(&mut self, names: &[String]) {
        if self.tellable != names {
            self.tellable = names.to_vec();
            self.names_rev += 1;
            self.touched();
        }
    }

    /// After any change or renewal: counted, and when what is said changed
    /// (not only an age), its time taken.
    fn touched(&mut self) {
        self.revision += 1;
        let part = |record: &Option<Record>| {
            record
                .as_ref()
                .map(|record| (record.name.clone(), record.id.clone(), record.face.clone()))
        };
        let said = (
            part(&self.record),
            part(&self.unsure),
            self.held.is_some(),
            self.names_rev,
        );
        if self.said.as_ref() != Some(&said) {
            self.said = Some(said);
            self.changed_us = Some(pai_ipc::monotonic_us());
        }
    }

    /// Each change or renewal of any part, counted.
    pub fn revision(&self) -> u64 {
        self.revision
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
            changed_us: self.changed_us,
            names_rev: self.names_rev,
            rev: None,
        }
    }
}

/// One subscriber: its connection, written without waiting, and whose it
/// is.
#[derive(Debug)]
struct Subscriber<W> {
    out: W,
    of: Of,
}

/// Those subscribed to the one known (`{"known_subscribe":true}`), at most
/// [`MOST_SUBSCRIBERS`], each caller within its own share ([`Of::most`]).
/// Each is sent the answer as it subscribes, again at
/// the eyes' loop's next turn after any change or renewal
/// ([`KnownNow::revision`]), and at least every [`SUBSCRIBE_HEARTBEAT`].
/// A write never waits: one that can't be made whole at once (a subscriber
/// that stopped reading, one gone) drops that subscriber, who subscribes
/// again. Kept outside the socket's accepts: a subscription takes one
/// accept as it comes, never one after.
#[derive(Debug)]
pub struct Subscribers<W> {
    subscribed: Vec<Subscriber<W>>,
    sent_revision: u64,
    sent_at: Option<Instant>,
    /// Dropped since the eyes started, and refused for want of room.
    dropped: u64,
    refused: u64,
}

impl<W> Default for Subscribers<W> {
    fn default() -> Self {
        Self {
            subscribed: Vec::new(),
            sent_revision: 0,
            sent_at: None,
            dropped: 0,
            refused: 0,
        }
    }
}

impl<W: std::io::Write> Subscribers<W> {
    /// A new subscriber `of` a caller, sent the answer at once: kept, or
    /// given back when that caller's share is taken (to be answered busy).
    /// One whose first answer can't be written is dropped.
    pub fn add(&mut self, out: W, of: Of, known: &KnownNow, now: Instant) -> Result<(), W> {
        if self.of(of) >= of.most() {
            self.refused += 1;
            return Err(out);
        }
        let mut subscriber = Subscriber { out, of };
        if !send(&mut subscriber, known, now) {
            self.dropped += 1;
            return Ok(());
        }
        // The first one: what it was sent is what was last sent.
        if self.subscribed.is_empty() {
            self.sent_revision = known.revision();
            self.sent_at = Some(now);
        }
        self.subscribed.push(subscriber);
        Ok(())
    }

    /// One turn of the eyes' loop: every subscriber sent the answer when it
    /// changed or was renewed since the last send, or when the heartbeat is
    /// due.
    pub fn turn(&mut self, known: &KnownNow, now: Instant) {
        if self.subscribed.is_empty() {
            return;
        }
        let due = self
            .sent_at
            .is_none_or(|at| now.saturating_duration_since(at) >= SUBSCRIBE_HEARTBEAT);
        if known.revision() == self.sent_revision && !due {
            return;
        }
        self.sent_revision = known.revision();
        self.sent_at = Some(now);
        let before = self.subscribed.len();
        self.subscribed
            .retain_mut(|subscriber| send(subscriber, known, now));
        self.dropped += (before - self.subscribed.len()) as u64;
    }

    /// How many are subscribed now.
    pub fn len(&self) -> usize {
        self.subscribed.len()
    }

    /// How many of `of` are subscribed now.
    pub fn of(&self, of: Of) -> usize {
        self.subscribed
            .iter()
            .filter(|subscriber| subscriber.of == of)
            .count()
    }

    /// Whether none is.
    pub fn is_empty(&self) -> bool {
        self.subscribed.is_empty()
    }

    /// Dropped (a write that could not be made whole) and refused (no
    /// room) since the eyes started.
    pub fn dropped_and_refused(&self) -> (u64, u64) {
        (self.dropped, self.refused)
    }
}

/// One wait for who is known on the bus ([`pai_msgs::known::KNOWN_WAIT`]):
/// its call, kept until it is answered, whose it is, the count it was last
/// given, and since when it waits.
#[derive(Debug)]
struct Waiter<R> {
    call: R,
    of: Of,
    after: Option<u64>,
    since: Instant,
}

/// The waits for who is known on the eyes' bus service (`eyes/known`,
/// `{"known_wait":REV}`, #10152): the subscription's form there. A reader
/// keeps one call waiting and asks again as each is answered, so it hears
/// each change at the turn of the eyes' loop that made it, as a subscriber
/// did. At most [`MOST_SUBSCRIBERS`], each caller within its own share
/// ([`Of::most`]): a caller past it is given its call back, to be answered
/// busy. A wait is answered at once when the count it names is not the
/// eyes' own ([`KnownNow::revision`]; a first wait names none), at the
/// loop's next turn after any change or renewal, and at the latest a
/// [`SUBSCRIBE_HEARTBEAT`] after it came. Answering is the caller's
/// (`answer`): a call whose caller is gone is the bus's to drop.
#[derive(Debug)]
pub struct Waiters<R> {
    waiting: Vec<Waiter<R>>,
    refused: u64,
}

impl<R> Default for Waiters<R> {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
            refused: 0,
        }
    }
}

impl<R> Waiters<R> {
    /// A wait `of` a caller after the count `after`: answered at once when
    /// that is not the eyes' count, else kept; given back when that
    /// caller's share is taken (to be answered busy).
    pub fn add(
        &mut self,
        call: R,
        of: Of,
        after: Option<u64>,
        known: &KnownNow,
        now: Instant,
        answer: &mut impl FnMut(R, KnownAnswer),
    ) -> Result<(), R> {
        if after != Some(known.revision()) {
            answer(call, waited(of, known, now));
            return Ok(());
        }
        if self.of(of) >= of.most() {
            self.refused += 1;
            return Err(call);
        }
        self.waiting.push(Waiter {
            call,
            of,
            after,
            since: now,
        });
        Ok(())
    }

    /// One turn of the eyes' loop: each wait answered whose count is not the
    /// eyes' own now, or that has waited a heartbeat.
    pub fn turn(
        &mut self,
        known: &KnownNow,
        now: Instant,
        answer: &mut impl FnMut(R, KnownAnswer),
    ) {
        let revision = known.revision();
        let mut kept = Vec::with_capacity(self.waiting.len());
        for waiter in std::mem::take(&mut self.waiting) {
            if waiter.after != Some(revision)
                || now.saturating_duration_since(waiter.since) >= SUBSCRIBE_HEARTBEAT
            {
                answer(waiter.call, waited(waiter.of, known, now));
            } else {
                kept.push(waiter);
            }
        }
        self.waiting = kept;
    }

    /// Every wait answered now, whatever its count: before the bus's kept
    /// calls are let go.
    pub fn answer_all(
        &mut self,
        known: &KnownNow,
        now: Instant,
        answer: &mut impl FnMut(R, KnownAnswer),
    ) {
        for waiter in std::mem::take(&mut self.waiting) {
            answer(waiter.call, waited(waiter.of, known, now));
        }
    }

    /// How many wait now.
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Whether none does.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// How many of `of` wait now.
    pub fn of(&self, of: Of) -> usize {
        self.waiting.iter().filter(|waiter| waiter.of == of).count()
    }

    /// Refused (no room) since the eyes started.
    pub fn refused(&self) -> u64 {
        self.refused
    }
}

/// A wait's answer: the answer as `of` is told it, with the eyes' count.
fn waited(of: Of, known: &KnownNow, now: Instant) -> KnownAnswer {
    let answer = KnownAnswer {
        rev: Some(known.revision()),
        ..known.answer(now)
    };
    if of.in_full() {
        answer
    } else {
        answer.for_skills()
    }
}

/// One answer line to `subscriber`, whole or not at all: false when it
/// can't be written whole at once.
fn send<W: std::io::Write>(subscriber: &mut Subscriber<W>, known: &KnownNow, now: Instant) -> bool {
    let answer = known.answer(now);
    let answer = if subscriber.of.in_full() {
        answer
    } else {
        answer.for_skills()
    };
    let Ok(mut line) = serde_json::to_vec(&answer) else {
        return false;
    };
    line.push(b'\n');
    matches!(subscriber.out.write(&line), Ok(written) if written == line.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The bus's waits (#10152): answered at once for a count not the eyes'
    /// own, kept for their own, answered at the turn after a change or a
    /// heartbeat on, each caller within its share, the skills told their cut.
    #[test]
    fn a_wait_is_answered_at_a_change_or_a_heartbeat_and_kept_within_its_share() {
        let mut known = KnownNow::default();
        let mut waiters = Waiters::default();
        let start = Instant::now();
        let mut answered: Vec<(u32, KnownAnswer)> = Vec::new();
        // A first wait names no count: answered at once, with the count.
        waiters
            .add(1, Of::Voice, None, &known, start, &mut |call, said| {
                answered.push((call, said))
            })
            .unwrap();
        let rev = answered[0].1.rev;
        assert_eq!(rev, Some(known.revision()));
        // A wait on the eyes' own count is kept.
        for call in 2..7 {
            waiters
                .add(call, Of::Voice, rev, &known, start, &mut |call, said| {
                    answered.push((call, said))
                })
                .unwrap();
        }
        assert_eq!(waiters.len(), 5);
        // Past the voice's share: given back, to be answered busy.
        assert_eq!(
            waiters.add(7, Of::Voice, rev, &known, start, &mut |call, said| answered
                .push((call, said))),
            Err(7)
        );
        assert_eq!(waiters.refused(), 1);
        waiters
            .add(8, Of::Skills, rev, &known, start, &mut |call, said| {
                answered.push((call, said))
            })
            .unwrap();
        // No change, no heartbeat: nothing.
        waiters.turn(
            &known,
            start + Duration::from_millis(500),
            &mut |call, said| answered.push((call, said)),
        );
        assert_eq!(answered.len(), 1);
        // A change: every wait answered at the turn, the skills their cut.
        known.keep(Some("Ada"), Some("p1"), Some("f1"));
        waiters.turn(
            &known,
            start + Duration::from_millis(600),
            &mut |call, said| answered.push((call, said)),
        );
        assert_eq!(answered.len(), 7);
        assert!(waiters.is_empty());
        let (_, skills) = answered.iter().find(|(call, _)| *call == 8).unwrap();
        assert_eq!(skills.name.as_deref(), Some("Ada"));
        assert_eq!(skills.face, None);
        assert_eq!(skills.rev, Some(known.revision()));
        let (_, voice) = answered.iter().find(|(call, _)| *call == 2).unwrap();
        assert_eq!(voice.face.as_deref(), Some("f1"));
        // A wait on the new count waits a heartbeat at most.
        let rev = Some(known.revision());
        let at = start + Duration::from_secs(2);
        waiters
            .add(9, Of::ByHand, rev, &known, at, &mut |call, said| {
                answered.push((call, said))
            })
            .unwrap();
        waiters.turn(
            &known,
            at + Duration::from_millis(999),
            &mut |call, said| answered.push((call, said)),
        );
        assert_eq!(answered.len(), 7);
        waiters.turn(&known, at + SUBSCRIBE_HEARTBEAT, &mut |call, said| {
            answered.push((call, said))
        });
        assert_eq!(answered.len(), 8);
        // A count the eyes no longer have (a restart): answered at once.
        waiters
            .add(
                10,
                Of::Voice,
                Some(u64::MAX),
                &known,
                at,
                &mut |call, said| answered.push((call, said)),
            )
            .unwrap();
        assert_eq!(answered.len(), 9);
        // All answered before the bus lets its kept calls go.
        waiters
            .add(11, Of::Voice, rev, &known, at, &mut |call, said| {
                answered.push((call, said))
            })
            .unwrap();
        waiters.answer_all(&known, at, &mut |call, said| answered.push((call, said)));
        assert_eq!(answered.len(), 10);
        assert!(waiters.is_empty());
    }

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
        let answer = known.answer(Instant::now());
        assert_eq!(
            answer,
            KnownAnswer {
                changed_us: answer.changed_us,
                ..KnownAnswer::default()
            }
        );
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

    /// A subscriber's end, as the eyes write to it: every line it was sent,
    /// or, `full`, a socket whose buffer is full (nothing written).
    #[derive(Clone, Debug, Default)]
    struct End {
        lines: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
        full: std::rc::Rc<std::cell::Cell<bool>>,
    }

    impl std::io::Write for End {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.full.get() {
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            self.lines.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl End {
        fn answers(&self) -> Vec<KnownAnswer> {
            String::from_utf8(self.lines.borrow().clone())
                .unwrap()
                .lines()
                .map(|line| pai_msgs::known::known_answer(line).expect(line))
                .collect()
        }
    }

    /// A subscriber is sent the answer as it subscribes, again at the very
    /// next turn after a change or a renewal (a pass of the eyes' loop),
    /// nothing more until the heartbeat, then the heartbeat.
    #[test]
    fn a_subscriber_hears_each_change_at_the_next_turn_and_a_heartbeat_between() {
        let mut known = KnownNow::default();
        let mut subscribers = Subscribers::default();
        let end = End::default();
        let start = Instant::now();
        subscribers
            .add(end.clone(), Of::Voice, &known, start)
            .unwrap();
        assert_eq!(end.answers().len(), 1, "at once");
        subscribers.turn(&known, start);
        assert_eq!(end.answers().len(), 1, "no change, no heartbeat due");
        known.keep(Some("Generated Person"), None, Some("f3"));
        subscribers.turn(&known, start);
        let said = end.answers();
        assert_eq!(said.len(), 2, "the change at the next turn");
        assert_eq!(said[1].name.as_deref(), Some("Generated Person"));
        assert_eq!(said[1].face.as_deref(), Some("f3"));
        known.hold_unsure();
        subscribers.turn(&known, start);
        let said = end.answers();
        assert_eq!(said[2].name, None, "held unsure: nobody by name");
        assert!(said[2].unsure.is_some());
        known.keep(None, None, None);
        subscribers.turn(&known, start);
        assert_eq!(
            end.answers()[3],
            KnownAnswer {
                changed_us: end.answers()[3].changed_us,
                ..KnownAnswer::default()
            },
            "let go"
        );
        subscribers.turn(&known, start + SUBSCRIBE_HEARTBEAT / 2);
        assert_eq!(end.answers().len(), 4);
        subscribers.turn(&known, start + SUBSCRIBE_HEARTBEAT);
        assert_eq!(end.answers().len(), 5, "the heartbeat");
        assert_eq!(subscribers.len(), 1);
    }

    /// A forget lets go the one known as the eyes' loop does on its answer
    /// (`keep(None, None, None)`, main.rs): known fresh and held, or held
    /// unsure, an ask right after it is answered nobody, and a subscriber
    /// already there hears nobody at that same turn, with no camera frame
    /// between (Reviewer 3's HOLD on #10686).
    #[test]
    fn a_forget_lets_go_a_fresh_or_unsure_one_for_the_next_ask_and_a_subscriber_at_once() {
        for unsure in [false, true] {
            let mut known = KnownNow::default();
            let mut subscribers = Subscribers::default();
            known.keep(
                Some("Generated Person"),
                Some("p-0000000000000001"),
                Some("f3"),
            );
            if unsure {
                known.hold_unsure();
            } else {
                known.mark_held();
            }
            let start = Instant::now();
            let voice = End::default();
            let skills = End::default();
            subscribers
                .add(voice.clone(), Of::Voice, &known, start)
                .unwrap();
            subscribers
                .add(skills.clone(), Of::Skills, &known, start)
                .unwrap();
            let before = voice.answers();
            assert_eq!(before.len(), 1);
            assert!(
                before[0].name.is_some() != before[0].unsure.is_some(),
                "known before the forget (unsure: {unsure})"
            );
            // The forget, and no look after it.
            known.keep(None, None, None);
            let asked = known.answer(start);
            assert_eq!(
                asked,
                KnownAnswer {
                    changed_us: asked.changed_us,
                    names_rev: asked.names_rev,
                    ..KnownAnswer::default()
                },
                "an ask right after the forget (unsure: {unsure})"
            );
            assert_eq!(asked.for_skills().name, None);
            // The same turn, no heartbeat due: each subscriber hears nobody.
            subscribers.turn(&known, start);
            for (end, of) in [(&voice, "voice"), (&skills, "skills")] {
                let said = end.answers();
                assert_eq!(said.len(), 2, "{of} hears it at once (unsure: {unsure})");
                let last = &said[1];
                assert_eq!(
                    (
                        last.name.as_deref(),
                        last.id.as_deref(),
                        last.unsure.is_some(),
                        last.held
                    ),
                    (None, None, false, false),
                    "{of} (unsure: {unsure})"
                );
            }
        }
    }

    /// A renewal is sent (its age is new) but is no change of who is known:
    /// the change's time stays the last change's.
    #[test]
    fn a_renewal_is_sent_but_is_no_change() {
        let mut known = KnownNow::default();
        known.keep(Some("Generated Person"), None, None);
        let changed = known.answer(Instant::now()).changed_us;
        assert!(changed.is_some());
        let revision = known.revision();
        known.renew();
        assert!(known.revision() > revision, "sent again");
        assert_eq!(known.answer(Instant::now()).changed_us, changed);
        known.keep(Some("Generated Person"), None, None);
        assert_eq!(
            known.answer(Instant::now()).changed_us,
            changed,
            "the same name kept again"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
        known.keep(Some("Other Person"), None, None);
        assert!(known.answer(Instant::now()).changed_us > changed);
    }

    /// A subscriber whose socket can't take a whole line at once is dropped,
    /// never waited for; past the bound, a new one is refused; the skills'
    /// subscriber is sent the name, id and age alone.
    #[test]
    fn a_slow_subscriber_is_dropped_and_the_bound_holds() {
        let mut known = KnownNow::default();
        known.keep(Some("Generated Person"), None, Some("f3"));
        let now = Instant::now();
        let mut subscribers = Subscribers::default();
        let slow = End::default();
        subscribers
            .add(slow.clone(), Of::Voice, &known, now)
            .unwrap();
        let skills = End::default();
        subscribers
            .add(skills.clone(), Of::Skills, &known, now)
            .unwrap();
        assert_eq!(skills.answers()[0].face, None, "never the face");
        assert_eq!(
            skills.answers()[0].name.as_deref(),
            Some("Generated Person")
        );
        slow.full.set(true);
        known.renew();
        subscribers.turn(&known, now);
        assert_eq!(subscribers.len(), 1, "the slow one dropped");
        assert_eq!(subscribers.dropped_and_refused(), (1, 0));
    }

    /// The reviewer's P3 on 50c007f675: each caller is held to its own
    /// share. A pai-skills that subscribes again and again is refused past
    /// its two and never takes the voice's room: the voice still gets all
    /// five of its own, and root by hand its one. Past its share the voice
    /// is refused too, and the skills keep theirs. A dropped subscription
    /// gives its caller the room back.
    #[test]
    fn each_caller_is_held_to_its_own_share_and_the_voice_keeps_its_room() {
        let mut known = KnownNow::default();
        known.keep(Some("Generated Person"), None, Some("f3"));
        let now = Instant::now();
        let mut subscribers = Subscribers::default();
        let mut skills = Vec::new();
        for _ in 0..10 {
            let end = End::default();
            if subscribers
                .add(end.clone(), Of::Skills, &known, now)
                .is_ok()
            {
                skills.push(end);
            }
        }
        assert_eq!(subscribers.of(Of::Skills), Of::Skills.most());
        assert_eq!(subscribers.dropped_and_refused(), (0, 10 - 2));
        for _ in 0..Of::Voice.most() {
            subscribers
                .add(End::default(), Of::Voice, &known, now)
                .unwrap();
        }
        subscribers
            .add(End::default(), Of::ByHand, &known, now)
            .unwrap();
        assert_eq!(subscribers.len(), MOST_SUBSCRIBERS);
        assert_eq!(MOST_SUBSCRIBERS, 8);
        assert!(
            subscribers
                .add(End::default(), Of::Voice, &known, now)
                .is_err()
        );
        assert!(
            subscribers
                .add(End::default(), Of::ByHand, &known, now)
                .is_err()
        );
        assert!(
            subscribers
                .add(End::default(), Of::Skills, &known, now)
                .is_err()
        );
        assert_eq!(subscribers.of(Of::Voice), Of::Voice.most());
        // One of the skills' goes (gone, or too slow): its room is theirs again.
        skills[0].full.set(true);
        known.renew();
        subscribers.turn(&known, now);
        assert_eq!(subscribers.of(Of::Skills), 1);
        subscribers
            .add(End::default(), Of::Skills, &known, now)
            .unwrap();
        assert_eq!(subscribers.len(), MOST_SUBSCRIBERS);
    }

    /// The same on a real socket, as the eyes keep one: a reader that stops
    /// reading fills its buffer and is dropped, the eyes never waiting on
    /// it; one gone is dropped at the next send.
    #[test]
    fn a_reader_that_stops_reading_or_goes_is_dropped_without_a_wait() {
        let mut known = KnownNow::default();
        known.keep(Some("Generated Person"), None, Some("f3"));
        let mut subscribers = Subscribers::default();
        let (eyes_end, stopped) = std::os::unix::net::UnixStream::pair().unwrap();
        eyes_end.set_nonblocking(true).unwrap();
        subscribers
            .add(eyes_end, Of::Voice, &known, Instant::now())
            .unwrap();
        let began = Instant::now();
        let mut turns = 0;
        while !subscribers.is_empty() && turns < 1_000_000 {
            known.renew();
            subscribers.turn(&known, Instant::now());
            turns += 1;
        }
        assert!(subscribers.is_empty(), "still kept after {turns} turns");
        assert!(began.elapsed() < Duration::from_secs(5));
        drop(stopped);
        let (eyes_end, gone) = std::os::unix::net::UnixStream::pair().unwrap();
        eyes_end.set_nonblocking(true).unwrap();
        subscribers
            .add(eyes_end, Of::Skills, &known, Instant::now())
            .unwrap();
        drop(gone);
        known.renew();
        subscribers.turn(&known, Instant::now());
        assert!(subscribers.is_empty());
        assert_eq!(subscribers.dropped_and_refused(), (2, 0));
    }
}
