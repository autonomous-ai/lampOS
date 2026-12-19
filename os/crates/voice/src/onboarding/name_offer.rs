//! "Who you are"'s name confirmed on the phone (`PAI_FACE_ANGLES` and
//! `PAI_ONBOARDING_APP_LEADS` on, walk v1). As the walk says the heard
//! name back ([`who_words::READ_BACK`]), and only when the app said it can
//! reach the lamp's local link (the face photos' `face.capture.reach` for
//! this walk), the name is offered to the app: the offer's id goes on the
//! `onboarding/pending` heartbeat ([`pai_msgs::NameOffered`], never the
//! name), pai-cloud pushes `onboarding.name` `ready` with a local URL and
//! token, and the app fetches the name over the local link and answers
//! correct, wrong or a typed name. Whichever comes first wins: the app's
//! answer, a spoken yes or no, or [`pai_msgs::NAME_DECIDE_MS`] with
//! neither, which keeps the name (`timeout`). Without the app's reach the
//! walk is voice-only, as before.
//!
//! Two processes share it: the second route's worker answers the spoken
//! lines ([`spoken`]) and the voice's own process takes pai-cloud's lines
//! ([`app_line`]), runs the wait and says what the app's answer or the
//! wait decided ([`start`]), and puts the offers on the heartbeat
//! ([`heartbeat_now`]). Their one state, the walk's lines' turns among it,
//! is kept beside the walk's file (`<file>.who`, 0600) under a lock; the
//! name is in it only while asked. Logged by counts only, never the name.
use super::who_words::{self, Answer, Turns};
use crate::language::Language;
use pai_msgs::{
    MOST_NAME_TOLD, NAME_DECIDE_MS, NAME_EDIT_MS, NameAnswer, NameApp, NameOffered, NameState,
    typed_name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

/// How long the offers' events stay on the heartbeat after the step ended.
const TOLD_KEPT_MS: u64 = 60_000;
/// How often the voice's own process looks at the wait and the app's
/// answers.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether names are offered to the app in this process.
pub fn on() -> bool {
    super::face_angles::on() && super::app_leads::on() && !super::walk_v2::on()
}

/// The open offer: the name the app may fetch, until it is settled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Open {
    id: String,
    name: String,
    at: u64,
    /// Since when the owner edits the name on the phone: the wait is
    /// [`NAME_EDIT_MS`] from then, and no new hearing replaces the offer.
    #[serde(default)]
    editing: Option<u64>,
}

impl Open {
    /// When the wait runs out with no answer.
    fn due(&self) -> u64 {
        self.editing
            .map_or(self.at.saturating_add(NAME_DECIDE_MS), |since| {
                since.saturating_add(NAME_EDIT_MS)
            })
    }
}

/// What the app's answer took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// Settled to this state.
    Settled(NameState),
    /// The edit began: the wait is [`NAME_EDIT_MS`].
    Editing,
    /// The edit left: the 10 s again.
    Ready,
}

/// What the voice's own process says and notes for an offer the app or
/// the wait settled (a spoken answer's are the worker's own reply).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    /// The name kept: "who you are" done with it, [`who_words::NICE`].
    Nice(String),
    /// The name turned down: [`who_words::AGAIN`].
    Again,
    /// Turned down past the tries: the step `later`, [`who_words::LATER`].
    Later,
}

/// What an offer's state answers the app with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No offer open by that id: never one, settled, or voided.
    Stale,
    /// A typed answer with no usable name.
    BadName,
}

/// "Who you are"'s lines and its offers, as both processes share them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    #[serde(default)]
    turns: Turns,
    #[serde(default)]
    open: Option<Open>,
    #[serde(default)]
    told: VecDeque<NameOffered>,
    /// The app's last reach: the walk's id and whether it can see the
    /// lamp's local link.
    #[serde(default)]
    reach: Option<(u64, bool)>,
    #[serde(default)]
    effects: Vec<Effect>,
    /// Settled kept by an offer: the step ends with it, so the walk's
    /// lines answer nothing more until it does.
    #[serde(default)]
    confirmed: bool,
    #[serde(default)]
    ended_at: Option<u64>,
    /// The walk these lines and offers are of: another walk's line starts
    /// them anew (Mobile on #9839, 14 Dec: an old `confirmed` was pushed
    /// into the next walk, and its name check never offered).
    #[serde(default)]
    walk: Option<u64>,
}

impl Who {
    /// "Who you are" begun anew (a new walk, the app's start over, its
    /// `go who_you_are` or a redo): the open offer voided, the lines and
    /// every offer's event let go, so nothing old is pushed again. The
    /// app's reach and effects not yet done stay.
    pub fn reset(&mut self) {
        self.void();
        *self = Who {
            reach: self.reach,
            effects: std::mem::take(&mut self.effects),
            walk: self.walk,
            ..Who::default()
        };
    }

    /// The app's reach for `walk_id`; unreachable voids an open offer (the
    /// walk goes on by voice alone).
    pub fn set_reach(&mut self, walk_id: u64, reachable: bool) {
        self.reach = Some((walk_id, reachable));
        if !reachable {
            self.void();
        }
    }

    /// The walk's answer to the person's `line` while "who you are" is
    /// asked (`open`), as [`Turns::answer`], with the offer kept in step: a
    /// name said back is offered (`offering`, with the app's reach for
    /// `walk_id`) under the id `mint` makes, a yes or no settles the open
    /// one by voice. `None` once an offer settled the name kept, and with
    /// `open` false, which ends the step's state.
    #[allow(clippy::too_many_arguments)]
    pub fn spoken(
        &mut self,
        open: bool,
        line: &str,
        language: Option<Language>,
        (yes, no): (bool, bool),
        walk_id: Option<u64>,
        offering: bool,
        mint: impl FnOnce() -> String,
        now_ms: u64,
    ) -> Option<Answer> {
        if !open {
            self.end(now_ms);
            return None;
        }
        if walk_id.is_some() && walk_id != self.walk {
            self.reset();
            self.walk = walk_id;
        }
        if self.confirmed {
            return None;
        }
        let had = self.turns.said_back().is_some();
        let answer = self.turns.answer(line, language, yes, no);
        match &answer {
            Answer::Confirmed(_) => {
                if self.settle(NameState::Confirmed, "voice", now_ms).is_some() {
                    self.confirmed = true;
                }
            }
            Answer::ReadBack(name) => {
                // One offer stays until it is answered or its wait runs
                // out (Mobile on #9839, 14 Dec: replaced every 5.5 s): the
                // same name heard again, or any while the owner edits it,
                // keeps it and its wait.
                if !no
                    && self
                        .open
                        .as_ref()
                        .is_some_and(|open| open.editing.is_some() || same_name(&open.name, name))
                {
                    return Some(answer);
                }
                if had && no {
                    self.settle(NameState::AskingAgain, "voice", now_ms);
                } else {
                    self.void();
                }
                if offering && walk_id.is_some_and(|walk| self.reach == Some((walk, true))) {
                    self.offer(mint(), name, now_ms);
                }
            }
            Answer::Again | Answer::Later => {
                if had && self.turns.said_back().is_none() {
                    if no {
                        self.settle(NameState::AskingAgain, "voice", now_ms);
                    } else {
                        self.void();
                    }
                }
            }
        }
        Some(answer)
    }

    fn offer(&mut self, id: String, name: &str, now_ms: u64) {
        if self.ended_at.take().is_some() {
            self.told.clear();
        }
        self.open = Some(Open {
            id: id.clone(),
            name: name.to_owned(),
            at: now_ms,
            editing: None,
        });
        self.tell(NameOffered {
            offer_id: id,
            state: NameState::Ready,
            by: None,
            at: now_ms,
        });
    }

    fn tell(&mut self, told: NameOffered) {
        self.told.push_back(told);
        while self.told.len() > MOST_NAME_TOLD {
            self.told.pop_front();
        }
    }

    /// The open offer settled `state` by `by`, told: the offer, or `None`
    /// with none open.
    fn settle(&mut self, state: NameState, by: &str, now_ms: u64) -> Option<Open> {
        let open = self.open.take()?;
        self.tell(NameOffered {
            offer_id: open.id.clone(),
            state,
            by: Some(by.to_owned()),
            at: now_ms,
        });
        Some(open)
    }

    /// The open offer gone untold: its `ready` taken off the heartbeat, so
    /// pai-cloud lets its token go.
    fn void(&mut self) {
        if let Some(open) = self.open.take() {
            self.told.retain(|told| told.offer_id != open.id);
        }
    }

    /// The step over (ended, stopped, or the walk gone): the open offer
    /// voided, the lines' state let go; the offers' events stay on the
    /// heartbeat a minute, and effects not yet done are still done.
    pub fn end(&mut self, now_ms: u64) {
        self.void();
        self.turns = Turns::default();
        self.confirmed = false;
        if !self.told.is_empty() && self.ended_at.is_none() {
            self.ended_at = Some(now_ms);
        }
    }

    /// The open offer's name, for the app's fetch of offer `id`.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.open
            .as_ref()
            .filter(|open| open.id == id)
            .map(|open| open.name.as_str())
    }

    /// The app's `answer` to offer `id` (`typed`, its name): the state it
    /// settled, or why not.
    pub fn app(
        &mut self,
        id: &str,
        answer: NameAnswer,
        typed: Option<&str>,
        now_ms: u64,
    ) -> Result<Taken, Refused> {
        let Some(open) = self.open.as_mut().filter(|open| open.id == id) else {
            return Err(Refused::Stale);
        };
        match answer {
            NameAnswer::Editing => {
                open.editing = Some(now_ms);
                return Ok(Taken::Editing);
            }
            NameAnswer::EditingCancelled => {
                open.editing = None;
                open.at = now_ms;
                return Ok(Taken::Ready);
            }
            _ => {}
        }
        self.settle_app(answer, typed, now_ms)
    }

    fn settle_app(
        &mut self,
        answer: NameAnswer,
        typed: Option<&str>,
        now_ms: u64,
    ) -> Result<Taken, Refused> {
        match answer {
            NameAnswer::Editing | NameAnswer::EditingCancelled => Err(Refused::Stale),
            NameAnswer::Correct | NameAnswer::Typed => {
                let typed = match answer {
                    NameAnswer::Typed => Some(typed.and_then(typed_name).ok_or(Refused::BadName)?),
                    _ => None,
                };
                let open = self
                    .settle(NameState::Confirmed, "app", now_ms)
                    .ok_or(Refused::Stale)?;
                self.kept(typed.unwrap_or(open.name));
                Ok(Taken::Settled(NameState::Confirmed))
            }
            NameAnswer::Wrong => {
                self.settle(NameState::AskingAgain, "app", now_ms);
                self.effects.push(match self.turns.turned_down() {
                    Answer::Later => Effect::Later,
                    _ => Effect::Again,
                });
                Ok(Taken::Settled(NameState::AskingAgain))
            }
        }
    }

    fn kept(&mut self, name: String) {
        self.turns = Turns::default();
        self.confirmed = true;
        self.effects.push(Effect::Nice(name));
    }

    /// The wait at `now_ms`: an offer open [`NAME_DECIDE_MS`] with no
    /// answer keeps its name (`timeout`).
    pub fn tick(&mut self, now_ms: u64) {
        let due = self.open.as_ref().is_some_and(|open| now_ms >= open.due());
        if due && let Some(open) = self.settle(NameState::Confirmed, "timeout", now_ms) {
            self.kept(open.name);
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Whether an offer is open now.
    pub fn offering(&self) -> bool {
        self.open.is_some()
    }

    /// The offers' events for the heartbeat at `now_ms`.
    pub fn heartbeat(&self, now_ms: u64) -> Vec<NameOffered> {
        if self
            .ended_at
            .is_some_and(|ended| now_ms.saturating_sub(ended) > TOLD_KEPT_MS)
        {
            return Vec::new();
        }
        self.told.iter().cloned().collect()
    }
}

/// The voice's answer line to pai-cloud's `said` of a name: `{"name"}`
/// for a fetch, `{"state"}` for an answer taken, `{"error"}` otherwise.
pub fn answer_line(who: &mut Who, said: &NameApp, now_ms: u64) -> Value {
    match said {
        NameApp::NameGet { offer_id } => match who.name_of(offer_id) {
            Some(name) => json!({"name": name}),
            None => json!({"error": "stale"}),
        },
        NameApp::NameAnswer {
            offer_id,
            answer,
            name,
        } => match who.app(offer_id, *answer, name.as_deref(), now_ms) {
            Ok(Taken::Settled(state)) => json!({"state": state}),
            Ok(Taken::Editing) => json!({"state": "editing", "decide_in_ms": NAME_EDIT_MS}),
            Ok(Taken::Ready) => json!({"state": "ready", "decide_in_ms": NAME_DECIDE_MS}),
            Err(Refused::Stale) => json!({"error": "stale"}),
            Err(Refused::BadName) => json!({"error": "bad_name"}),
        },
    }
}

/// Whether two heard names are the same name: alike but for case and
/// spacing.
fn same_name(one: &str, other: &str) -> bool {
    let fold = |name: &str| {
        name.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    fold(one) == fold(other)
}

/// The shared state's file beside the walk's: `<file>.who`.
#[cfg(not(test))]
fn path() -> Option<std::path::PathBuf> {
    let file = super::file_from_environment()?;
    let mut name = file.into_os_string();
    name.push(".who");
    Some(name.into())
}

/// The state in this process alone: with the offers off (the lines'
/// turns as before), or when the file can't be used.
#[cfg(not(test))]
static HERE: std::sync::Mutex<Option<Who>> = std::sync::Mutex::new(None);

#[cfg(test)]
thread_local! {
    static TEST_WHO: std::cell::RefCell<Who> = std::cell::RefCell::new(Who::default());
}

/// `change` on the shared state, under its lock.
#[cfg(test)]
pub fn with<R>(change: impl FnOnce(&mut Who) -> R) -> R {
    TEST_WHO.with(|who| change(&mut who.borrow_mut()))
}

/// `change` on the shared state, under its lock: the file's with the
/// offers on, else this process's own.
#[cfg(not(test))]
pub fn with<R>(change: impl FnOnce(&mut Who) -> R) -> R {
    if on()
        && let Some(path) = path()
        && let Ok(file) = locked(&path)
    {
        return in_file(file, change);
    }
    let mut here = HERE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    change(here.get_or_insert_with(Who::default))
}

#[cfg(not(test))]
fn locked(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)?;
    Ok(file)
}

#[cfg(not(test))]
fn in_file<R>(mut file: std::fs::File, change: impl FnOnce(&mut Who) -> R) -> R {
    use std::io::{Read as _, Seek as _, Write as _};
    let mut text = String::new();
    let _ = file.read_to_string(&mut text);
    let mut who: Who = serde_json::from_str(&text).unwrap_or_default();
    let before = who.clone();
    let result = change(&mut who);
    if who != before
        && let Ok(text) = serde_json::to_vec(&who)
    {
        let written = file
            .set_len(0)
            .and_then(|()| file.rewind())
            .and_then(|()| file.write_all(&text));
        if let Err(error) = written {
            eprintln!(
                "pai-voice: onboarding: the name's state not kept: {}",
                error.kind()
            );
        }
    }
    result
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The walk's id, from the walk's file.
fn walk_id_of(file: &std::path::Path) -> Option<u64> {
    let bytes = std::fs::read(file).ok()?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()?
        .get("walk_id")?
        .as_u64()
}

/// The worker's answer to a spoken line ([`Who::spoken`]), offering the
/// name with the switches on.
pub fn spoken(
    open: bool,
    line: &str,
    language: Option<Language>,
    yes_no: (bool, bool),
    file: Option<&std::path::Path>,
) -> Option<Answer> {
    let offering = on();
    let walk_id = file.and_then(walk_id_of);
    let mut offered = false;
    let answer = with(|who| {
        let was = who.open.as_ref().map(|open| open.id.clone());
        let answer = who.spoken(
            open,
            line,
            language,
            yes_no,
            walk_id,
            offering,
            super::face_angles::mint,
            now_ms(),
        );
        offered = who
            .open
            .as_ref()
            .is_some_and(|open| Some(&open.id) != was.as_ref());
        answer
    });
    if offered {
        eprintln!("pai-voice: onboarding: the name said back is offered to the app");
    }
    answer
}

/// The app's reach for a walk, kept for its name offers.
pub fn reach(walk_id: u64, reachable: bool) {
    if on() {
        with(|who| who.set_reach(walk_id, reachable));
    }
}

/// pai-cloud's line of a name, answered.
pub fn app_line(said: &NameApp) -> Value {
    if !on() {
        return json!({"error": "not_understood"});
    }
    let answer = with(|who| answer_line(who, said, now_ms()));
    if let NameApp::NameAnswer { answer: given, .. } = said {
        eprintln!(
            "pai-voice: onboarding: the app answered the name offered: {given:?}, {}",
            if answer.get("state").is_some() {
                "taken"
            } else {
                "refused"
            }
        );
    }
    answer
}

/// "Who you are" begun anew ([`Who::reset`]).
pub fn reset() {
    if on() {
        with(Who::reset);
    }
}

/// The step stopped from the app: the open offer voided.
pub fn stopped() {
    if on() {
        with(|who| who.end(now_ms()));
    }
}

/// The offers' events for the voice's heartbeat; none with the switches
/// off.
pub fn heartbeat_now() -> Vec<NameOffered> {
    if !on() {
        return Vec::new();
    }
    with(|who| who.heartbeat(now_ms()))
}

/// With the switches on, a thread of the voice's own process that runs
/// each offer's wait, voids it once "who you are" is no longer asked, and
/// says and notes what the app's answer or the wait decided.
pub fn start() {
    if !on() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("name-offer".into())
        .spawn(|| {
            loop {
                std::thread::sleep(LOOK_EVERY);
                let file = super::file_from_environment();
                let effects = with(|who| {
                    if who.offering()
                        && !file.as_deref().is_some_and(|file| {
                            super::who_you_are_asked(file, super::installed_order())
                        })
                    {
                        eprintln!("pai-voice: onboarding: the name offered is void: the step is no longer asked");
                        who.end(now_ms());
                    }
                    who.tick(now_ms());
                    who.take_effects()
                });
                for effect in effects {
                    perform(file.as_deref(), effect);
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("pai-voice: onboarding: the name offers have no thread: {error}");
    }
}

fn perform(file: Option<&std::path::Path>, effect: Effect) {
    let language = crate::language::at_start();
    match effect {
        Effect::Nice(name) => {
            eprintln!(
                "pai-voice: onboarding: the name offered is kept ({} words): the step ends with it",
                name.split_whitespace().count()
            );
            if let Some(file) = file {
                super::name_confirmed(file, &name);
            }
            super::face_angles::say_text(&who_words::line(language, who_words::NICE, &name));
        }
        Effect::Again => {
            eprintln!("pai-voice: onboarding: the app turned the name down: asked again");
            super::face_angles::say_text(&who_words::line(language, who_words::AGAIN, ""));
        }
        Effect::Later => {
            eprintln!(
                "pai-voice: onboarding: the app turned the name down past the tries: the step ends later"
            );
            if let Some(file) = file {
                super::name_not_given(file);
            }
            super::face_angles::say_text(&who_words::line(language, who_words::LATER, ""));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALK: u64 = 1_796_713_717_327;
    const ID: &str = "f3a9c2d4e5b60718";
    const NEXT: &str = "0123456789abcdef";

    fn reached() -> Who {
        let mut who = Who::default();
        who.set_reach(WALK, true);
        who
    }

    fn line(who: &mut Who, said: &str, yes_no: (bool, bool), id: &str, now: u64) -> Option<Answer> {
        who.spoken(
            true,
            said,
            None,
            yes_no,
            Some(WALK),
            true,
            || id.to_owned(),
            now,
        )
    }

    fn states(who: &Who) -> Vec<(String, NameState, Option<String>)> {
        who.heartbeat(0)
            .into_iter()
            .map(|told| (told.offer_id, told.state, told.by))
            .collect()
    }

    /// A name said back is offered, its name fetched by the offer's id
    /// alone; the app's correct keeps it, said NICE by the voice's own
    /// process; later answers are refused.
    #[test]
    fn offer_then_correct() {
        let mut who = reached();
        assert_eq!(
            line(&mut who, "My name is Walter", (false, false), ID, 0),
            Some(Answer::ReadBack("Walter".into()))
        );
        assert_eq!(states(&who), [(ID.into(), NameState::Ready, None)]);
        assert_eq!(who.name_of(ID), Some("Walter"));
        assert_eq!(who.name_of(NEXT), None);
        assert_eq!(
            who.app(ID, NameAnswer::Correct, None, 3_000),
            Ok(Taken::Settled(NameState::Confirmed))
        );
        assert_eq!(who.take_effects(), [Effect::Nice("Walter".into())]);
        assert_eq!(
            states(&who)[1],
            (ID.into(), NameState::Confirmed, Some("app".into()))
        );
        // Stale: refused, nothing changes.
        assert_eq!(
            who.app(ID, NameAnswer::Wrong, None, 3_100),
            Err(Refused::Stale)
        );
        assert_eq!(who.name_of(ID), None);
        assert!(who.take_effects().is_empty());
        // The walk's lines answer nothing more until the step ends.
        assert_eq!(line(&mut who, "yes", (true, false), NEXT, 3_200), None);
        // No name in any event.
        let text = serde_json::to_string(&who.heartbeat(0)).unwrap();
        assert!(!text.contains("Walter"), "{text}");
    }

    #[test]
    fn typed_name_is_the_name() {
        let mut who = reached();
        line(&mut who, "Tom", (false, false), ID, 0);
        assert_eq!(
            who.app(ID, NameAnswer::Typed, Some("   "), 1_000),
            Err(Refused::BadName)
        );
        assert_eq!(
            who.app(ID, NameAnswer::Typed, Some("  Thomas Nguyen "), 1_000),
            Ok(Taken::Settled(NameState::Confirmed))
        );
        assert_eq!(who.take_effects(), [Effect::Nice("Thomas Nguyen".into())]);
        assert_eq!(
            states(&who)[1],
            (ID.into(), NameState::Confirmed, Some("app".into()))
        );
    }

    /// Wrong asks again, as a spoken no, counting toward the tries; the
    /// next heard name has a new offer.
    #[test]
    fn wrong_asks_again_and_the_next_name_is_a_new_offer() {
        let mut who = reached();
        line(&mut who, "Tom", (false, false), ID, 0);
        assert_eq!(
            who.app(ID, NameAnswer::Wrong, None, 1_000),
            Ok(Taken::Settled(NameState::AskingAgain))
        );
        assert_eq!(who.take_effects(), [Effect::Again]);
        assert_eq!(who.name_of(ID), None);
        // A yes now confirms nothing: the name was turned down.
        assert_eq!(
            line(&mut who, "yes", (true, false), NEXT, 1_500),
            Some(Answer::Again)
        );
        assert_eq!(
            line(&mut who, "Tim", (false, false), NEXT, 2_000),
            Some(Answer::ReadBack("Tim".into()))
        );
        assert_eq!(who.name_of(NEXT), Some("Tim"));
        // The third try ends it later.
        assert_eq!(
            who.app(NEXT, NameAnswer::Wrong, None, 3_000),
            Ok(Taken::Settled(NameState::AskingAgain))
        );
        assert_eq!(who.take_effects(), [Effect::Later]);
        let told = states(&who);
        assert_eq!(
            told,
            [
                (ID.into(), NameState::Ready, None),
                (ID.into(), NameState::AskingAgain, Some("app".into())),
                (NEXT.into(), NameState::Ready, None),
                (NEXT.into(), NameState::AskingAgain, Some("app".into())),
            ]
        );
    }

    #[test]
    fn no_answer_in_ten_seconds_keeps_the_name() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 5_000);
        who.tick(5_000 + NAME_DECIDE_MS - 1);
        assert!(who.offering());
        who.tick(5_000 + NAME_DECIDE_MS);
        assert!(!who.offering());
        assert_eq!(who.take_effects(), [Effect::Nice("Lan".into())]);
        assert_eq!(
            states(&who)[1],
            (ID.into(), NameState::Confirmed, Some("timeout".into()))
        );
        assert_eq!(
            who.app(ID, NameAnswer::Correct, None, 20_000),
            Err(Refused::Stale)
        );
    }

    /// A spoken yes first: confirmed by voice, the worker's own reply
    /// (no effect here); the app's answer after it is refused.
    #[test]
    fn a_spoken_yes_beats_the_app() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        assert_eq!(
            line(&mut who, "yes", (true, false), NEXT, 2_000),
            Some(Answer::Confirmed("Lan".into()))
        );
        assert!(who.take_effects().is_empty());
        assert_eq!(
            states(&who)[1],
            (ID.into(), NameState::Confirmed, Some("voice".into()))
        );
        assert_eq!(
            who.app(ID, NameAnswer::Wrong, None, 2_100),
            Err(Refused::Stale)
        );
        who.tick(NAME_DECIDE_MS + 1);
        assert!(who.take_effects().is_empty());
        // A spoken no to another offer: asking again by voice.
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        assert_eq!(
            line(&mut who, "no", (false, true), NEXT, 1_000),
            Some(Answer::Again)
        );
        assert_eq!(
            states(&who)[1],
            (ID.into(), NameState::AskingAgain, Some("voice".into()))
        );
    }

    /// The step ended (or the walk stopped): the open offer is void, its
    /// `ready` gone from the heartbeat, fetch and answers refused.
    #[test]
    fn the_steps_end_voids_the_offer() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        who.end(1_000);
        assert_eq!(who.name_of(ID), None);
        assert_eq!(
            who.app(ID, NameAnswer::Correct, None, 1_100),
            Err(Refused::Stale)
        );
        assert!(who.heartbeat(1_100).is_empty());
        who.tick(NAME_DECIDE_MS + 1);
        assert!(who.take_effects().is_empty());
        // A line with the step no longer asked voids it too.
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        assert_eq!(
            who.spoken(
                false,
                "yes",
                None,
                (true, false),
                Some(WALK),
                true,
                || NEXT.into(),
                500
            ),
            None
        );
        assert_eq!(who.name_of(ID), None);
    }

    /// No reach, an unreachable app, or another walk's reach: voice-only,
    /// exactly the lines as before, nothing offered or told.
    #[test]
    fn an_unreachable_app_gets_no_offer() {
        for reach in [None, Some((WALK, false)), Some((WALK + 1, true))] {
            let mut who = Who::default();
            if let Some((walk, reachable)) = reach {
                who.set_reach(walk, reachable);
            }
            assert_eq!(
                line(&mut who, "Lan", (false, false), ID, 0),
                Some(Answer::ReadBack("Lan".into()))
            );
            assert!(!who.offering());
            who.tick(NAME_DECIDE_MS * 2);
            assert!(who.take_effects().is_empty());
            assert_eq!(
                line(&mut who, "yes", (true, false), NEXT, 1),
                Some(Answer::Confirmed("Lan".into()))
            );
            assert!(who.heartbeat(0).is_empty());
        }
        // The switch off (`offering` false) with a reach: nothing either.
        let mut who = reached();
        who.spoken(
            true,
            "Lan",
            None,
            (false, false),
            Some(WALK),
            false,
            || ID.into(),
            0,
        );
        assert!(!who.offering());
        // Reach turned false mid-offer voids it.
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        who.set_reach(WALK, false);
        assert!(!who.offering());
        assert!(who.heartbeat(0).is_empty());
    }

    #[test]
    fn the_app_lines_answer_by_offer() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        let get = NameApp::NameGet {
            offer_id: ID.into(),
        };
        assert_eq!(answer_line(&mut who, &get, 1), json!({"name": "Lan"}));
        let typed = NameApp::NameAnswer {
            offer_id: ID.into(),
            answer: NameAnswer::Typed,
            name: None,
        };
        assert_eq!(
            answer_line(&mut who, &typed, 2),
            json!({"error": "bad_name"})
        );
        let correct = NameApp::NameAnswer {
            offer_id: ID.into(),
            answer: NameAnswer::Correct,
            name: None,
        };
        assert_eq!(
            answer_line(&mut who, &correct, 3),
            json!({"state": "confirmed"})
        );
        assert_eq!(
            answer_line(&mut who, &correct, 4),
            json!({"error": "stale"})
        );
        assert_eq!(answer_line(&mut who, &get, 5), json!({"error": "stale"}));
    }

    /// Editing holds the wait a minute and keeps the offer through new
    /// hearings; leaving the edit gives the 10 s again from then.
    #[test]
    fn editing_holds_the_wait_and_the_offer() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        assert_eq!(
            who.app(ID, NameAnswer::Editing, None, 2_000),
            Ok(Taken::Editing)
        );
        who.tick(2_000 + NAME_DECIDE_MS);
        assert!(who.offering());
        // Another name heard meanwhile: the offer stays.
        line(&mut who, "Long", (false, false), NEXT, 5_000);
        assert_eq!(who.name_of(ID), Some("Lan"));
        who.tick(2_000 + NAME_EDIT_MS - 1);
        assert!(who.offering());
        who.tick(2_000 + NAME_EDIT_MS);
        assert_eq!(who.take_effects(), [Effect::Nice("Lan".into())]);
        // Leaving the edit: 10 s from then.
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        who.app(ID, NameAnswer::Editing, None, 1_000).unwrap();
        assert_eq!(
            who.app(ID, NameAnswer::EditingCancelled, None, 30_000),
            Ok(Taken::Ready)
        );
        who.tick(30_000 + NAME_DECIDE_MS - 1);
        assert!(who.offering());
        who.tick(30_000 + NAME_DECIDE_MS);
        assert!(!who.offering());
        // Editing a typed name then saving it settles it.
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        who.app(ID, NameAnswer::Editing, None, 1_000).unwrap();
        assert_eq!(
            who.app(ID, NameAnswer::Typed, Some("Lân"), 20_000),
            Ok(Taken::Settled(NameState::Confirmed))
        );
        assert_eq!(who.take_effects(), [Effect::Nice("Lân".into())]);
    }

    /// The same name heard again keeps the open offer and its wait.
    #[test]
    fn the_same_name_heard_again_keeps_the_offer() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        line(&mut who, " lan ", (false, false), NEXT, 5_500);
        assert_eq!(who.name_of(ID), Some("Lan"));
        assert_eq!(states(&who), [(ID.into(), NameState::Ready, None)]);
        who.tick(NAME_DECIDE_MS);
        assert_eq!(who.take_effects(), [Effect::Nice("Lan".into())]);
    }

    /// Begun anew (a redo, or another walk's line): nothing old stays on
    /// the heartbeat, and the name is offered again.
    #[test]
    fn a_redo_or_a_new_walk_offers_again_with_nothing_old() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        who.app(ID, NameAnswer::Correct, None, 1_000).unwrap();
        who.take_effects();
        assert_eq!(line(&mut who, "Lan", (false, false), NEXT, 2_000), None);
        who.reset();
        assert!(who.heartbeat(2_000).is_empty());
        assert_eq!(
            line(&mut who, "Lan", (false, false), NEXT, 3_000),
            Some(Answer::ReadBack("Lan".into()))
        );
        assert_eq!(states(&who), [(NEXT.into(), NameState::Ready, None)]);
        // Another walk's line: the old offers go.
        who.app(NEXT, NameAnswer::Correct, None, 4_000).unwrap();
        who.set_reach(WALK + 1, true);
        let answer = who.spoken(
            true,
            "Lan",
            None,
            (false, false),
            Some(WALK + 1),
            true,
            || ID.into(),
            5_000,
        );
        assert_eq!(answer, Some(Answer::ReadBack("Lan".into())));
        assert_eq!(states(&who), [(ID.into(), NameState::Ready, None)]);
    }

    /// The shared state round-trips whole through its file's JSON.
    #[test]
    fn the_state_survives_its_file() {
        let mut who = reached();
        line(&mut who, "Lan", (false, false), ID, 0);
        let text = serde_json::to_string(&who).unwrap();
        let back: Who = serde_json::from_str(&text).unwrap();
        assert_eq!(back, who);
        assert_eq!(serde_json::from_str::<Who>("{}").unwrap(), Who::default());
    }
}
