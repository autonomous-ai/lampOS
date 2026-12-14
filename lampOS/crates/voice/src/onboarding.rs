//! The first five minutes (`docs/onboarding.md`, #841): the lamp walks its
//! new person through where to sit, their name and face, and a few
//! preferences, one step at a time.
//!
//! The installed skill owns the order and words; the runner owns timing. Every line is the
//! model's, from a written note per step, begun only when the lamp is at
//! rest and someone is in front of it. A step the model leads ends when the
//! model calls [`STEP`]; the provider worker writes that into a small
//! mailbox file beside the onboarding file, and only the runner writes the
//! onboarding file itself. "Where you sit" is ended by what the eyes
//! measure, and "touch" by Controls' head-pad event on the bus. The steps
//! other builders own are placeholders: recorded as not available, not
//! spoken, and passed over.
//!
//! Off unless `LAMP_ONBOARDING=on` and `LAMP_ONBOARDING_FILE` names an
//! absolute path: then nothing here runs, no function is declared and no
//! file is read or written.
pub(crate) mod app_leads;
#[cfg(test)]
mod explicit_start_tests;
pub mod face_angles;
pub(crate) mod forget;
pub(crate) mod giving_way;
pub(crate) mod hardware;
pub(crate) mod harness_line;
mod in_language;
pub(crate) mod learn_later;
pub(crate) mod name_offer;
#[cfg(test)]
pub(crate) mod legacy_words;
pub(crate) mod near;
pub(crate) mod privacy;
pub(crate) mod reconcile;
pub mod required_face;
pub(crate) mod required_face_flow;
pub mod skill;
pub(crate) mod storage;
pub(crate) mod walk_v2;
pub(crate) mod who_words;

/// Initial mailbox/storage settling time. App progress is published only
/// when the current ask reaches accepted speaker playback, not while queued.
const ASKED_LEAD_US: u64 = 1_500_000;
/// The app's progress save cannot hold the first spoken line indefinitely.
const ASKED_STORAGE_WAIT_US: u64 = 5_000_000;
#[cfg(test)]
pub(crate) use legacy_words::*;
#[cfg(test)]
const OFFER_EVERY_S: u64 = 86_400;

use crate::wire::PrivacyReceipt;
use lamp_gemini::{Tool, ToolCall};
use lamp_turn_owner::BootId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const ENVIRONMENT: &str = "LAMP_ONBOARDING";
pub const FILE_ENVIRONMENT: &str = "LAMP_ONBOARDING_FILE";
const PRODUCT_SETUP_DONE: &str = "/var/lib/lampos-setup/done";
/// `on`: a step the model ends is nudged to report itself once answered,
/// "who you are" falls back to the name heard, and "where you sit" takes a
/// steady face after its guide while the head moves (row 10 try 4 on
/// lamp-52e6). Off: the walk as before.
/// How long "who you are" waits, after the latest yes following the name
/// (the face question's, as a rule), for the face to be saved before it ends
/// done with the name only, once [`START_QUIET_US`] has been quiet. The model calls
/// `remember_my_face` in its answer to that yes, a few seconds on, and the
/// eyes answer in about 1.7 s (lamp-29e7): well inside it, so the step is
/// never done before a face that is being saved is kept (the lead's merge
/// condition on #1711).
const FACE_SAVE_WAIT_US: u64 = 15_000_000;
/// How long "who you are" waits, after the name and the latest words
/// either side said since, for a yes or a save when none comes: a face
/// already known is never asked or saved (lamp-52e6, 6 Nov 13:45, a redo:
/// the model said "I know you now" and the walk was silent). Then it ends
/// done with the name only, once [`START_QUIET_US`] has been quiet. Twice
/// the face wait, so a question about the face still gets its answer.
const NAME_WAIT_US: u64 = 2 * FACE_SAVE_WAIT_US;

/// How long "who you are" stays open for a setup face save the voice holds
/// for the yes to its read-back ([`face_save_held`], #5415): as long as the
/// voice holds it (`second_provider::HELD_SAVE_FOR`). The face wait above
/// does not end the step meanwhile: on Fifth's A/B runs (5 Nov) it closed
/// 15 s after the read-back while the yes came 13.4 s after the close.
pub(crate) const FACE_SAVE_HELD_US: u64 = 45_000_000;
/// A held face save let go before its yes ([`face_save_let_go`]): "who you
/// are" closes no later than this after the let-go, once quiet, unless the
/// person answers the lamp's retry meanwhile. The lamp's "Look toward me and
/// say it again" comes about 10 s after the let-go, and the face wait from
/// its words alone closed the step about 25 s after it (Fifth's row 6 on
/// 10441, #5139); the bar is 20 s.
const LET_GO_CLOSE_US: u64 = 20_000_000;

pub const NUDGE_ENVIRONMENT: &str = "LAMP_ONBOARDING_NUDGE";
/// The walk's done line also names a few things to try first, once per
/// setup, with `on` exactly (#5316, first customers' stage 2 on #5296);
/// off, the done line is as before.
pub const FIRST_TRIES_ENVIRONMENT: &str = "LAMP_ONBOARDING_FIRST_TRIES";
/// The provider worker's flag: the onboarding file, whose mailbox it writes.
pub const FLAG: &str = "--onboarding-file";
pub const STEP: &str = "setup_step";
pub const REDO: &str = "redo_setup";
/// `redo_setup`'s step for the whole walk again: the person asked for all of it.
pub const REDO_ALL: &str = "all";

/// A step begins after this much quiet.
const START_QUIET_US: u64 = 3_000_000;
/// "Where you sit": the framing must hold this long ...
const HOLD_US: u64 = 3_000_000;
/// ... and is given up on after this long, with a word on what to do later.
const SIT_GIVE_UP_US: u64 = 60_000_000;
/// A walk not yet begun (#5931): no face this long after the voice's first
/// tick, the lamp invites the person once ([`INVITE`]).
const INVITE_AFTER_US: u64 = 20_000_000;
/// A walk not yet begun (#5931): the head is held up, looking, this long
/// from the voice's first tick, so a lamp folded at rest after a reset sees
/// the person who set it up; then it rests as before and a call opens it.
const RISE_US: u64 = 80_000_000;
/// The walk's invite when nobody is in view as it begins (#5931, the lead's
/// words), said once per voice start.
pub(crate) const INVITE: &str = "(Say only this, nothing before or after it: \"Hi! I'm your lamp. \
     Come sit in front of me, and we'll get to know each other.\")";
/// The first update after setup holds the walk's beginning (#6284), with
/// `on` exactly: while setup's first-update file
/// ([`lamp_msgs::FIRST_UPDATE_FILE`]) is there and owed, a walk not yet
/// begun waits, and says [`FIRST_UPDATE_LINE`] once if lamp-update says it
/// is fetching a build. Off, the walk is as before.
pub const FIRST_UPDATE_ENVIRONMENT: &str = "LAMP_FIRST_UPDATE";
/// The first-update file is looked at no more often than this.
const FIRST_UPDATE_LOOK_US: u64 = 1_000_000;
/// The walk's own line while a build with changes is fetched for the first
/// update (#6284), said once per file, in the owner's language.
pub(crate) const FIRST_UPDATE_LINE: &str = "(Say only this, nothing before or after it: \"I'm updating my software first. \
     This takes a few minutes.\")";
/// The walk's own line once that first update has switched the lamp to its
/// new build (#6284, the owner's ask on 11 Nov: say when it is done), said
/// once per file, just before the walk begins.
pub(crate) const FIRST_UPDATE_DONE_LINE: &str = "(Say only this, nothing before or after it: \"My software update is finished, and I'm ready now.\")";
/// What the lamp says to a person who talks to it while the first update
/// holds the walk (#6284, the owner's ask on 12 Nov): no chat, only this,
/// in the owner's language.
pub(crate) const FIRST_UPDATE_WAIT_LINE: &str = "(Say only this, nothing before or after it: \"I'm still updating my software. Please wait a moment, I'll be ready soon.\")";
/// How long the walk waits, once the update is done, for a quiet moment to
/// say [`FIRST_UPDATE_DONE_LINE`]; past it the walk begins without it.
const FIRST_UPDATE_DONE_WAIT_US: u64 = 15_000_000;
/// One word on how to move the lamp, after this much quiet.
const GUIDE_EVERY_US: u64 = 8_000_000;
/// A step the model leads and never reports has failed after this long,
/// once the room has been quiet for [`TIMED_OUT_QUIET_US`].
const STEP_GIVE_UP_US: u64 = 90_000_000;
/// "Who you are", with the nudge on: the name heard is asked back no
/// sooner than this after the nudge, so an answer on the face can come.
const ASK_BACK_AFTER_US: u64 = 10_000_000;
const TIMED_OUT_QUIET_US: u64 = 20_000_000;
/// "Preferences"' hello question waits for the model's answer to the quiet
/// hours to be said first, and no longer than this after the line was heard
/// when the model says nothing: the hello is to come within 8 s of the
/// person's line (the lead, lamp-52e6 on 29 Oct: ~15 s).
const HELLO_WAIT_US: u64 = 5_000_000;
/// Nobody in front of the lamp this long: the step being led is dropped and
/// asked again when someone is back.
const GONE_US: u64 = 30_000_000;
/// The mailbox is looked at this often.
const READ_EVERY_US: u64 = 500_000;
/// The near face, as the hello counts it (`speak_up`), and how far from the
/// middle of the picture its centre may be (-1 to 1 across and down).
const NEAR: f32 = 0.14;
/// A seated person a lamp looks up at is a little high in its picture: the
/// lead's chair at about 1 m gave y -0.26 (row 10, 21 October). A
/// calibration knob, not a law.
const MIDDLE: f32 = 0.35;
/// "Where you sit": a face off the middle is looked at (the body's gaze)
/// this long before the person is asked to turn the lamp.
const LOOK_FIRST_US: u64 = 5_000_000;
/// "Where you sit" after its guide, with the nudge on: how far a face's
/// centre may wander and still be held.
const STEADY: f32 = 0.1;
/// "Where you sit", with the nudge on: the walk begins only once a face
/// at least [`NEAR`] has stayed this long, so someone passing far behind
/// an empty seat does not start it (row 10 try 5 on lamp-52e6: seated,
/// 0.14 to 0.18).
const LINGER_US: u64 = 2_000_000;
/// A look on the bus older than this says nothing of now.
const FRESH_MS: u64 = 700;
/// "Touch": no touch on the head this long after the ask has failed.
const TOUCH_GIVE_UP_US: u64 = 60_000_000;
/// "Touch": a remind not yet said this long after the ask is said on the
/// short bar ([`START_QUIET_US`]), not [`GUIDE_EVERY_US`]: room noise opens
/// wordless turns that keep 8 s of quiet from ever coming (lamp-52e6, 9 Nov).
const TOUCH_REMIND_BY_US: u64 = 20_000_000;
/// "Touch": a remind that still could not be said holds the fail this much
/// past [`TOUCH_GIVE_UP_US`] at most, so the step stays bounded.
const TOUCH_REMIND_GRACE_US: u64 = 10_000_000;
/// "Touch": a remind is heard out this long before the step fails, so its
/// "Gently, on top of my head." is never followed at once by the fail line
/// (the Reviewer-lead's P2 on #5857); no remind is said later than this
/// before [`TOUCH_GIVE_UP_US`] + [`TOUCH_REMIND_GRACE_US`].
const TOUCH_REMIND_HEARD_US: u64 = 8_000_000;
/// "Touch" done (#4080): the walk steps aside (`walk` false on
/// `onboarding/pending`) this long after the latest head touch felt, so the
/// lamp's own pet response (Head pat wiggle: 2 s after the hand lifts) may
/// play before the next step is asked.
/// ponytail: timed from Controls' touches, not the pet's end on `controls/pet`;
/// read that topic if a long pet outlasts it.
const PET_RESPONSE_US: u64 = 6_000_000;
/// The name the walk reads Controls' touches under.
const SUBSCRIBER: &str = "voice_onboarding";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    #[default]
    WhereYouSit,
    WhoYouAre,
    HowYouSound,
    Touch,
    Privacy,
    GivingWay,
    RoomSounds,
    FaceExpressions,
    Preferences,
    /// The walk's own, with `LAMP_ONBOARDING_WALK_V2` on (#8871): a skill
    /// tried by voice ("turn blue"), done when a light call ran from the
    /// person's own line. Never in the skill file: its words are in code
    /// ([`walk_v2`]), and an older build refuses a new step there.
    TrySkill,
    /// The walk's own as [`Step::TrySkill`]: a skill made by voice, done
    /// when `make_skill` made one from the person's own line.
    MakeSkill,
}

/// Whether setup takes the four-angle face photos here, inside "where you
/// sit" and saved under the name "who you are" confirms (`LAMP_FACE_ANGLES`,
/// walk v1; the owner, 9 Dec): the switch on, walk v1.
pub(crate) fn face_photos_on() -> bool {
    #[cfg(test)]
    if let Some(on) = FACE_PHOTOS_FOR_TEST.get() {
        return on;
    }
    face_angles::on() && !walk_v2::on()
}

#[cfg(test)]
thread_local! {
    static FACE_PHOTOS_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The face photos at setup, on or off on this test's thread.
#[cfg(test)]
pub(crate) fn set_face_photos_for_test(on: Option<bool>) {
    FACE_PHOTOS_FOR_TEST.set(on);
}

impl Step {
    /// Stable mechanism IDs for validation and the tool schema, not walk order.
    /// lamp-update reads them too, to hold a round while a walk is under way.
    pub const IDS: [&'static str; 9] = lamp_msgs::ONBOARDING_STEPS;

    pub fn name(self) -> &'static str {
        match self {
            Step::WhereYouSit => "where_you_sit",
            Step::WhoYouAre => "who_you_are",
            Step::HowYouSound => "how_you_sound",
            Step::Touch => "touch",
            Step::Privacy => "privacy",
            Step::GivingWay => "giving_way",
            Step::RoomSounds => ROOM_SOUNDS,
            Step::FaceExpressions => FACE_EXPRESSIONS,
            Step::Preferences => "preferences",
            Step::TrySkill => walk_v2::TRY_SKILL,
            Step::MakeSkill => walk_v2::MAKE_SKILL,
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        match name {
            "where_you_sit" => Some(Self::WhereYouSit),
            "who_you_are" => Some(Self::WhoYouAre),
            "how_you_sound" => Some(Self::HowYouSound),
            "touch" => Some(Self::Touch),
            "privacy" => Some(Self::Privacy),
            "giving_way" => Some(Self::GivingWay),
            "room_sounds" => Some(Self::RoomSounds),
            "face_expressions" => Some(Self::FaceExpressions),
            "preferences" => Some(Self::Preferences),
            walk_v2::TRY_SKILL if walk_v2::on() => Some(Self::TrySkill),
            walk_v2::MAKE_SKILL if walk_v2::on() => Some(Self::MakeSkill),
            _ => None,
        }
    }

    /// A step as the model may give it to `redo_setup`, said as it is
    /// spoken: lowercased and trimmed, spaces and hyphens as `_`, a leading
    /// "the " and a trailing " step" gone, and a few clear names. On
    /// lamp-06c1 on 18 Nov "where", "sitting", "where you sit" and "who you
    /// are" were each refused, and the owner said it again and again.
    /// `all` is never taken here: a whole redo stays explicit.
    pub fn spoken(said: &str) -> Option<Self> {
        let lower = said.trim().to_lowercase();
        let mut name = lower.replace([' ', '-'], "_");
        while name.contains("__") {
            name = name.replace("__", "_");
        }
        let name = name.strip_prefix("the_").unwrap_or(&name);
        let name = name.strip_suffix("_step").unwrap_or(name);
        Self::named(name).or(match name {
            "where" | "sit" | "sitting" | "seat" | "where_i_sit" => Some(Self::WhereYouSit),
            "who" | "name" | "my_name" | "who_i_am" => Some(Self::WhoYouAre),
            "pet" | "head" => Some(Self::Touch),
            "voice" | "sound" | "how_i_sound" => Some(Self::HowYouSound),
            "call_lamp" if walk_v2::on() => Some(Self::HowYouSound),
            "try" | "try_a_skill" if walk_v2::on() => Some(Self::TrySkill),
            "make" | "make_a_skill" | "teach" | "teach_lamp" if walk_v2::on() => {
                Some(Self::MakeSkill)
            }
            _ => None,
        })
    }

    /// PLACEHOLDER (#841): the steps whose parts other builders own. Each
    /// is passed over until its part can be measured from here. Privacy,
    /// how they sound (#1803) and giving way (#1800) have their own
    /// availability; touch needs Controls' head pads on the bus as well
    /// ([`Onboarding::step_available`]).
    fn available(self) -> bool {
        matches!(
            self,
            Step::WhereYouSit | Step::WhoYouAre | Step::Touch | Step::Preferences
        ) || (walk_v2::on() && matches!(self, Step::TrySkill | Step::MakeSkill))
    }

    /// What the model may report of this step: a measured step only that
    /// it was skipped.
    fn reportable(self, outcome: Outcome) -> bool {
        match self {
            Step::WhereYouSit
            | Step::Touch
            | Step::Privacy
            | Step::HowYouSound
            | Step::GivingWay
            // Done only by a call that ran from the person's line (#8871).
            | Step::TrySkill
            | Step::MakeSkill => outcome == Outcome::Skipped,
            _ => outcome != Outcome::NotAvailable,
        }
    }

    /// A step the model can only skip, other than privacy: its skip is said
    /// by the runner from the record, in the skill's words (#3769).
    fn says_its_skip(self) -> bool {
        matches!(
            self,
            Step::WhereYouSit
                | Step::Touch
                | Step::HowYouSound
                | Step::GivingWay
                | Step::TrySkill
                | Step::MakeSkill
        )
    }

    /// Only the GivingWay step may request a completion movement.
    /// Other onboarding steps stay physically still (the owner's #841 decision).
    fn gesture(self) -> &'static str {
        match self {
            Step::WhoYouAre => "greeting",
            _ => "nod",
        }
    }
}

/// The face photos in "where you sit" this walk ([`Onboarding::begin_sit_photos`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SitPhotos {
    /// Not taken: the sitting seen begins them.
    #[default]
    Idle,
    /// Being taken: the step ends when they end.
    Running,
    /// Taken (kept pending a name, or none): the step ended.
    Taken,
}

#[cfg(test)]
thread_local! {
    /// A test's photos: begun or not, with no eyes.
    static SIT_PHOTOS_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// The names the photos were settled under (`None`: let go).
    static SIT_PHOTOS_SETTLED: std::cell::RefCell<Vec<Option<String>>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// A test's pending photos: all four kept for the walk or not.
    static SIT_PHOTOS_COMPLETE_FOR_TEST: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Whether all four angles are kept pending for walk `walk_id`
/// ([`face_angles::pending_complete`]).
fn sit_photos_complete(walk_id: Option<u64>) -> bool {
    #[cfg(test)]
    if let Some(complete) = SIT_PHOTOS_COMPLETE_FOR_TEST.get() {
        return complete && walk_id.is_some();
    }
    walk_id.is_some_and(face_angles::pending_complete)
}

/// What [`Onboarding::app_gate`] lets the walk lead now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppGate {
    /// The lamp's own choice, as without the app.
    Lamp,
    /// This step, the app's.
    Step(Step),
    /// Nothing now: the lamp waits for the app.
    Hold,
}

/// The room sounds step (#1722 item 1): asked only on a lamp with no
/// privacy slide (`LAMP_PRIVACY_CONTROLS=no-slide`), where music and
/// laughter are off until a yes. A yes (`done`) is kept as [`ROOM_SOUNDS_PATH`]
/// for lamp-ears; no (`skipped`) or silence (`failed`) keeps only the step's
/// outcome, so it is asked once and stays off.
pub const ROOM_SOUNDS: &str = "room_sounds";
/// Outside the voice's 0700 folder, so that lamp-ears (`lampos`) can read
/// it: `deploy/product/lampos.conf` makes the folder 0750 root:lampos.
pub const ROOM_SOUNDS_PATH: &str = "/var/lib/lampOS/consent/room-sounds.json";
/// The group, by name in `/etc/group`, that may read [`ROOM_SOUNDS_PATH`].
pub const ROOM_SOUNDS_GROUP: &str = "lampos";
/// The only value of `LAMP_PRIVACY_CONTROLS` that offers the step.
pub const NO_SLIDE: &str = "no-slide";
/// The face expressions step (#2872): asked only with
/// [`FACE_EXPRESSIONS_ASK_ENVIRONMENT`] on, a lamp whose eyes read how a face
/// seems, and only with a yes for this lamp, covering everyone it sees. Kept as the room sounds yes is: a
/// yes (`done`) as [`FACE_EXPRESSIONS_PATH`] for lamp-eyes, beside
/// [`ROOM_SOUNDS_PATH`] and readable by the same group; no or silence keeps
/// only the step's outcome, so it is asked once and stays off.
pub const FACE_EXPRESSIONS: &str = "face_expressions";
/// The file lamp-eyes reads (`lamp_eyes::seems::FACE_EXPRESSIONS_FILE`).
pub const FACE_EXPRESSIONS_PATH: &str = "/var/lib/lampOS/consent/face-expressions.json";
/// [`FACE_EXPRESSIONS_PATH`] for a voice whose room sounds yes is at
/// `room_sounds`: its sibling, so a test's folder keeps both.
pub fn face_expressions_beside(room_sounds: &Path) -> PathBuf {
    room_sounds.with_file_name("face-expressions.json")
}
/// The owner's yes to seen activity for lamp-seen (#6543,
/// `lamp_msgs::consent::SEEN_ACTIVITY`) beside `room_sounds`: kept the same
/// way, but given by voice at any time ([`crate::seen_yes`]), never asked
/// at onboarding.
pub fn seen_activity_beside(room_sounds: &Path) -> PathBuf {
    room_sounds.with_file_name("seen-activity.json")
}
/// [`ROOM_SOUNDS_GROUP`]'s id, from `/etc/group`. Not known: a yes kept is
/// root's alone (0600), which its reader takes as no, said once here.
pub(crate) fn consent_group() -> Option<u32> {
    let name = ROOM_SOUNDS_GROUP;
    let id = std::fs::read_to_string("/etc/group")
        .ok()
        .and_then(|groups| crate::say::group_id(&groups, name));
    if id.is_none() {
        eprintln!("lamp-voice: the group {name:?} is not known; a room sounds yes is root's alone");
    }
    id
}
/// `on` offers the face expressions step; anything else passes it over.
pub const FACE_EXPRESSIONS_ASK_ENVIRONMENT: &str = "LAMP_FACE_EXPRESSIONS_ASK";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    Skipped,
    Failed,
    NotAvailable,
    /// Ended with no attempt: no words, push, tap or call heard (#3996).
    /// Offered again after the walk; only the voice's evidence decides it.
    Later,
}

impl Outcome {
    fn named(name: &str) -> Option<Self> {
        match name {
            "done" => Some(Outcome::Done),
            "skipped" => Some(Outcome::Skipped),
            "failed" => Some(Outcome::Failed),
            _ => None,
        }
    }
}

/// How an invitation's turn ended, as the coordinator saw it (#3754).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// Played whole and heard.
    Whole,
    /// Some of it played, then cut (someone spoke over it).
    Cut,
    /// Played to its end and complete, with nobody's turn taken over it, but
    /// with a gap in its playback: on lamp-52e6 a yield to the lamp's own
    /// voice that resumed (#4035). Every word was said, so the person was
    /// asked: how they sound and privacy take what follows as after a whole
    /// one (lamp-29e7's re-test, #3702); with nothing after it, how they
    /// sound gives its prompt back.
    Gapped,
    /// Nothing of it played (`no_audio_answer`, a provider that never
    /// began): the person was never asked, so it is no try of theirs.
    Unsaid,
}

impl Delivery {
    /// A bound invitation's turn that ended without settling: cut if any
    /// of it played, else never said.
    pub(crate) fn unsettled(had_audio: bool) -> Self {
        if had_audio { Self::Cut } else { Self::Unsaid }
    }
}

/// A step's invitation the voice never said is offered again this many
/// times at most (#3754); past them the step is `not_available`, offered
/// again later as any step that was, and never failed.
const MOST_UNSAID: u8 = 2;
/// Why a step was left unasked, on its record.
const NOT_SAID: &str = "invitation not said";

/// Where the near face is: its height as a share of the picture's, and its
/// centre from the middle, -1 to 1 across and down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framing {
    pub size: f32,
    pub x: f32,
    pub y: f32,
}

impl Framing {
    fn good(&self) -> bool {
        self.size >= NEAR && self.x.abs() <= MIDDLE && self.y.abs() <= MIDDLE
    }

    /// Still where `from` was: centre within [`STEADY`] each way, size
    /// within a fifth.
    fn steady(&self, from: &Framing) -> bool {
        (self.x - from.x).abs() <= STEADY
            && (self.y - from.y).abs() <= STEADY
            && (self.size - from.size).abs() <= from.size * 0.2
    }
}

/// What a step came to, as kept in the onboarding file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub outcome: Outcome,
    pub at_unix_s: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<Framing>,
    /// When a step that was not available was last offered again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offered_at_unix_s: Option<u64>,
    /// A `later` step's re-offers so far, at most [`MOST_LATER_OFFERS`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub later_offers: u8,
    /// When the step last ended, in Unix ms (#5979): the app is told each
    /// walk step's end from it (`lamp_msgs::OnboardingPending::steps_ended`).
    /// None for a step parked out of the walk's order, or ended on a build
    /// from before it. An older build reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
}

/// A `later` step is offered again at most this many times (#3996): first
/// [`skill::Definition::later_after_s`] after the walk, then once after
/// `reoffer_after_s`; past them it stays `later`, never nagging.
const MOST_LATER_OFFERS: u8 = 2;

/// The onboarding file: each step's outcome, by its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Written so a build without `later` still reads it ([`steps_file`]).
    #[serde(with = "steps_file")]
    pub steps: BTreeMap<String, Kept>,
    /// The steps with no outcome yet in which an attempt was seen: words
    /// heard, a push, a tap, a call or a switch close. Kept across a restart,
    /// so a step tried before one never ends `later` (#3996, the
    /// Reviewer-lead's P3). An older voice ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tried: Vec<String>,
    /// A voice pause belongs to this walk across a restart. Old readers ignore it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_paused: bool,
    /// Strict spoken Hey Lamp evidence, separate from acoustic calibration.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_call_accepted: bool,
    /// "How you sound" ended done with nothing asked: the walk led from the
    /// app (`LAMP_ONBOARDING_APP_LEADS`) has no such step, and an older
    /// app's `go how_you_sound` ends it so (`near::near_told_only`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub call_told_only: bool,
    /// First Call Lamp opportunity; restart cannot renew the three-minute bound.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub walk_v2_call_started_unix_ms: u64,
    /// The optional name was confirmed or explicitly declined. Face enrollment
    /// is a separate required phase and cannot be completed by this decision.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_name_decided: bool,
    /// Invalidates delayed skill evidence on pause, person loss and redo.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub walk_v2_evidence_generation: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub walk_v2_face_attempts: u64,
    /// Recovery lines already reserved durably for this face attempt.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub walk_v2_face_fault_lines: u8,
    /// The bounded recovery budget was exhausted; only a direct retry clears it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_face_fault_paused: bool,
    /// Receipt whose exact success sentence was played whole before this walk
    /// recorded who_you_are done. No name or old face save can substitute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_v2_face_receipt: Option<BootId>,
    /// Private stable-target digest paired with that receipt, never a display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_v2_face_target: Option<[u8; 32]>,
    /// Non-identifying token held only while both private stores are scrubbed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_v2_face_scrub: Option<BootId>,
    /// Confirmed redo is durable before the old face transaction is released
    /// or cancelled. The face worker clears it only after that exact handoff.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_face_redo: bool,
    /// A verified identity existed before redo. Fresh target resolution must
    /// not fall back to allocating another identity, even across a crash.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_face_existing_required: bool,
    /// Preserve a legacy outcome while the new required phase is unfinished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_v2_legacy_who: Option<Kept>,
    /// Bounded unsuccessful task attempts in the six public v2 steps.
    #[serde(default, skip_serializing_if = "no_walk_failures")]
    pub walk_v2_failures: [u8; 6],
    /// Two exact failed tool-call hashes per skill exercise. Retained with the
    /// attempt counters so a repeated mailbox append is not another attempt.
    #[serde(default, skip_serializing_if = "no_failed_calls")]
    pub walk_v2_failed_calls: [Vec<String>; 2],
    /// The example was refused by the current maker. This chooses another
    /// suggestion; it is neither a completed exercise nor a failed attempt.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walk_v2_make_refused: bool,
    /// Durable deduplication of verified physical-close/reopen completion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_done_attempt: Option<BootId>,
    /// At most two whole invitation attempts per setup/redo, across restarts.
    #[serde(default)]
    pub privacy_invitation_tries: u8,
    /// Redo's durable tombstone precedes deletion of any old checkpoint.
    #[serde(default)]
    pub privacy_discard_pending: bool,
    /// Near-call prompts committed this setup/redo, before each is published
    /// (#1803): at most `lamp_near_call::MOST_PROMPTS`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub near_call_prompts: u8,
    /// The accepted near-call tries so far: numbers only, never sound.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub near_call_tries: Vec<lamp_near_call::Try>,
    /// Prompts for the step's sentence part committed this setup/redo,
    /// before each is published: at most [`near::SENTENCE_PROMPTS`]. Only
    /// the count: nothing of the sentence is kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sentence_prompts: u8,
    /// The near-call prompt counted in `near_call_prompts` whose invitation
    /// has not played yet (#3754): 0 once its first audio reached the
    /// speaker, or with none offered. A voice that starts and finds it still
    /// the count gives it back ([`Progress::give_unheard_back`]): a restart
    /// between the offer and its first audio never spends a prompt. An older
    /// voice ignores it and counts the prompt, as it always did.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub near_call_unheard: u8,
    /// [`Self::near_call_unheard`], for the sentence part's prompts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sentence_unheard: u8,
    /// A near-call prompt was given back this setup/redo
    /// ([`Progress::give_unheard_back`]): it is given back at most once per
    /// part, so an invitation that itself stops the voice is counted on the
    /// second restart and the step still ends, instead of a restart loop
    /// (Fourth's P2 on #4446). An older voice ignores it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub near_call_given_back: bool,
    /// [`Self::near_call_given_back`], for the sentence part.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sentence_given_back: bool,
    /// The name `remember_my_face` saved with the face that ended "who you
    /// are" (#4118, lamp-29e7): the owner, named by default
    /// (`LAMP_PERSON_NAME_BY_DEFAULT`) on a lamp set up by voice, which has no
    /// typed name. Only that save sets it, so a guest's face never does
    /// (the Reviewer-lead's P2s on #4290); a reset wipes it with the file.
    /// An older voice ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Giving-way invitations committed this setup/redo, before each is
    /// published (#1800): at most two, so a rebuilt walk cannot ask again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub giving_way_tries: u8,
    /// "Where you sit"'s intro was heard this setup/redo (or went unheard
    /// three times, `MOST_UNSAID` asks again): it is said once,
    /// and every later ask (nobody there, a pause, a restart) says the
    /// step's short `reoffer` line. An older build reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
    /// "Who you are" ended done with the name only on a lamp that keeps
    /// faces (#5139, a tester's lamp-0c4e on 3 Nov: no face saved, so every
    /// later conversation kept nothing): the face is asked for once more,
    /// [`skill::Definition::later_after_s`] after the walk, with someone
    /// there. Cleared when that ask is made, by a face saved, or by a redo.
    /// An older build reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face_again: bool,
    /// The name told at "who you are", for [`Self::face_again`]'s ask only:
    /// its `person_id`s ([`told_ids`]), never its words. The face that ask
    /// saves becomes the owner only under one of them; any other name keeps
    /// it as an ordinary known face (Thirteen's P2 on #5328: the ask goes to
    /// whoever is in front half an hour on). Taken when the ask is made. At
    /// most [`MOST_TOLD_IDS`]; an older build reads past it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_again_names: Vec<String>,
    /// The done line that names a few things to try first was handed out
    /// ([`FIRST_TRIES_ENVIRONMENT`], #5316): said once, so a later
    /// "preferences" done, or a redo of the whole walk, gets the plain done
    /// line. A reset wipes it with the file. An older build reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tries_said: bool,
    /// What became of the one line about Harness after the walk's last
    /// step ([`harness_line::ENVIRONMENT`], #5488): said, or why it was
    /// skipped. Decided once, so a later walk, a redo of it or a restart
    /// never says it again. A reset wipes it with the file. An older build
    /// reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_line: Option<harness_line::Kept>,
    /// When each yes another part reads ([`ROOM_SOUNDS`],
    /// [`FACE_EXPRESSIONS`]) was last redone, in Unix seconds: a redo of the
    /// step or of the whole walk (#5500). A yes the owner gave in the app
    /// (`"by":"app"`, `lamp_msgs::consent`) is kept by the voice's starts and
    /// writes, unlike one with no `done` behind it, until the write that
    /// first changes this time or keeps a new "no" at the lamp, which takes
    /// it back as it takes back a spoken one, whatever the clocks say
    /// (`storage::take_back`). Kept through a redo of the whole walk; a
    /// reset wipes it with the file. An older build reads past it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub yes_redone_at_unix_s: BTreeMap<String, u64>,
    /// How many times each yes another part reads was taken back at the
    /// lamp, by a "no" kept or a redo ([`Self::took_back`]), counted up
    /// and never down: the write that first changes it takes back an app
    /// yes (`storage::take_back`), so a second "no" or redo in the same
    /// second as the first, or after the clock stepped back, is seen too
    /// (Jarvis's P3 on #5848). Kept through a redo of the whole walk; a
    /// reset wipes it with the file. An older build reads past it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub yes_taken_back: BTreeMap<String, u64>,
    /// When the walk's first closing line ("All done, <Name>! …") finished
    /// playing, whole or cut, in Unix ms (#6353: the app went on while the
    /// lamp still spoke): the app is told once from it
    /// (`lamp_msgs::OnboardingPending::done_at_unix_ms`, lamp-cloud's
    /// `onboarding.done`). Set once, kept through a redo of a step or of the
    /// whole walk, so a redo never tells the app again; a reset wipes it
    /// with the file. An older build reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at_unix_ms: Option<u64>,
    /// The walk ended and [`Self::done_at_unix_ms`] waits for its closing
    /// line to finish (#6353); a closing never said (lost to a restart, a
    /// redo or a turn never begun) dates it at once
    /// ([`Onboarding::date_once_closed`]). An older build reads past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done_waits_closing: bool,
    /// This walk's id, when it began in Unix ms (#5979): set as its first
    /// step is asked, kept through a redo of one step, gone with a redo of
    /// the whole walk, whose first step sets a new one. The app tells one
    /// walk's steps from another's by it (lamp-cloud's `onboarding.step`).
    /// A reset wipes it with the file. An older build reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_id: Option<u64>,
    /// The walk's steps in order as it began (with its id): a restart on a
    /// build whose order differs never adds a step to it nor runs one it
    /// never had (lamp-0c89, 9 Dec 15:44: a finished walk took a new step as
    /// owed and said its closing again). Empty for a walk from before; an
    /// older build reads past it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// "What should I call you?" on a lamp whose eyes know nobody
    /// (`LAMP_FACE_LEARN_LATER`, #7876): when it was last asked, its asks
    /// unanswered, and whether a no or "forget my face" stopped it for good.
    /// Kept through a redo of the whole walk; a reset wipes it with the
    /// file. An older build reads past it.
    #[serde(default, skip_serializing_if = "learn_later::Kept::is_empty")]
    pub learn_later: learn_later::Kept,
}

impl Progress {
    /// What a redo of the whole walk starts from: nothing kept but whether
    /// the things to try were said ([`Self::tries_said`]), so they are
    /// never said twice to the same owner, nor the line about Harness
    /// ([`Self::harness_line`]).
    fn redone(&self) -> Self {
        let mut redone = Self {
            tries_said: self.tries_said,
            harness_line: self.harness_line,
            yes_taken_back: self.yes_taken_back.clone(),
            done_at_unix_ms: self.done_at_unix_ms,
            done_waits_closing: self.done_waits_closing,
            learn_later: self.learn_later.clone(),
            ..Self::default()
        };
        for step in [ROOM_SOUNDS, FACE_EXPRESSIONS] {
            redone.yes_redone(step);
        }
        redone
    }

    /// `step`'s yes, if it is one another part reads, redone now: one the
    /// owner gave in the app before this goes at the next write
    /// ([`Self::yes_redone_at_unix_s`]).
    fn yes_redone(&mut self, step: &str) {
        if [ROOM_SOUNDS, FACE_EXPRESSIONS].contains(&step) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            self.yes_redone_at_unix_s.insert(step.to_owned(), now);
            self.took_back(step);
        }
    }

    /// `step`'s yes, if it is one another part reads, taken back at the
    /// lamp once more, by a "no" or a redo ([`Self::yes_taken_back`]).
    fn took_back(&mut self, step: &str) {
        if [ROOM_SOUNDS, FACE_EXPRESSIONS].contains(&step) {
            let count = self.yes_taken_back.entry(step.to_owned()).or_default();
            *count = count.saturating_add(1);
        }
    }
}

/// [`Progress::face_again_names`]' bound: a name whole and its first word,
/// as [`told_ids`] gives them.
const MOST_TOLD_IDS: usize = 2;

/// [`Progress::yes_redone_at_unix_s`]' and [`Progress::yes_taken_back`]'
/// bound: the two yeses, and room for a later build's.
const MOST_YES_REDONE: usize = 8;

fn is_zero(value: &u8) -> bool {
    *value == 0
}

fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

fn no_walk_failures(value: &[u8; 6]) -> bool {
    value.iter().all(|attempts| *attempts == 0)
}

fn no_failed_calls(value: &[Vec<String>; 2]) -> bool {
    value.iter().all(Vec::is_empty)
}

/// The onboarding file's steps as a build from before `later` (#3996) reads
/// them. That build's `Outcome` has no `later`, and its storage refuses a
/// file it cannot parse, so a lamp put back to it (the updater's confirm
/// window, #2810) would never go on with onboarding until a redo. A `later`
/// step is written as the outcome that build gave such a step, `skipped`
/// for privacy and `failed` for the rest, with `later: true` beside it,
/// which that build's `Kept` reads past; it is read back here as `later`.
mod steps_file {
    use super::{Framing, Kept, Outcome, is_zero};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    #[derive(Serialize, Deserialize)]
    struct OnFile {
        outcome: Outcome,
        at_unix_s: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        framing: Option<Framing>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offered_at_unix_s: Option<u64>,
        #[serde(default, skip_serializing_if = "is_zero")]
        later_offers: u8,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        later: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended_at_unix_ms: Option<u64>,
    }

    /// What a build from before `later` gave a step that ended with no
    /// attempt: privacy's invitations unanswered were `skipped`; every other
    /// step's silence was `failed`.
    pub(super) fn written_for(step: &str) -> Outcome {
        if step == super::Step::Privacy.name() {
            Outcome::Skipped
        } else {
            Outcome::Failed
        }
    }

    pub fn serialize<S: Serializer>(
        steps: &BTreeMap<String, Kept>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let on_file: BTreeMap<&str, OnFile> = steps
            .iter()
            .map(|(name, kept)| {
                let later = kept.outcome == Outcome::Later;
                let file = OnFile {
                    outcome: if later {
                        written_for(name)
                    } else {
                        kept.outcome
                    },
                    at_unix_s: kept.at_unix_s,
                    framing: kept.framing,
                    offered_at_unix_s: kept.offered_at_unix_s,
                    later_offers: kept.later_offers,
                    ended_at_unix_ms: kept.ended_at_unix_ms,
                    later,
                };
                (name.as_str(), file)
            })
            .collect();
        on_file.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<String, Kept>, D::Error> {
        let on_file = BTreeMap::<String, OnFile>::deserialize(deserializer)?;
        Ok(on_file
            .into_iter()
            .map(|(name, file)| {
                // Only an outcome a `later` step is written as reads back
                // as `later`; `later` itself is still read, from a file this
                // branch wrote before it wrote it so.
                let outcome =
                    if file.later && matches!(file.outcome, Outcome::Failed | Outcome::Skipped) {
                        Outcome::Later
                    } else {
                        file.outcome
                    };
                let kept = Kept {
                    outcome,
                    at_unix_s: file.at_unix_s,
                    framing: file.framing,
                    offered_at_unix_s: file.offered_at_unix_s,
                    later_offers: file.later_offers,
                    ended_at_unix_ms: file.ended_at_unix_ms,
                };
                (name, kept)
            })
            .collect())
    }
}

impl Progress {
    /// As a voice starts (#3754): a how_you_sound prompt counted but whose
    /// invitation never played (the voice stopped between its offer and its
    /// first audio) is given back, so the next offer asks it again with the
    /// same number. Only while the step has no outcome, only a prompt
    /// with no try of its own. The legacy walk returns it only once per
    /// part per setup/redo. Active v2 may return it again within its durable
    /// three-minute opportunity; saved v2 metadata never enables this off.
    pub(crate) fn give_unheard_back(&mut self, walk_v2: bool) {
        let open = !self.steps.contains_key(Step::HowYouSound.name());
        let (near, sentence) = (
            std::mem::take(&mut self.near_call_unheard),
            std::mem::take(&mut self.sentence_unheard),
        );
        if open
            && (!self.near_call_given_back || walk_v2)
            && near != 0
            && near == self.near_call_prompts
            && self.near_call_tries.len() < usize::from(near)
        {
            self.near_call_prompts = near - 1;
            self.near_call_given_back = true;
        }
        if open && !self.sentence_given_back && sentence != 0 && sentence == self.sentence_prompts {
            self.sentence_prompts = sentence - 1;
            self.sentence_given_back = true;
        }
    }

    /// The storage executor accepts only the bounded onboarding schema.
    pub(crate) fn check(&self) -> io::Result<()> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid onboarding progress");
        if self.privacy_invitation_tries > 2 || self.giving_way_tries > giving_way::MOST_TRIES {
            return Err(invalid());
        }
        if self.walk_v2_face_fault_lines > 2
            || self.walk_v2_failures.iter().any(|attempts| *attempts > 2)
        {
            return Err(invalid());
        }
        if self
            .walk_v2_face_target
            .is_some_and(|target| target == [0; 32] || self.walk_v2_face_receipt.is_none())
        {
            return Err(invalid());
        }
        if self.walk_v2_failed_calls.iter().any(|calls| {
            calls.len() > 2
                || calls.iter().any(|key| {
                    key.len() != 64
                        || !key
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
        }) {
            return Err(invalid());
        }
        if self.face_again_names.len() > MOST_TOLD_IDS
            || self.yes_redone_at_unix_s.len() > MOST_YES_REDONE
            || self.yes_taken_back.len() > MOST_YES_REDONE
            || !self
                .face_again_names
                .iter()
                .all(|id| lamp_msgs::known::is_person_id(id))
        {
            return Err(invalid());
        }
        // A step this build doesn't know (a later build's, rolled back) is
        // read past and kept as it is, never a refused file: the walk goes
        // on with the steps it knows (#2110). The file's 16 KiB bound holds
        // how many there may be.
        for kept in self.steps.values() {
            if let Some(frame) = kept.framing
                && (!(0.0..=1.0).contains(&frame.size)
                    || !(-1.0..=1.0).contains(&frame.x)
                    || !(-1.0..=1.0).contains(&frame.y))
            {
                return Err(invalid());
            }
        }
        // Persisted samples are validated on every load and commit (#1803).
        let tries = &self.near_call_tries;
        if usize::from(self.near_call_prompts) > lamp_near_call::MOST_PROMPTS
            || tries.len() > lamp_near_call::TRIES
            || tries.len() > usize::from(self.near_call_prompts)
            || !tries.iter().all(near::valid_try)
            || self.sentence_prompts > near::SENTENCE_PROMPTS
            // The step is done by its sentence part, which asked at least
            // once, or, teaching the call (#4080), by one accepted call; the
            // name part's bar is its own file.
            || self.steps.get(Step::HowYouSound.name()).is_some_and(|kept| {
                kept.outcome == Outcome::Done
                    && self.sentence_prompts == 0
                    && tries.is_empty()
                    && !self.walk_v2_call_accepted
                    && !self.call_told_only
            })
        {
            return Err(invalid());
        }
        if self.privacy_done_attempt.is_some()
            && !self
                .steps
                .get("privacy")
                .is_some_and(|step| step.outcome == Outcome::Done)
        {
            return Err(invalid());
        }
        Ok(())
    }
}

/// An owed line ([`Onboarding::owed`]: how a step ended, a re-offer's
/// lines) handed out by [`Onboarding::tick`] and bound to its turn
/// ([`Onboarding::bind_opener`]). A turn that played none of it, taken by a
/// sound before its audio began (lamp-52e6, 29 Oct: a re-offer's `later`
/// line, its turn taken 0.46 s in), owes it again ([`MOST_UNSAID`] times in
/// a row at most), said once the room is quiet; any of it played, never.
/// The step being led and when it was asked ([`Onboarding::asking`]).
type Asking = Option<(Step, Option<u64>)>;

#[derive(Default)]
struct OwedNote {
    /// The line and what was being asked when it was handed out
    /// ([`Onboarding::asking`]).
    line: Option<(String, Asking)>,
    /// The line was the closing: kept nameless, so one owed again is named
    /// when said ([`Onboarding::closing_line`]), never with a face forgotten
    /// since (Reviewer-three's HOLD on #5809).
    closing: Option<String>,
    /// Handed out this loop, not yet bound to a turn.
    bindable: bool,
    turn: Option<(BootId, u64)>,
    /// The line [`Self::unsaid`] counts for, and its turns in a row that
    /// played none of it.
    counted: Option<String>,
    unsaid: u8,
    /// [`Onboarding::owed`] is this line owed again: said once it is quiet.
    again: bool,
}

#[derive(Clone, Copy)]
struct NameInvitation {
    turn: (BootId, u64),
    asking: Asking,
    walk: u64,
    generation: u64,
}

#[derive(Default)]
struct Led {
    step: Step,
    asked_us: Option<u64>,
    held_since: Option<u64>,
    guided_us: Option<u64>,
    /// "Where you sit" after its guide: the framing the hold began at.
    held_at: Option<Framing>,
    /// Lines with words the person has said since the step was asked.
    answers: u8,
    /// Whether the person has said any words since the step was asked,
    /// counted with the nudge off too ([`Onboarding::first_note_finished`]).
    words: bool,
    /// When the one note to report the step was given.
    nudged_us: Option<u64>,
    /// "Who you are": whether the lamp has spoken since the ask, and
    /// whether a line after that has been looked at for a name.
    spoke: bool,
    name_heard: bool,
    /// "Who you are": the first line after the ask, when it could be a
    /// name. Kept here only, never recorded.
    name: Option<String>,
    confirm: Confirm,
    /// "Where you sit": since when a face has been in view, looked at.
    looked_since: Option<u64>,
    /// What of the answers has been heard ([`Onboarding::heard`]).
    heard: Answers,
    /// "Touch": a touch on the head felt since the ask, kept until the step
    /// is looked at (#3756).
    touched: bool,
    /// Asked again after its conversation ended unanswered ([`MOST_UNSAID`]).
    asked_again: u8,
    /// Its first note's turns that played none of it, each asked again at
    /// once ([`Onboarding::first_note_finished`], [`MOST_UNSAID`]).
    first_unsaid: u8,
    /// A `later` re-offer: the step's count before this offer was counted,
    /// given back if the offer is dropped with nothing tried ([`Onboarding::drop_led`]).
    counted_from: Option<u8>,
    /// When the lamp last said something while this step was asked
    /// ([`Onboarding::lamp_said`]): "who you are"'s face wait runs from it
    /// too, so the lamp's own "Shall I?" is never cut off (#5139).
    lamp_said_us: Option<u64>,
    /// "Who you are" asked again for the face only ([`Progress::face_again`]):
    /// the name is known, and an end with the name only is not offered again.
    face_only: bool,
    /// "Who you are": the latest name told, as [`told_ids`], never words.
    name_ids: Vec<String>,
    /// "Who you are": the latest name told, as [`name_told`] reads it, only
    /// to know whether the lamp said it back (#5669). Kept here only, never
    /// recorded.
    name_said: Option<String>,
    /// "Who you are": the lamp's own words since the person's last line
    /// ([`Onboarding::lamp_words`]), 4 KiB at most: whether they read the
    /// name back. Kept here only, never recorded.
    lamp_words: String,
    /// Where the latest text given to [`Onboarding::lamp_words`] begins in
    /// `lamp_words`, so the line so far, given again longer, replaces it.
    lamp_line_at: usize,
    /// The face asked for once more: the ids of the name told at setup
    /// ([`Progress::face_again_names`]), the only names its save makes the
    /// owner under. Never changed by what is said in the ask.
    owner_ids: Vec<String>,
}

impl Led {
    /// "Who you are", with a face to keep (#5669): whether the lamp's words
    /// since the person's last line read back the latest name they told
    /// ([`is_read_back`]): the question their next line answers. The name
    /// is only ever theirs, never read from the lamp's words (Jarvis's P2 on
    /// #5677: "Sorry, did I get it right?" would have kept "Sorry").
    fn read_back_now(&self) -> bool {
        self.name_said
            .as_deref()
            .is_some_and(|name| is_read_back(name, &self.lamp_words))
    }

    /// "Who you are" (#5669): the latest name told was read back and got no
    /// yes, a no or a read-back still unanswered: no name is known, so the
    /// step never ends done with it, and its ids are not kept.
    fn name_unconfirmed(&self) -> bool {
        match self.heard.read_back {
            Some(yes) => !yes,
            None => self.heard.name && self.read_back_now(),
        }
    }

    /// The name told in this step, as ids: what `heard` read, else the
    /// nudge's name heard alone.
    fn told(&self) -> Vec<String> {
        if self.name_ids.is_empty() {
            self.name.as_deref().map(told_ids).unwrap_or_default()
        } else {
            self.name_ids.clone()
        }
    }
}

/// "Who you are"'s fallback: the name heard, asked back once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Confirm {
    #[default]
    NotAsked,
    /// "Did I get that right?" asked; their answer, once heard.
    Asked(Option<bool>),
    /// Said no: asked once more for the name, and no fallback again.
    Over,
}

/// The answers a step the model leads by talk has heard, never their words.
#[derive(Clone, Copy, Debug, Default)]
struct Answers {
    name: bool,
    /// With a face to keep: when the latest yes after the name was heard
    /// (the face question's, as a rule), so the step ends done at [`FACE_SAVE_WAIT_US`] if no face
    /// is saved by then.
    face_answered_us: Option<u64>,
    /// With a face to keep: when the name, or a line after it, was last
    /// heard ([`NAME_WAIT_US`]).
    name_us: Option<u64>,
    /// When the voice last held a setup face save for the yes to its
    /// read-back ([`face_save_held`]): the face wait does not end the step
    /// within [`FACE_SAVE_HELD_US`] of it.
    save_held_us: Option<u64>,
    /// When a held face save was let go before its yes
    /// ([`face_save_let_go`]): the step closes by [`LET_GO_CLOSE_US`] after
    /// it unless the person answers again meanwhile.
    let_go_us: Option<u64>,
    /// The face question was said ([`Onboarding::lamp_words`]), by the
    /// model or by the walk ([`skill::FACE_ASK`]): the walk asks it at most once.
    face_asked: bool,
    /// The latest answer after the name was a yes, not a no: only then does
    /// the walk ask for the face ([`skill::FACE_ASK`]).
    name_yes: bool,
    /// The model reported "who you are" done while a face save was held:
    /// the step ends done, the name only, once the hold is over unless the
    /// face is saved first.
    done_while_held: bool,
    /// With a face to keep, the latest name told and the lamp's read-back
    /// of it ("Walter, did I get that right?", #5669): `None` while it was
    /// never read back, `Some(true)` once their next line was a yes to it,
    /// `Some(false)` when it was anything else. Only a yes confirms a name
    /// read back; one left unconfirmed ends the step `later`, never done
    /// with the name only.
    read_back: Option<bool>,
    quiet_hours: bool,
    hello: bool,
    /// "Preferences"' hello question has been handed out to be said: only
    /// then does a plain yes or no answer it.
    hello_asked: bool,
}

struct PrivacyContext {
    epoch: privacy::Epoch,
    receipt: Option<PrivacyReceipt>,
    location: Option<String>,
}

struct PrivacyOffer {
    token: u64,
    attempt: u64,
    ready: bool,
    claimed: bool,
    persisted: bool,
    offered_us: u64,
    /// When its words were taken: the invitation begins, and a close from
    /// then on is the person's answer (the lead's 52e6 run, 21 October).
    claimed_us: u64,
    bound: Option<(BootId, u64)>,
}

#[derive(Default)]
struct PrivacyFlow {
    context: Option<PrivacyContext>,
    loaded: bool,
    maintenance_failed: bool,
    attempt: Option<privacy::Attempt>,
    offer: Option<PrivacyOffer>,
    generation: u64,
    offered: u64,
    failures: u8,
    /// Invitations the voice never said, offered again ([`MOST_UNSAID`]).
    unsaid: u8,
    retry_after_us: u64,
    pending_result: Option<(Outcome, Option<BootId>)>,
    erase_pending: bool,
    last_open: Option<(String, String, u64)>,
    /// Since when privacy has been led with no open, fresh receipt and
    /// nothing offered (Third's P3 on #1792).
    no_receipt_since: Option<u64>,
    /// That wait passed [`SIT_GIVE_UP_US`]: privacy is not available until an
    /// open, fresh receipt is seen again. Memory only.
    waited_out: bool,
    /// The Done just decided also proved the camera closed (#1802).
    camera_proven: bool,
    /// Whether eyes that give close receipts were on the bus at the last
    /// look: read when an attempt is armed and on each tick while it is, so
    /// the mute reads only this (#1948's P3).
    eyes_give_receipts: bool,
    /// The fresh token for the armed attempt's camera close, made when it
    /// is armed, so the mute makes none.
    camera_token: Option<u64>,
}

fn fresh_token() -> io::Result<u64> {
    let bytes = crate::process::new_boot()?.bytes();
    let first = u64::from_le_bytes(bytes[..8].try_into().expect("eight bytes"));
    Ok(if first != 0 {
        first
    } else {
        u64::from_le_bytes(bytes[8..].try_into().expect("eight bytes"))
    })
}

// The voice's own teardown is verified for the microphones. The camera is
// claimed only when the eyes' receipt for this close was read (#1802):
// without eyes that give receipts, the microphones alone are claimed.
/// The eyes' receipt for a close is said within this of the ask, or the
/// camera is not proven: the eyes shut it within half a second when well.
pub(crate) const CAMERA_RECEIPT_MS: u64 = 2_000;
/// The eyes' name on the bus (`lamp_eyes::bus_out::SOURCE`).
const EYES_SOURCE: &str = "eyes";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ProductSetup {
    #[default]
    Pending,
    Absent,
    Present,
    Unavailable,
}

impl ProductSetup {
    fn checked(result: io::Result<()>) -> Self {
        match result {
            Ok(()) => Self::Present,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::Absent,
            Err(_) => Self::Unavailable,
        }
    }

    fn at(path: &Path) -> Self {
        // A dangling symlink still means a marker exists, never a first run.
        Self::checked(std::fs::symlink_metadata(path).map(|_| ()))
    }
}

struct SetupProbe {
    requests: std::sync::mpsc::SyncSender<std::sync::mpsc::SyncSender<ProductSetup>>,
    pending: Arc<std::sync::atomic::AtomicBool>,
}

impl SetupProbe {
    fn start(check: impl Fn() -> ProductSetup + Send + 'static) -> io::Result<Self> {
        let pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let working = pending.clone();
        let (requests, work) =
            std::sync::mpsc::sync_channel::<std::sync::mpsc::SyncSender<ProductSetup>>(1);
        let _worker = std::thread::Builder::new()
            .name("walk-setup-gate".into())
            .spawn(move || {
                while let Ok(reply) = work.recv() {
                    let result = check();
                    working.store(false, std::sync::atomic::Ordering::Release);
                    let _ = reply.try_send(result);
                }
            })?;
        Ok(Self { requests, pending })
    }

    fn request(&self) -> WalkStartGate {
        let unavailable = || WalkStartGate {
            product: ProductSetup::Unavailable,
            ..WalkStartGate::default()
        };
        // A stalled read has exactly one owner across every voice cycle.
        // Later cycles fail closed immediately; none queues another probe.
        if self
            .pending
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_err()
        {
            return unavailable();
        }
        let (reply, result) = std::sync::mpsc::sync_channel(1);
        if self.requests.try_send(reply).is_err() {
            self.pending
                .store(false, std::sync::atomic::Ordering::Release);
            return unavailable();
        }
        WalkStartGate {
            result: Some(result),
            ..WalkStartGate::default()
        }
    }
}

#[derive(Default)]
struct WalkStartGate {
    product: ProductSetup,
    result: Option<std::sync::mpsc::Receiver<ProductSetup>>,
    /// Local to this voice cycle. Neither saved progress nor a restored pause
    /// can authorize another automatic start after a restart.
    explicitly_started: bool,
    control_fenced: bool,
}

impl WalkStartGate {
    fn probe() -> Self {
        static PROBE: std::sync::OnceLock<Option<SetupProbe>> = std::sync::OnceLock::new();
        PROBE
            .get_or_init(|| {
                SetupProbe::start(|| ProductSetup::at(Path::new(PRODUCT_SETUP_DONE))).ok()
            })
            .as_ref()
            .map_or_else(
                || Self {
                    product: ProductSetup::Unavailable,
                    ..Self::default()
                },
                SetupProbe::request,
            )
    }

    fn poll(&mut self) {
        let Some(result) = self.result.as_ref() else {
            return;
        };
        match result.try_recv() {
            Ok(product) => self.product = product,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.product = ProductSetup::Unavailable;
            }
        }
        self.result = None;
    }

    fn allowed(&self) -> bool {
        self.explicitly_started || self.product == ProductSetup::Absent
    }
}

pub struct Onboarding {
    file: PathBuf,
    definition: Arc<skill::Definition>,
    /// Desired state; only this runner mutates it. Old I/O completions never replace it.
    desired: Progress,
    committed: Progress,
    storage: storage::Client,
    initialized: bool,
    /// Product setup completion is checked off the interaction loop. A saved
    /// walk alone never arms a new voice cycle on an already configured lamp.
    start_gate: WalkStartGate,
    /// The progress was first loaded in this voice cycle ([`Progress::give_unheard_back`]).
    started: bool,
    storage_epoch: u64,
    storage_busy: bool,
    storage_failed: bool,
    dirty: bool,
    erase_on_commit: bool,
    flight: Option<storage::Tag>,
    barrier: Option<storage::Tag>,
    mailbox_revision: Option<(u64, u64)>,
    checkpoint_bytes: Option<Vec<u8>>,
    pending_records: Vec<Value>,
    #[cfg(test)]
    fixture_storage: Option<storage::ServiceStorage>,
    led: Option<Led>,
    /// A word owed before the next step: how "where you sit" ended.
    owed: Option<String>,
    /// A second word owed once [`Self::owed`] is said: how_you_sound's
    /// `near_failed`, after its sentence's line.
    owed_after: Option<String>,
    /// The walk's closing line ("All done!"), owed once the walk's last
    /// step ends: said after every line that step's end owes
    /// ([`Self::owed`], [`Self::owed_after`]), so no step's own line, set
    /// after its end, can take its place (lamp-52e6, 9 Nov).
    closing: Option<String>,
    /// A step's first note ("where you sit"'s intro among them) was handed
    /// out by this tick, for the caller to bind to its turn
    /// ([`Self::bind_opener`]).
    opener_said: bool,
    /// The first tick the walk waited, not yet begun, for a face (#5931).
    waiting_since_us: Option<u64>,
    /// The invite was said this voice start (#5931).
    invited: bool,
    /// The turn that note is said in: the intro's `opened` is kept only
    /// when it is heard (the Reviewer-lead's P3 on #4095); any step's
    /// first note never said is asked again at once.
    opener_turn: Option<(BootId, u64)>,
    /// What was being asked when [`Self::opener_turn`] was bound.
    opener_asking: Asking,
    /// Intro turns not heard this walk: past [`MOST_UNSAID`] the intro is
    /// kept as said anyway, so it is not repeated forever.
    opener_unsaid: u8,
    /// The ask whose intro was just cut, waiting for what cut it: the
    /// voice's wordless line or a person's words ([`Self::ask_cut_intro_again`]).
    intro_cut: Option<Option<u64>>,
    seen_us: Option<u64>,
    read_us: Option<u64>,
    finished_recorded: bool,
    /// The owed line last handed out and how its turn went ([`OwedNote`]).
    owed_note: OwedNote,
    /// When "preferences"' quiet hours were heard, its hello question not
    /// yet owed ([`Self::tick`]).
    hello_after_us: Option<u64>,
    /// The lamp spoke after the person's last line heard: a line it owes
    /// then follows its own words, with no wait for the room's quiet.
    lamp_spoke_last: bool,
    records: Vec<Value>,
    eyes: Option<lamp_bus::Bus>,
    looked: Option<(u64, Option<Framing>)>,
    /// When the body was last read, and whether it was still then.
    felt: Option<(u64, bool)>,
    /// Where the head joints were last asked to be, and the body's last
    /// move of that ([`head_still`]).
    goals: Option<Asked>,
    /// Whether the body has said where its joints are, or whether a hand
    /// is on it, since this voice started.
    body_heard: bool,
    /// Which steps this voice has (`Step::available`; tests set their own).
    available: fn(Step) -> bool,
    /// The move asked of the body for a step just done, until taken.
    gesture: Option<&'static str>,
    /// [`NUDGE_ENVIRONMENT`].
    nudge: bool,
    /// [`FIRST_TRIES_ENVIRONMENT`].
    first_tries: bool,
    /// The walk Lamp leads by voice ([`walk_v2`], `LAMP_ONBOARDING_WALK_V2`,
    /// #8871): try and make a skill after how you sound, Wi-Fi counted as
    /// step one, the state lines and the done line of what was learned.
    walk_v2: bool,
    /// A skill may be made by voice (`LAMP_MAKE_SKILL=on`): "make a skill"
    /// is offered only then.
    make_on: bool,
    /// The state lines last set ([`walk_v2::set_state`]), by what they say.
    state_key: Option<(Step, usize, usize, bool, bool)>,
    /// An actual whole prompt's answer window. Never restored or renewed by
    /// publishing an unchanged state, polling, or a model-generated line.
    answer_opened_unix_ms: Option<u64>,
    /// Optional name gets a bounded quiet opportunity after actual whole
    /// playback, independent of the required face phase's completion gate.
    name_answer_since_us: Option<u64>,
    name_invitation: Option<NameInvitation>,
    /// Set only after the receipt-backed success line played completely.
    /// Legacy mailbox/tool reports never set this completion capability.
    required_face_complete: bool,
    /// Why each step that failed this voice cycle failed, with its end in
    /// Unix ms: told to the app as `onboarding.step`'s `why` while the
    /// step's kept end is that one. Memory only.
    failed_why: Vec<(Step, u64, &'static str)>,
    face_flow: required_face_flow::Flow,
    /// The walk step told to the app as asked (#8871), with when in Unix
    /// ms ([`lamp_msgs::OnboardingPending::asking`]), observed only when
    /// the current ask actually starts accepted playback.
    asked_told: Option<(Step, u64)>,
    /// The face photos taken in "where you sit" (`LAMP_FACE_ANGLES`).
    sit_photos: SitPhotos,
    /// The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`): who leads,
    /// the step the app let run, and since when the lamp waits for it.
    pub(crate) app: app_leads::Lead,
    /// Bounded current playback evidence for app ask timing.
    playing: Option<(BootId, u64)>,
    words_turn: Option<u64>,
    playing_words: String,
    /// The person paused the walk by voice (#8871 phase 2, `{"walk":
    /// "pause"}` from the worker after its one confirm): nothing is asked
    /// until they carry on. Since when nobody has been in view while
    /// paused, and whether the one offer to carry on was made since.
    voice_paused: bool,
    /// Every walk step is needed (#8871, the owner): a step tried and not
    /// done is asked again, coached, never ended `later`. How many times
    /// each was asked again, the step asked again next and from when
    /// ([`walk_v2::reask_gap_us`]), and the step just asked again, whose
    /// failed or later line is never said.
    coached: std::collections::BTreeMap<Step, u8>,
    reask: Option<(Step, u64)>,
    reasked: Option<Step>,
    paused_gone_since_us: Option<u64>,
    paused_offered: bool,
    asked_held_us: Option<u64>,
    /// Whether the walk's first ask was held for the app once already.
    asked_lead_done: bool,
    /// [`harness_line::ENVIRONMENT`] (#5488).
    harness_line: bool,
    /// The tasks part's request socket (`LAMP_TASKS_DIR`) the read below
    /// asks; `None` with no tasks part, and always with the switch off.
    harness_socket: Option<PathBuf>,
    /// Harness's sign-in as the tasks part last said it, while the sentence
    /// is not decided; let go once it is (#5488 review), which ends its
    /// thread. `None` with the switch off.
    harness_read: Option<harness_line::Read>,
    /// What starts the read's thread: [`harness_line::spawn`]; a fake in
    /// tests.
    harness_spawn: harness_line::Spawn,
    /// The model service refusing turns (#4265, `LAMP_SECOND_REFUSED_HOLD`):
    /// a step that fails meanwhile is held as `later`.
    model_refusing: bool,
    /// Turns held while refusing: nothing is begun until the minute's try,
    /// which is the walk's own re-offer.
    model_held: bool,
    /// The first update's hold on the walk's beginning (#6284,
    /// [`FIRST_UPDATE_ENVIRONMENT`]): `None` with the switch off, and once
    /// the walk is let go, for the rest of this voice start.
    first_update: Option<FirstUpdateHold>,
    /// What the last line [`Self::tick_line`] gave is, for `lamp/did`
    /// (#7757): never a word of it.
    line_moment: Option<crate::did_voice::Moment>,
    /// Whether the voice can save a face (`remember_my_face`, the eyes' who
    /// socket set): "who you are" then asks for the face, and is done when it
    /// is saved, not on a name and a yes (#3883's follow-up).
    face_kept: bool,
    /// With a face to keep, names checked and `LAMP_FACE_NO_ASK=on`
    /// (`known_faces::FACE_NO_ASK_ENVIRONMENT`, the product owner's no-asks
    /// rule, 18 Nov): "who you are" keeps the face once the name is heard,
    /// with nothing asked ([`skill::WHO_YOU_ARE_NO_ASK`]); the walk never
    /// asks the face question itself, nor once more after the walk.
    face_no_ask: bool,
    /// [`Self::face_no_ask`] with `LAMP_FACE_LEARN_LATER` and
    /// `LAMP_REMEMBER_SPEAKER` on ([`learn_later::switched`], #7876): with
    /// the eyes knowing nobody, "What should I call you?" once after a
    /// conversation's greeting.
    learn_later: bool,
    /// How many people the eyes know, read by its own thread, only with
    /// [`Self::learn_later`] ([`learn_later::start`]).
    learn_known: Option<learn_later::Known>,
    /// The conversation as heard, for [`Self::learn_later`]'s moment.
    moment: learn_later::Moment,
    /// Whether no hand was on the lamp at the body's last reading.
    released: bool,
    /// Since when a face at least [`NEAR`] has been seen without a break.
    near_since: Option<u64>,
    /// Controls' touches (`controls/touch`), with the bus on: without them
    /// "touch" is not available.
    touches: Option<lamp_bus::Subscriber>,
    /// "Touch" ended on a touch felt (#4080): until then the walk steps
    /// aside for the pet response ([`PET_RESPONSE_US`]).
    pet_response_until_us: Option<u64>,
    /// PARKED (#4080): "touch" with no touch felt was `later` (#3996); the
    /// lead's rule makes it failed. True brings `later` back (its tests
    /// keep the `later` re-offers tested through it).
    touch_later: bool,
    /// The step counter (#4080, the lead, 9 Nov): the intro says how many
    /// steps, each step opens with its step word ("Step one:" .. "Last step:").
    /// Off only in tests that pin the steps' own lines.
    counted: bool,
    /// A redo of this one step: said alone, never counted (#4080).
    redoing_one: Option<Step>,
    privacy_flow: PrivacyFlow,
    near: near::NearFlow,
    giving: giving_way::GivingWayFlow,
    /// Unix milliseconds, for evidence dated by the bus (tests set their own).
    unix_clock: fn() -> u64,
    /// A lamp with no privacy slide (`LAMP_PRIVACY_CONTROLS=no-slide`):
    /// only then is the room sounds step offered.
    no_slide: bool,
    /// [`FACE_EXPRESSIONS_ASK_ENVIRONMENT`] on: only then is the face
    /// expressions step offered.
    face_ask: bool,
    /// A face `remember_my_face` saved while "who you are" was not asked
    /// (#3640): that step is done by it when it comes up, not asked. Only
    /// this flag is kept, in memory, never the name; a forget, a redo of
    /// the walk or of that step clears it.
    face_saved_unasked: bool,
    /// The name saved with that face, the owner's once it ends the step.
    face_saved_name: Option<String>,
    /// The owner's language (#4473 (b)): the walk hears and says its lines
    /// in it ([`in_language`]); none is English, as the walk always was.
    language: Option<crate::language::Language>,
    /// The last note [`Self::tick`] handed out has no line in the owner's
    /// language: [`Self::tick_line`] leaves it the model's to say in it.
    untranslated: bool,
    /// How many faces the eyes saw at the last look ([`Self::face_now`]);
    /// `None` when none was read fresh. The face asked for once more waits
    /// for exactly one (Thirteen's P3 on #5328).
    faces_in_view: Option<usize>,
}

/// What a read of a body topic found: nothing ever, a message
/// fresh within [`FRESH_MS`] of `now_ms`, or anything else (stale, expired,
/// or a read that failed), which is a body that is not saying so now.
fn heard(
    read: std::io::Result<Option<lamp_bus::Message>>,
    now_ms: u64,
) -> Heard<lamp_bus::Message> {
    match read {
        Ok(None) => Heard::Never,
        Ok(Some(message))
            if !message.expired && now_ms.saturating_sub(message.header.at_unix_ms) <= FRESH_MS =>
        {
            Heard::Fresh(message)
        }
        _ => Heard::Stale,
    }
}

/// The first update's hold (#6284): what the walk last read of setup's
/// first-update file and of lamp-update's round, by the file's date
/// (`at_unix_ms`), so the line is said once per file.
#[derive(Debug)]
struct FirstUpdateHold {
    file: PathBuf,
    /// When the file was last looked at, by the walk's clock.
    looked_us: Option<u64>,
    /// The file's date while it is there and owed.
    owed: Option<u64>,
    /// The file a `fetching` round was heard for.
    fetching: Option<u64>,
    /// The file the line was said for.
    told: Option<u64>,
    /// The walk has been held this voice start (its records).
    held: bool,
    /// The last owed file's date seen this voice start: a voice started
    /// by the switch itself sees it while the switch is watched.
    seen: Option<u64>,
    /// The file the done line was said for.
    done: Option<u64>,
    /// When the file was found gone with its update switched, by the walk's
    /// clock: the done line waits from then for a quiet moment.
    done_since_us: Option<u64>,
}

impl FirstUpdateHold {
    fn at(file: PathBuf) -> Self {
        Self {
            file,
            looked_us: None,
            owed: None,
            fetching: None,
            told: None,
            held: false,
            seen: None,
            done: None,
            done_since_us: None,
        }
    }
}

/// Whether lamp-update says now, on `update/status`, that its round brings a
/// newer build (its target read, or fetching on), said since `since_unix_ms` (the first-update file's
/// date) and not stale.
fn update_fetching(bus: Option<&lamp_bus::Bus>, since_unix_ms: u64) -> bool {
    bus.and_then(|bus| bus.latest(lamp_msgs::UpdateStatus::TOPIC).ok().flatten())
        .filter(|message| !message.expired && message.header.at_unix_ms >= since_unix_ms)
        .and_then(|message| message.parse::<lamp_msgs::UpdateStatus>().ok())
        // Before the switch only: a voice started by the switch itself
        // reads `switching` or `watching`, and never says it again.
        .is_some_and(|status| {
            status.brings_a_build() && matches!(status.now.as_str(), "checking" | "fetching")
        })
}

/// Whether lamp-update's last round, begun since `since_unix_ms` (the
/// first-update file's date), has ended for good: any end but lamp-update
/// switching itself, after which the new lamp-update takes another round.
/// The walk reads this as well as the file, since a lamp-update whose own
/// unit can't write setup's folder keeps the end in its records only.
fn update_ended(bus: Option<&lamp_bus::Bus>, since_unix_ms: u64) -> bool {
    bus.and_then(|bus| bus.latest(lamp_msgs::UpdateStatus::TOPIC).ok().flatten())
        .filter(|message| !message.expired)
        .and_then(|message| message.parse::<lamp_msgs::UpdateStatus>().ok())
        .filter(|status| status.now == "idle")
        .and_then(|status| status.last)
        .is_some_and(|last| {
            last.outcome != "self-switched"
                && last
                    .started_at_unix_ms
                    .map_or(last.at_unix_ms >= since_unix_ms, |started| {
                        started >= since_unix_ms
                    })
        })
}

/// Whether lamp-update's last round, begun since `since_unix_ms` (the
/// first-update file's date), ended by switching the lamp to its new build.
fn update_switched(bus: Option<&lamp_bus::Bus>, since_unix_ms: u64) -> bool {
    bus.and_then(|bus| bus.latest(lamp_msgs::UpdateStatus::TOPIC).ok().flatten())
        .filter(|message| !message.expired)
        .and_then(|message| message.parse::<lamp_msgs::UpdateStatus>().ok())
        .and_then(|status| status.last)
        .is_some_and(|last| {
            last.outcome == "switched"
                && last
                    .started_at_unix_ms
                    .map_or(last.at_unix_ms >= since_unix_ms, |started| {
                        started >= since_unix_ms
                    })
        })
}

/// What the body last said on a topic.
enum Heard<T> {
    Never,
    Stale,
    Fresh(T),
}

impl Heard<lamp_bus::Message> {
    /// A fresh word that does not parse is not evidence of anything.
    fn parsed<T: serde::de::DeserializeOwned>(self) -> Heard<T> {
        match self {
            Heard::Never => Heard::Never,
            Heard::Stale => Heard::Stale,
            Heard::Fresh(message) => message.parse().map_or(Heard::Stale, Heard::Fresh),
        }
    }
}

/// The onboarding file, when the switch is on and the path is absolute.
pub fn switched_on(switch: Option<&str>, file: Option<&str>) -> Option<PathBuf> {
    (switch == Some("on"))
        .then_some(file?)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.file_name().is_some())
}

/// A lamp with no privacy slide: `LAMP_PRIVACY_CONTROLS` exactly `no-slide`.
pub fn no_slide(privacy_controls: Option<&str>) -> bool {
    privacy_controls == Some(NO_SLIDE)
}

/// The opening of the walk's fixed lines, as the skill writes them.
const FIXED_OPENING: &str = "(Say only this, nothing before or after it: \"";

/// The exact words of one of the walk's fixed lines: `(Say only this,
/// nothing before or after it: "<words>")`, or the same with a trailer that
/// only forbids (` Do not ...)`, privacy's). The second route says them as
/// they are when its chat has not begun in time, rather than leaving the
/// walk's line unsaid (lamp-52e6, 28 Oct 16:42). Any other note (one that
/// asks the model to ask, wait or call) is none: it keeps the model path.
pub fn fixed_words(note: &str) -> Option<&str> {
    let rest = note.strip_prefix(FIXED_OPENING)?;
    let (words, trailer) = rest.split_once('"')?;
    let fixed = trailer == ")"
        || (trailer.starts_with(" Do not ") && trailer.ends_with(')') && !trailer.contains('"'));
    (fixed && !words.trim().is_empty()).then_some(words)
}

/// What marks one of the walk's own lines ([`own_line`]).
const OWN_MARK: &str = "(The lamp says this itself.) ";

/// A fixed line the walk says itself, never the model (#3769, lamp-52e6,
/// 30 Oct 08:22: given `how_you_sound`'s sentence prompt as a note, the
/// model said its own small talk, and the prompt still counted as played).
/// The second route says its words as they are and asks no chat
/// ([`own_words`]); the Live route's model still reads the fixed note after
/// the mark. A note not of the fixed form (an older file's) is left as it
/// is, the model's.
pub(crate) fn own_line(note: String) -> String {
    if fixed_words(&note).is_some() {
        format!("{OWN_MARK}{note}")
    } else {
        note
    }
}

/// `words` as one of the lamp's own lines ([`own_line`]): said as they are
/// and no chat asked. A skill's `text` while the model service refuses
/// (#4265); none for words a fixed line can't hold (a `"`).
pub(crate) fn said_as_is(words: &str) -> Option<String> {
    let line = format!("{FIXED_OPENING}{words}\")");
    fixed_words(&line).is_some().then(|| own_line(line))
}

/// The words of a line [`own_line`] marked, said as they are.
pub fn own_words(note: &str) -> Option<&str> {
    fixed_words(note.strip_prefix(OWN_MARK)?)
}

/// Whether the walk is under way, as the coordinator last read it
/// ([`Onboarding::under_way`]).
#[cfg(not(test))]
static UNDER_WAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Per test thread, so a test's walk never reaches another test's replies.
#[cfg(test)]
thread_local! {
    static UNDER_WAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The first update's waiting line, in the owner's language, while it
/// holds the walk ([`FIRST_UPDATE_WAIT_LINE`]); none otherwise.
#[cfg(not(test))]
static UPDATING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
// Per test thread, as `UNDER_WAY`.
#[cfg(test)]
thread_local! {
    static UPDATING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn set_updating(line: Option<String>) {
    #[cfg(not(test))]
    if let Ok(mut updating) = UPDATING.lock() {
        *updating = line;
    }
    #[cfg(test)]
    UPDATING.with(|updating| *updating.borrow_mut() = line);
}

/// The first update's waiting line as the walk set it, for the coordinator
/// to tell the second route's worker, another process (`WalkUnderWay`).
pub(crate) fn updating_line() -> Option<String> {
    #[cfg(not(test))]
    return UPDATING.lock().ok()?.clone();
    #[cfg(test)]
    UPDATING.with(|updating| updating.borrow().clone())
}

/// The words a person's line is answered with while the first update holds
/// the walk: said as they are, no chat asked.
pub(crate) fn updating_words() -> Option<String> {
    own_words(&updating_line()?).map(str::to_owned)
}

pub(crate) fn set_under_way(on: bool) {
    #[cfg(not(test))]
    UNDER_WAY.store(on, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    UNDER_WAY.set(on);
}

pub(crate) fn under_way_now() -> bool {
    #[cfg(not(test))]
    return UNDER_WAY.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    UNDER_WAY.get()
}

/// The face question in the skill's "who you are" note, which the
/// four-angle photos leave out ([`PHOTOS_ON_THE_NAMES_YES`]).
pub(crate) const FACE_QUESTION_ASKED: &str = "Only after a clear yes to their name, and only if you have remember_my_face, ask exactly this: \"May I remember your face, so I know you next time?\", and only after a clear yes call remember_my_face with their name.";
/// What the "who you are" note says instead with `LAMP_FACE_ANGLES`: the
/// name's yes is the one yes, and the lamp takes the photos itself.
pub(crate) const PHOTOS_ON_THE_NAMES_YES: &str = "Only after a clear yes to their name, call setup_step with step \"who_you_are\", outcome \"done\" and name, their name as they confirmed it, and ask nothing about their face: the lamp takes their photos itself next.";

/// The walk's focus (the owner, 9 Dec): while setup's walk is under way
/// the lamp does not chat; it stays on the walk until it is done. On unless
/// set to `off` exactly, in walk v1 (walk v2 has its own runtime and steer,
/// [`walk_v2::steer_note`]).
pub const FOCUS_ENVIRONMENT: &str = "LAMP_ONBOARDING_FOCUS";

/// Whether the walk's focus is on in this process ([`FOCUS_ENVIRONMENT`]).
/// A test's own thread says it ([`set_focus_for_test`]), off unless set.
pub(crate) fn focus_on() -> bool {
    #[cfg(test)]
    return FOCUS_FOR_TEST.get();
    #[cfg(not(test))]
    return std::env::var(FOCUS_ENVIRONMENT).ok().as_deref() != Some("off");
}

#[cfg(test)]
thread_local! {
    static FOCUS_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The walk's focus on or off on this test's thread.
#[cfg(test)]
pub(crate) fn set_focus_for_test(on: bool) {
    FOCUS_FOR_TEST.set(on);
}

/// Whether the focus holds now: on, walk v1, and the walk under way.
pub(crate) fn focused_now() -> bool {
    focus_on() && !walk_v2::on() && under_way_now()
}

/// The model's note for every turn while the walk's focus holds
/// ([`focused_now`]): the walk's own answers go on; anything else is not
/// done now, said so in one short sentence, and the step asked again.
pub(crate) const FOCUS_NOTE: &str = "(Setup is under way, and nothing else is done until it is finished. If their words answer what you last asked for setup, such as their name, a yes or a no, or that they touched you or called you, go on with setup as told. Never begin a setup question you were not given yourself, such as asking their name or about their face: the lamp asks each step itself. Never say you remembered or saved their face or name: the lamp keeps them itself. If they ask for anything else, do not do it and call no function for it: say in one short sentence, in their language, that you will get to it once setup is done, then ask your last setup question again, in the same words; if you have asked none yet, say only that setup begins in a moment.)";

/// [`FOCUS_NOTE`] while the focus holds; none otherwise.
pub(crate) fn focus_note() -> Option<String> {
    focused_now().then(|| FOCUS_NOTE.to_owned())
}

/// Whether `name` is a function the walk itself needs while its focus
/// holds: its own two, the face and name the walk keeps, the name declined,
/// a line not for the lamp, the name heard, the volume, and the few-tools
/// door to them. Nothing else: no search, weather, skills, tasks, memory,
/// timers, made skills, lights or apps' tools.
pub(crate) fn walk_tool(name: &str) -> bool {
    is_tool(name)
        || (!face_photos_on()
            && matches!(
                name,
                crate::known_faces::REMEMBER | crate::known_faces::FORGET
            ))
        || matches!(
            name,
            learn_later::DECLINED
                | crate::tools::NOT_FOR_ME
                | crate::attention::HEARD_MY_NAME
                | crate::second_provider::worker::MORE
        )
        || (name.starts_with("volume_") && !lamp_actions::is_app_call(name))
}

/// `tools` with only the walk's own ([`walk_tool`]) while `walk` and the
/// focus is on in walk v1; as they are otherwise.
pub(crate) fn focused(mut tools: Vec<Tool>, walk: bool) -> Vec<Tool> {
    if walk && focus_on() && !walk_v2::on() {
        tools.retain(|tool| walk_tool(&tool.name));
    }
    tools
}

/// The model's words for a turn on `line`: while the walk is under way,
/// without any step word ("Step three: ", "Last step: ", in any language)
/// that `line` does not say itself (#5809: answering a name, the model said
/// "Step three:" before its own words, the walk's next line being step
/// three). A step's own line, the walk's or the model's ask of it, keeps
/// its step word; the line's step word opening another ask is dropped with
/// it; outside the walk nothing is dropped.
pub(crate) fn model_words(text: String, line: &str, under_way: bool) -> String {
    if under_way {
        in_language::without_step_words(&text, line)
    } else {
        text
    }
}

/// Whether a reply's opening `pending` is held to its clause's end before
/// it is said: while the walk is under way, when it opens with a step word
/// or may yet ([`model_words`] reads the whole ask, not its first words).
pub(crate) fn may_open_a_step(pending: &str) -> bool {
    under_way_now() && in_language::may_open_a_step(pending)
}

#[cfg(test)]
mod model_words_tests {
    use super::model_words;

    const NOTE: &str =
        "(Say only this, nothing before or after it: \"Step three: Pet the top of my head.\")";

    #[test]
    fn a_model_reply_in_the_walk_drops_a_step_word_its_line_does_not_say() {
        let reply = "Lovely, Walter. Step three: I'd like to remember your face.";
        assert_eq!(
            model_words(reply.into(), "Walter.", true),
            "Lovely, Walter. I'd like to remember your face."
        );
        // In the owner's language, and cut off at a piece's end.
        assert_eq!(
            model_words("Bước ba: chạm vào đầu mình.".into(), "Walter.", true),
            "chạm vào đầu mình."
        );
        assert_eq!(
            model_words("Lovely. Last step:".into(), "Walter.", true),
            "Lovely."
        );
    }

    #[test]
    fn the_walks_own_line_keeps_its_step_word() {
        let words = "Step three: Pet the top of my head.";
        assert_eq!(model_words(words.into(), NOTE, true), words);
    }

    /// Tonight's B on 11091 (lamp-52e6, 9 Nov 21:46:42): the face yes's
    /// reply made up a step three, 12 s before the walk's own.
    #[test]
    fn a_made_up_ask_under_the_walks_next_step_word_is_dropped_with_it() {
        let line = format!("Yes, please. {NOTE}");
        assert_eq!(
            model_words(
                "Step three: tell me one thing you'd like me to keep in mind for you.".into(),
                &line,
                true
            ),
            ""
        );
        assert_eq!(
            model_words(
                "I'll know you now, Walter. Step three: tell me one thing you'd like me to keep in mind for you.".into(),
                &line,
                true
            ),
            "I'll know you now, Walter."
        );
        // The walk's ask in the model's own words keeps its step word.
        let words = "Step three: gently pet the top of my head.";
        assert_eq!(model_words(words.into(), NOTE, true), words);
        let words = "Step three: Pet the top of my head. Go ahead.";
        assert_eq!(model_words(words.into(), NOTE, true), words);
    }

    #[test]
    fn outside_the_walk_nothing_is_dropped() {
        let reply = "Step three: add the eggs.";
        assert_eq!(model_words(reply.into(), "How do I bake it?", false), reply);
    }
}

pub fn mailbox_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".told");
    PathBuf::from(name)
}

impl Onboarding {
    /// The service owns the sole I/O executor across all voice cycles.
    pub(crate) fn from_storage(
        client: storage::Client,
        definition: Arc<skill::Definition>,
    ) -> Option<Self> {
        let file = switched_on(
            std::env::var(ENVIRONMENT).ok().as_deref(),
            std::env::var(FILE_ENVIRONMENT).ok().as_deref(),
        )?;
        let mut walk = Self::with_definition(file, client, definition);
        walk.eyes = lamp_bus::Bus::from_environment().ok();
        walk.nudge = std::env::var(NUDGE_ENVIRONMENT).as_deref() == Ok("on");
        walk.first_tries = std::env::var(FIRST_TRIES_ENVIRONMENT).as_deref() == Ok("on");
        walk.make_on = std::env::var(crate::made_skill::ENVIRONMENT).as_deref() == Ok("on");
        if walk_v2::on() {
            walk.set_walk_v2();
            walk.start_gate = WalkStartGate::probe();
        }
        walk.set_app_leads_order();
        walk.harness_line = std::env::var(harness_line::ENVIRONMENT).as_deref() == Ok("on");
        if walk.harness_line {
            walk.harness_socket = harness_line::socket_from_environment();
        }
        walk.face_kept =
            std::env::var(crate::known_faces::ENVIRONMENT).is_ok_and(|socket| !socket.is_empty());
        // The face photos as their own step (`LAMP_FACE_ANGLES`, walk v1):
        // "who you are" keeps the name only, with no face question, and the
        // photos keep the face right after it (the owner, 9 Dec).
        if face_photos_on() && !walk.walk_v2 {
            walk.face_kept = false;
        }
        // As the second route's face save reads it: names checked too.
        walk.face_no_ask = !walk.walk_v2
            && walk.face_kept
            && crate::known_faces::face_no_ask_on()
            && std::env::var(crate::known_faces::NAMES_ENVIRONMENT).as_deref() == Ok("checked");
        walk.learn_later = !walk.walk_v2
            && learn_later::switched(
                std::env::var(learn_later::ENVIRONMENT).ok().as_deref(),
                walk.face_no_ask,
                std::env::var(crate::remember_speaker::ENVIRONMENT)
                    .ok()
                    .as_deref(),
            );
        if walk.learn_later {
            walk.learn_known = std::env::var(crate::known_faces::ENVIRONMENT)
                .ok()
                .map(PathBuf::from)
                .and_then(learn_later::start);
        }
        // The head pads' touches, from `--touch` Controls, only with the
        // voice's bus on.
        if std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() == Some("on") {
            walk.touches = walk.eyes.as_ref().and_then(|bus| {
                bus.subscribe_typed(
                    lamp_msgs::TouchEvent::TOPIC,
                    SUBSCRIBER,
                    lamp_msgs::TouchEvent::TYPE,
                )
                .ok()
            });
        }
        walk.no_slide = no_slide(
            std::env::var(crate::privacy_bus::ENVIRONMENT)
                .ok()
                .as_deref(),
        );
        walk.face_ask = std::env::var(FACE_EXPRESSIONS_ASK_ENVIRONMENT).as_deref() == Ok("on");
        if std::env::var(FIRST_UPDATE_ENVIRONMENT).as_deref() == Ok("on") {
            walk.first_update = Some(FirstUpdateHold::at(PathBuf::from(
                lamp_msgs::FIRST_UPDATE_FILE,
            )));
        }
        walk.language = crate::language::at_start();
        Some(walk)
    }

    #[cfg(test)]
    pub(crate) fn with_storage(file: PathBuf, storage: storage::Client) -> Self {
        Self::with_definition(file, storage, skill::fixture())
    }

    /// The walk Lamp leads by voice ([`walk_v2`]): its two steps and their
    /// words put in the order this voice snapshot holds; the file is as it is.
    pub(crate) fn set_walk_v2(&mut self) {
        let mut definition = (*self.definition).clone();
        walk_v2::extend(&mut definition);
        self.definition = Arc::new(definition);
        self.walk_v2 = true;
        // Unit fixtures explicitly model a new lamp. Production replaces this
        // with the asynchronous product-marker probe before the first poll.
        #[cfg(test)]
        {
            self.start_gate.product = ProductSetup::Absent;
        }
        self.face_flow.configure_words();
        self.nudge = false;
        // The approved v2 walk teaches one call in at most three attempts.
        // Existing acoustic calibration is neither replaced nor erased.
        self.near.three_calls = false;
        self.near.v2 = true;
    }

    /// With `LAMP_ONBOARDING_APP_LEADS` on (`app.on`), the walk's order
    /// without "how you sound" ([`app_leads::walk_order`]).
    pub(crate) fn set_app_leads_order(&mut self) {
        if !self.app.on || !self.definition.order.contains(&Step::HowYouSound) {
            return;
        }
        let mut definition = (*self.definition).clone();
        definition.order = app_leads::walk_order(&definition.order, true);
        self.definition = Arc::new(definition);
    }

    pub(crate) fn with_definition(
        file: PathBuf,
        storage: storage::Client,
        definition: Arc<skill::Definition>,
    ) -> Self {
        Self {
            file,
            definition,
            desired: Progress::default(),
            committed: Progress::default(),
            storage,
            initialized: false,
            start_gate: WalkStartGate::default(),
            started: false,
            storage_epoch: 0,
            storage_busy: true,
            storage_failed: false,
            dirty: false,
            erase_on_commit: false,
            flight: None,
            barrier: None,
            mailbox_revision: None,
            checkpoint_bytes: None,
            pending_records: Vec::new(),
            #[cfg(test)]
            fixture_storage: None,
            led: None,
            owed: None,
            owed_after: None,
            closing: None,
            opener_said: false,
            waiting_since_us: None,
            invited: false,
            opener_turn: None,
            opener_asking: None,
            opener_unsaid: 0,
            intro_cut: None,
            seen_us: None,
            read_us: None,
            finished_recorded: false,
            owed_note: OwedNote::default(),
            hello_after_us: None,
            lamp_spoke_last: false,
            records: Vec::new(),
            eyes: None,
            available: Step::available,
            gesture: None,
            privacy_flow: PrivacyFlow::default(),
            near: {
                let mut near = near::NearFlow::default();
                near.three_calls = near::THREE_CALLS;
                near
            },
            giving: giving_way::GivingWayFlow::default(),
            unix_clock: unix_ms,
            no_slide: false,
            face_ask: false,
            face_saved_unasked: false,
            face_saved_name: None,
            language: None,
            untranslated: false,
            faces_in_view: None,
            looked: None,
            felt: None,
            goals: None,
            body_heard: false,
            nudge: false,
            first_tries: false,
            walk_v2: false,
            make_on: false,
            state_key: None,
            answer_opened_unix_ms: None,
            name_answer_since_us: None,
            name_invitation: None,
            required_face_complete: false,
            failed_why: Vec::new(),
            face_flow: required_face_flow::Flow::default(),
            asked_told: None,
            sit_photos: SitPhotos::Idle,
            app: app_leads::Lead::from_environment(),
            playing: None,
            words_turn: None,
            playing_words: String::new(),
            voice_paused: false,
            coached: std::collections::BTreeMap::new(),
            reask: None,
            reasked: None,
            paused_gone_since_us: None,
            paused_offered: false,
            asked_held_us: None,
            asked_lead_done: false,
            harness_line: false,
            harness_socket: None,
            harness_read: None,
            harness_spawn: harness_line::spawn,
            model_refusing: false,
            model_held: false,
            first_update: None,
            line_moment: None,
            face_kept: false,
            face_no_ask: false,
            learn_later: false,
            learn_known: None,
            moment: learn_later::Moment::default(),
            released: true,
            near_since: None,
            touches: None,
            pet_response_until_us: None,
            touch_later: false,
            counted: true,
            redoing_one: None,
        }
    }

    /// Whether Controls said a touch on the head pads since the last look.
    /// Never waits; what is read is only this, never kept.
    fn head_touched(&mut self) -> bool {
        let Some(touches) = self.touches.as_mut() else {
            return false;
        };
        let mut touched = false;
        for _ in 0..8 {
            let Ok(Some(message)) = touches.recv(std::time::Duration::ZERO) else {
                break;
            };
            touched |= !message.expired
                && message.header.source == "controls"
                && message.parse::<lamp_msgs::TouchEvent>().is_ok_and(|event| {
                    event.check().is_ok()
                        && event.enabled
                        && event.source == lamp_msgs::TouchSource::Head
                });
        }
        touched
    }

    /// Fixture construction waits outside the production input loop.
    #[cfg(test)]
    pub(crate) fn at(file: PathBuf) -> Self {
        let owner = storage::ServiceStorage::start(storage::Paths {
            progress: file.clone(),
            checkpoint: file.parent().unwrap().join("privacy-pending.json"),
            mailbox: mailbox_of(&file),
            near_call: file.parent().unwrap().join("near-call.json"),
            room_sounds: file.parent().unwrap().join("room-sounds.json"),
            room_sounds_group: None,
            noticing_by_default: false,
        })
        .unwrap();
        let mut walk = Self::with_storage(file, owner.client());
        walk.fixture_storage = Some(owner);
        walk.drain_storage_for_test(0);
        walk
    }

    fn storage_idle(&self) -> bool {
        self.initialized
            && !self.storage_failed
            && !self.storage_busy
            && !self.dirty
            && self.flight.is_none()
            && self.barrier.is_none()
    }

    fn storage_failed(&mut self, error: impl std::fmt::Display) {
        if !self.storage_failed {
            self.records
                .push(json!({"kind":"onboarding_storage_failed","error":error.to_string()}));
        }
        self.storage_failed = true;
        self.privacy_flow.offer = None;
        self.privacy_flow.attempt = None;
        self.privacy_flow.pending_result = None;
        self.forget_near();
        self.forget_giving();
        self.owed = None;
        self.owed_after = None;
        self.closing = None;
        self.gesture = None;
    }

    /// One bounded completion snapshot; all filesystem work belongs to storage.
    pub(crate) fn poll_storage(&mut self, now_us: u64) {
        if self.walk_v2 {
            self.start_gate.poll();
        }
        let snapshot = match self.storage.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
            Err(error) => {
                self.storage_failed(error);
                return;
            }
        };
        if let Some(error) = snapshot.failed.as_ref() {
            self.storage_failed(error);
            self.storage_busy = snapshot.busy;
            if let Some((revision, lines)) = snapshot.mailbox {
                if self.mailbox_revision != Some((snapshot.epoch, revision)) {
                    self.mailbox_revision = Some((snapshot.epoch, revision));
                    self.apply_mailbox(&lines, now_us);
                }
                // A contended acknowledgement retries next poll without
                // applying the already-consumed batch a second time.
                if let Err(error) = self.storage.ack_mailbox(revision)
                    && error.kind() != io::ErrorKind::WouldBlock
                {
                    self.storage_failed(error);
                }
            }
            // Failed storage never retries a write on its own. Its bounded
            // mailbox read remains available so an explicit redo can fence it.
            if self.storage_failed
                && !snapshot.busy
                && self
                    .read_us
                    .is_none_or(|at| now_us.saturating_sub(at) >= READ_EVERY_US)
                && let Ok(storage::Submit::Queued(_)) = self.storage.read_mailbox()
            {
                self.read_us = Some(now_us);
                self.storage_busy = true;
            }
            return;
        }
        self.storage_busy = snapshot.busy;
        if self.initialized && snapshot.epoch != self.storage_epoch {
            // Fence visibility changes immediately, even while its disk barrier
            // waits behind an older write. It cannot leave old proof usable.
            self.storage_epoch = snapshot.epoch;
            self.initialized = false;
            self.flight = None;
            self.barrier = None;
            self.dirty = false;
            self.erase_on_commit = false;
            self.pending_records.clear();
            self.owed = None;
            self.owed_after = None;
            self.closing = None;
            self.led = None;
            self.privacy_flow.offer = None;
            self.privacy_flow.attempt = None;
            self.privacy_flow.pending_result = None;
            self.privacy_flow.loaded = false;
            self.forget_near();
            self.forget_giving();
            self.checkpoint_bytes = None;
        }
        if !snapshot.ready {
            return;
        }
        if !self.initialized {
            let Some(progress) = snapshot.progress.clone() else {
                return;
            };
            self.desired = progress.clone();
            if self.walk_v2 {
                self.voice_paused = progress.walk_v2_paused;
                self.desired.walk_v2_evidence_generation =
                    self.desired.walk_v2_evidence_generation.max(1);
                if progress.walk_v2_face_receipt.is_none()
                    && let Some(legacy) = self.desired.steps.remove(Step::WhoYouAre.name())
                {
                    self.desired.walk_v2_legacy_who.get_or_insert(legacy);
                }
            }
            // Only as this voice cycle starts, never after a fence in it:
            // a prompt it offered stays its own to give back (#3754).
            if !std::mem::replace(&mut self.started, true) {
                self.desired.give_unheard_back(self.walk_v2);
            }
            self.park_out_of_order(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs()),
                now_us,
            );
            self.dirty = self.desired != progress;
            self.committed = progress;
            self.storage_epoch = snapshot.epoch;
            self.initialized = true;
            self.keep_harness_read();
        }
        let completed_barrier = self
            .barrier
            .is_some_and(|tag| tag.epoch == snapshot.epoch && tag.revision <= snapshot.revision);
        let completed = self
            .flight
            .is_some_and(|tag| tag.epoch == snapshot.epoch && tag.revision <= snapshot.revision)
            || self.barrier.is_some_and(|tag| {
                tag.epoch == snapshot.epoch && tag.revision <= snapshot.revision
            });
        if completed {
            if let Some(progress) = snapshot.progress.clone() {
                self.committed = progress;
            }
            self.flight = None;
            self.barrier = None;
            if completed_barrier {
                self.privacy_flow.erase_pending = false;
                self.privacy_flow.attempt = None;
                self.privacy_flow.loaded = true;
            }
            // The latest desired snapshot wins over any older completed one.
            self.dirty = self.desired != self.committed;
            if !self.dirty {
                self.records.append(&mut self.pending_records);
                self.erase_on_commit = false;
            }
        }
        self.near_stored(snapshot.epoch, snapshot.revision, now_us);
        self.checkpoint_bytes = snapshot.checkpoint;
        self.prepare_start_control();
        if let Some((revision, lines)) = snapshot.mailbox {
            if self.mailbox_revision != Some((snapshot.epoch, revision)) {
                self.mailbox_revision = Some((snapshot.epoch, revision));
                self.apply_mailbox(&lines, now_us);
            }
            if let Err(error) = self.storage.ack_mailbox(revision)
                && error.kind() != io::ErrorKind::WouldBlock
            {
                self.storage_failed(error);
            }
        }
        if self.storage_failed || self.storage_busy || self.barrier.is_some() {
            return;
        }
        if self.dirty && self.flight.is_none() {
            match self
                .storage
                .commit(self.desired.clone(), self.erase_on_commit)
            {
                Ok(storage::Submit::Queued(tag)) => {
                    self.flight = Some(tag);
                    self.storage_busy = true;
                }
                Ok(storage::Submit::Busy) => self.storage_busy = true,
                Ok(storage::Submit::Closed) => self.storage_failed("storage is closed"),
                Err(error) => self.storage_failed(error),
            }
        } else if self.flight.is_none()
            && self
                .read_us
                .is_none_or(|at| now_us.saturating_sub(at) >= READ_EVERY_US)
        {
            match self.storage.read_mailbox() {
                Ok(storage::Submit::Queued(_)) => {
                    self.read_us = Some(now_us);
                    self.storage_busy = true;
                }
                Ok(storage::Submit::Busy) => self.storage_busy = true,
                Ok(storage::Submit::Closed) => self.storage_failed("storage is closed"),
                Err(error) => self.storage_failed(error),
            }
        }
    }

    fn fence_storage(&mut self) {
        if self.storage_failed {
            return;
        }
        match self.storage.fence(Some(self.desired.clone())) {
            Ok(tag) => {
                self.storage_epoch = tag.epoch;
                self.barrier = Some(tag);
                self.flight = None;
                self.storage_busy = true;
                self.dirty = true;
                self.checkpoint_bytes = None;
            }
            Err(error) => self.storage_failed(error),
        }
    }

    /// The step words off, for tests that pin a step's own line (#4080).
    #[cfg(test)]
    pub(crate) fn uncounted_for_test(&mut self) {
        self.counted = false;
    }

    #[cfg(test)]
    pub(crate) fn drain_storage_for_test(&mut self, now_us: u64) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            self.poll_storage(now_us);
            assert!(!self.storage_failed, "fixture storage failed");
            if self.storage_idle() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "fixture storage did not settle"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Memory-only context. The profile's location is trusted input, never
    /// inferred from a model or from an unverified observation. Without a
    /// receipt source (`LAMP_PRIVACY_CONTROLS=on`; the GPIO worker sends no
    /// receipt) no offer can ever be made, so the step is not available.
    pub(crate) fn set_privacy_context(
        &mut self,
        epoch: privacy::Epoch,
        receipt_source: bool,
        receipt: Option<PrivacyReceipt>,
        verified_location: Option<&str>,
    ) {
        let location = verified_location
            .filter(|_| receipt_source)
            .filter(|value| {
                !value.trim().is_empty()
                    && value.chars().count() <= 160
                    && !value.chars().any(char::is_control)
            })
            .map(str::to_owned);
        let source_changed = self.privacy_flow.attempt.as_ref().is_some_and(|attempt| {
            let prior = attempt.last_acquisition();
            receipt.as_ref().is_some_and(|receipt| {
                receipt.controls_session != prior.controls_session
                    || receipt.physical.reader_session_id != prior.physical.reader_session_id
                    || receipt.physical.stamp.clock_id != prior.physical.stamp.clock_id
            })
        });
        if source_changed
            || self
                .privacy_flow
                .context
                .as_ref()
                .is_some_and(|old| old.epoch != epoch)
        {
            self.invalidate_privacy(privacy::Invalidation::SourceRestart);
        }
        self.privacy_flow.context = Some(PrivacyContext {
            epoch,
            receipt,
            location,
        });
    }

    fn privacy_path(&self) -> PathBuf {
        self.file
            .parent()
            .expect("absolute onboarding file")
            .join("privacy-pending.json")
    }

    fn privacy_available(&self) -> bool {
        !self.privacy_flow.waited_out
            && self
                .privacy_flow
                .context
                .as_ref()
                .is_some_and(|context| context.location.is_some())
    }

    /// Whether this voice has the step now: privacy only with a verified
    /// location and receipts, how they sound only with the near-call path,
    /// touch only with Controls' touches to read.
    /// Where `step` stands in the walk (#4080): its place among the steps
    /// in `order` that are available, and how many those are, so a step
    /// with no hardware never makes the count wrong. None with the counter
    /// off, for a one-step redo, or for a step out of the order.
    fn step_count(&self, step: Step) -> Option<(usize, usize)> {
        if !self.counted || self.redoing_one == Some(step) {
            return None;
        }
        let offered: Vec<Step> = self
            .definition
            .order
            .iter()
            .copied()
            .filter(|step| self.step_available(*step))
            .collect();
        let at = offered.iter().position(|offered| *offered == step)?;
        Some((at + 1, offered.len()))
    }

    /// What the last line [`Self::tick_line`] gave is, for `lamp/did`.
    pub(crate) fn line_moment(&self) -> Option<crate::did_voice::Moment> {
        self.line_moment
    }

    /// What `note` is: an update line, or a line of the step now led with its
    /// number in the walk's order (the steps this voice has, as the counter
    /// counts them, whether or not it is shown).
    fn moment_of(&self, note: &str) -> crate::did_voice::Moment {
        use crate::did_voice::Moment;
        if note.contains(FIRST_UPDATE_LINE) || note.contains(FIRST_UPDATE_DONE_LINE) {
            return Moment::UpdateLine;
        }
        let place = self.led.as_ref().and_then(|led| {
            self.definition
                .order
                .iter()
                .copied()
                .filter(|step| self.step_available(*step))
                .position(|step| step == led.step)
        });
        Moment::Onboarding(place.and_then(|at| u8::try_from(at + 1).ok()))
    }

    /// A step's first ask with its counter (#4080): "Step N of M." opens
    /// its line; the walk's intro also says how many steps there are.
    fn counted_note(&self, step: Step, note: String, intro: bool) -> String {
        if self.walk_v2 {
            return note;
        }
        match self.step_count(step) {
            Some((at, of)) => {
                in_language::with_counter(&note, in_language::Counter::Step { at, of, intro })
            }
            None => note,
        }
    }

    fn step_available(&self, step: Step) -> bool {
        match step {
            Step::Privacy => self.privacy_available(),
            // Led from the app, it says and hears nothing: always there.
            Step::HowYouSound => self.app.on || self.walk_v2 || self.near_available(),
            Step::RoomSounds => self.no_slide,
            Step::FaceExpressions => self.face_ask,
            Step::GivingWay => self.giving_way_available(),
            Step::Touch => (self.available)(step) && self.touches.is_some(),
            Step::MakeSkill => (self.available)(step) && self.make_on,
            _ => (self.available)(step),
        }
    }

    fn privacy_open_receipt(&self, now_us: u64) -> Option<privacy::Acquisition> {
        let context = self.privacy_flow.context.as_ref()?;
        let receipt = context.receipt.as_ref()?;
        (receipt.physical.muted == Some(false)
            && receipt.physical.fault.is_none()
            && receipt.physical.fresh_at(&context.epoch.clock_id, now_us))
        .then(|| privacy::Acquisition {
            controls_session: receipt.controls_session.clone(),
            physical: receipt.physical.clone(),
        })
    }

    pub(crate) fn privacy_pending(&self) -> lamp_msgs::OnboardingPending {
        let invitations = self
            .privacy_flow
            .offer
            .as_ref()
            .map(|offer| lamp_msgs::OnboardingInvitation {
                invitation: offer.token,
                generation: self.privacy_flow.generation,
                attempt: offer.attempt,
                step: lamp_msgs::OnboardingStep::Privacy,
                ready: offer.ready && offer.persisted && !offer.claimed && self.storage_idle(),
            })
            .into_iter()
            .collect();
        lamp_msgs::OnboardingPending {
            invitations,
            walk: false,
            done_at_unix_ms: self.committed.done_at_unix_ms,
            ..Default::default()
        }
    }

    /// Only the core skill's exact current eligible token obtains words. The
    /// coordinator still checks its normal readiness before calling this.
    pub(crate) fn take_privacy_invitation(&mut self, token: u64, now_us: u64) -> Option<String> {
        if !self.storage_idle() {
            return None;
        }
        let baseline = self.privacy_open_receipt(now_us)?;
        if !privacy::armable(
            &self.privacy_flow.context.as_ref()?.epoch,
            &baseline,
            now_us,
        ) {
            return None;
        }
        if self
            .seen_us
            .is_none_or(|seen| now_us.saturating_sub(seen) > FRESH_MS * 1_000)
        {
            return None;
        }
        let location = self.privacy_flow.context.as_ref()?.location.as_deref()?;
        let offer = self.privacy_flow.offer.as_mut()?;
        if offer.token != token || !offer.ready || !offer.persisted || offer.claimed {
            return None;
        }
        offer.claimed = true;
        offer.ready = false;
        offer.claimed_us = now_us;
        Some(self.definition.privacy_invitation(
            self.desired.steps.contains_key(Step::Privacy.name()),
            location,
        ))
    }

    /// Arms the attempt as the invitation's turn begins, not when it ends:
    /// a close while the lamp is still saying it counts, and the mute stops
    /// the words as any physical mute does (the lead's 52e6 run, 21 October).
    pub(crate) fn bind_privacy_invitation(
        &mut self,
        token: u64,
        voice_boot: BootId,
        turn: u64,
    ) -> bool {
        let Some(offer) = self.privacy_flow.offer.as_ref() else {
            return false;
        };
        if offer.token != token || !offer.claimed || offer.bound.is_some() || turn == 0 {
            return false;
        }
        let began_us = offer.claimed_us;
        let armed = self.privacy_flow.context.as_ref().and_then(|context| {
            self.privacy_open_receipt(began_us).map(|baseline| {
                privacy::Attempt::arm(
                    context.epoch.clone(),
                    privacy::Invitation {
                        voice_boot,
                        turn,
                        delivered_at_us: began_us,
                    },
                    baseline,
                    began_us,
                )
            })
        });
        let Some(Ok(attempt)) = armed else {
            // The words are being said already: spending a try here would
            // leave a close during them with nothing to answer. The same try
            // is offered again once the switch reads open and it is quiet;
            // the offer's give-up still bounds a failure that keeps coming.
            if let Some(offer) = self.privacy_flow.offer.as_mut() {
                offer.claimed = false;
                offer.ready = false;
            }
            self.records
                .push(json!({"kind":"onboarding_privacy_arm_failed","turn":turn,"at_us":began_us}));
            return false;
        };
        self.privacy_flow.attempt = Some(attempt);
        self.privacy_flow.camera_token = fresh_token().ok();
        self.look_for_receipt_eyes();
        if let Some(offer) = self.privacy_flow.offer.as_mut() {
            offer.bound = Some((voice_boot, turn));
        }
        self.records
            .push(json!({"kind":"onboarding_privacy_armed","turn":turn,"at_us":began_us}));
        true
    }

    pub(crate) fn privacy_invitation_binding(&self) -> Option<(BootId, u64)> {
        self.privacy_flow
            .offer
            .as_ref()
            .and_then(|offer| offer.bound)
    }

    pub(crate) fn privacy_invitation_refused(&mut self, token: u64, now_us: u64) {
        if self
            .privacy_flow
            .offer
            .as_ref()
            .is_none_or(|offer| offer.token != token || offer.bound.is_some())
        {
            return;
        }
        self.retry_privacy(now_us);
    }

    fn retry_privacy(&mut self, now_us: u64) {
        self.privacy_flow.offer = None;
        self.privacy_flow.failures = self.privacy_flow.failures.saturating_add(1);
        self.privacy_flow.retry_after_us = now_us.saturating_add(1_000_000);
        if self.privacy_flow.failures >= 2 {
            self.privacy_flow.pending_result = Some((Outcome::Skipped, None));
        }
    }

    /// Called on the existing attributable whole-turn playback result. The
    /// attempt was armed as the turn began; an invitation not heard through
    /// (cut off, no audio) drops it and is offered again within the two-try
    /// budget. One said through with a gap was heard: its attempt stays
    /// armed, as after a whole one (lamp-29e7's re-test, #3702). A physical mute while it is said never
    /// gets here: that cycle ends with the close as its candidate.
    pub(crate) fn privacy_invitation_finished(
        &mut self,
        voice_boot: BootId,
        turn: u64,
        delivery: Delivery,
        now_us: u64,
    ) {
        if self.privacy_invitation_binding() != Some((voice_boot, turn)) {
            return;
        }
        let attempt = self.privacy_flow.offer.take().map(|offer| offer.attempt);
        if !matches!(delivery, Delivery::Whole | Delivery::Gapped) {
            // Nothing of an armed attempt was persisted: dropping it is enough.
            if self
                .privacy_flow
                .attempt
                .as_ref()
                .is_some_and(|attempt| attempt.phase() == privacy::Phase::Armed)
            {
                self.privacy_flow.attempt = None;
                self.privacy_flow.camera_token = None;
            }
            if delivery == Delivery::Unsaid {
                self.privacy_unsaid(attempt, now_us);
            } else {
                self.retry_privacy(now_us);
            }
        }
    }

    /// Never said, never asked (#3754): offered again without spending a
    /// try, [`MOST_UNSAID`] times at most, then `not_available`.
    fn privacy_unsaid(&mut self, attempt: Option<u64>, now_us: u64) {
        if let Some(attempt) = attempt
            && u64::from(self.desired.privacy_invitation_tries) == attempt
        {
            self.desired.privacy_invitation_tries =
                u8::try_from(attempt.saturating_sub(1)).unwrap_or(0);
            self.save();
        }
        let flow = &mut self.privacy_flow;
        flow.offer = None;
        flow.unsaid = flow.unsaid.saturating_add(1);
        let again = flow.unsaid <= MOST_UNSAID;
        if again {
            flow.retry_after_us = now_us.saturating_add(1_000_000);
        }
        self.records.push(json!({"kind":"onboarding_privacy_try",
            "why":NOT_SAID,"offered_again":again,"at_us":now_us}));
        if !again {
            self.invalidate_privacy(privacy::Invalidation::FenceFailure);
            self.finish(Step::Privacy, Outcome::NotAvailable, None, now_us);
        }
    }

    /// Memory only, before revocation. The service persists this candidate only
    /// after the ordinary physical-mute teardown has verifiably succeeded.
    pub(crate) fn take_close_candidate(
        &mut self,
        receipt: &PrivacyReceipt,
        now_us: u64,
    ) -> Option<privacy::Checkpoint> {
        if self.privacy_flow.erase_pending {
            self.privacy_flow.attempt = None;
            return Some(privacy::Checkpoint::discard(self.privacy_path()));
        }
        let mut attempt = self.privacy_flow.attempt.take()?;
        if attempt.phase() != privacy::Phase::Armed {
            self.privacy_flow.attempt = Some(attempt);
            return None;
        }
        let acquisition = privacy::Acquisition {
            controls_session: receipt.controls_session.clone(),
            physical: receipt.physical.clone(),
        };
        let early = acquisition.physical.stamp.at_us <= attempt.delivered_at_us();
        self.mark_tried(Step::Privacy);
        match attempt.observe_close(acquisition, now_us) {
            Ok(()) => Some(privacy::Checkpoint::new(attempt, self.privacy_path())),
            // A slide read just before the invitation began is the person
            // acting early, not a failed check: offer it again.
            Err(_) if early => {
                self.privacy_flow.erase_pending = true;
                self.retry_privacy(now_us);
                Some(privacy::Checkpoint::discard(self.privacy_path()))
            }
            Err(_) => {
                self.privacy_flow.erase_pending = true;
                self.privacy_flow.pending_result = Some((Outcome::Failed, None));
                self.privacy_flow.attempt = Some(attempt);
                Some(privacy::Checkpoint::discard(self.privacy_path()))
            }
        }
    }

    /// While an attempt is armed, look whether eyes that give receipts are
    /// on the bus and keep the answer for the mute. Bus I/O: never called
    /// on the mute path.
    fn look_for_receipt_eyes(&mut self) {
        if self
            .privacy_flow
            .attempt
            .as_ref()
            .is_some_and(|attempt| attempt.phase() == privacy::Phase::Armed)
        {
            self.privacy_flow.eyes_give_receipts = eyes_give_receipts(self.eyes.as_ref());
        }
    }

    /// [`Onboarding::take_close_candidate`] for a cycle whose eyes have
    /// just been told no: when eyes that give receipts were on the bus at
    /// the last look, the close also waits for theirs, and they are asked
    /// for it (#1802). Memory and the one non-blocking send only: what the
    /// bus said and the token were read when the attempt was armed.
    ///
    /// Also hands back the walk's records, these camera ones among them:
    /// the mute ends the cycle at once, before the loop would take them,
    /// so the caller writes them to the session's trace (memory) itself.
    pub(crate) fn take_close_candidate_telling(
        &mut self,
        receipt: &PrivacyReceipt,
        now_us: u64,
        eyes: Option<&mut crate::body_link::EyesLink>,
    ) -> (Option<privacy::Checkpoint>, Vec<Value>) {
        let checkpoint = self.close_candidate_telling(receipt, now_us, eyes);
        (checkpoint, self.take_records())
    }

    fn close_candidate_telling(
        &mut self,
        receipt: &PrivacyReceipt,
        now_us: u64,
        eyes: Option<&mut crate::body_link::EyesLink>,
    ) -> Option<privacy::Checkpoint> {
        let checkpoint = self.take_close_candidate(receipt, now_us)?;
        let Some(eyes) = eyes else {
            return Some(checkpoint);
        };
        if checkpoint.is_discard() {
            return Some(checkpoint);
        }
        if !self.privacy_flow.eyes_give_receipts {
            self.records.push(
                json!({"kind":"onboarding_privacy_camera","state":"not_available","at_us":now_us}),
            );
            return Some(checkpoint);
        }
        let Some(token) = self.privacy_flow.camera_token.take() else {
            return Some(checkpoint);
        };
        let camera = privacy::CameraClose {
            token,
            asked_unix_ms: unix_ms(),
        };
        checkpoint.expect_camera(camera);
        if checkpoint.camera() == Some(camera) {
            eyes.ask_close_receipt(token);
            self.records
                .push(json!({"kind":"onboarding_privacy_camera","state":"asked","at_us":now_us}));
        }
        Some(checkpoint)
    }

    /// No I/O here: close, software mute and input faults must revoke first.
    pub(crate) fn invalidate_privacy(&mut self, why: privacy::Invalidation) {
        let work = self.privacy_flow.attempt.is_some()
            || self.privacy_flow.offer.is_some()
            || self.privacy_flow.pending_result.is_some()
            || self.checkpoint_bytes.is_some()
            || self.desired.privacy_done_attempt != self.committed.privacy_done_attempt;
        if let Some(attempt) = self.privacy_flow.attempt.as_mut() {
            attempt.invalidate(why);
        }
        self.privacy_flow.offer = None;
        self.privacy_flow.attempt = None;
        self.privacy_flow.pending_result = None;
        self.privacy_flow.last_open = None;
        if !work {
            return;
        }
        // A delayed Done write may still reach disk; fence orders its durable
        // replacement and deletion before any new tutorial offer is possible.
        if self.desired.privacy_done_attempt != self.committed.privacy_done_attempt {
            match self.committed.steps.get("privacy").cloned() {
                Some(kept) => {
                    self.desired.steps.insert("privacy".into(), kept);
                }
                None => {
                    self.desired.steps.remove("privacy");
                }
            }
            self.desired.privacy_done_attempt = self.committed.privacy_done_attempt;
        }
        self.pending_records.retain(|row| row["step"] != "privacy");
        self.owed = None;
        self.owed_after = None;
        self.closing = None;
        self.privacy_flow.erase_pending = true;
        self.fence_storage();
    }

    /// Polling and evidence qualification never perform filesystem I/O.
    /// A completion says storage finished, not that a physical sample is fresh.
    pub(crate) fn maintain_privacy(&mut self, now_us: u64, normal_ready: bool) -> io::Result<()> {
        self.poll_storage(now_us);
        if !normal_ready || !self.storage_idle() {
            return Ok(());
        }
        let Some(context) = self.privacy_flow.context.as_ref() else {
            return Ok(());
        };
        if !self.privacy_flow.loaded {
            self.privacy_flow.loaded = true;
            if let Some(bytes) = self.checkpoint_bytes.as_ref() {
                match privacy::Attempt::from_bytes(bytes, &context.epoch, now_us) {
                    Ok(attempt) if attempt.phase() == privacy::Phase::Closed => {
                        if self.committed.privacy_done_attempt == Some(attempt.id()) {
                            self.privacy_flow.erase_pending = true;
                        }
                        self.privacy_flow.attempt = Some(attempt);
                    }
                    Ok(attempt) => {
                        self.privacy_flow.attempt = Some(attempt);
                        self.privacy_flow.erase_pending = true;
                    }
                    Err(error) => {
                        self.records.push(json!({"kind":"onboarding_privacy_recovery_refused","error":error.to_string(),"at_us":now_us}));
                        self.privacy_flow.erase_pending = true;
                    }
                }
            }
            // Even a RAM snapshot load is not a physical observation. Recheck
            // the current receipt and ordinary readiness on the next pass.
            return Ok(());
        }
        if self.privacy_flow.erase_pending {
            self.privacy_flow.attempt = None;
            self.privacy_flow.erase_pending = false;
            self.fence_storage();
            return Ok(());
        }
        if let Some(offer) = self
            .privacy_flow
            .offer
            .as_mut()
            .filter(|offer| !offer.persisted)
        {
            if u64::from(self.committed.privacy_invitation_tries) >= offer.attempt {
                offer.persisted = true;
            } else {
                self.desired.privacy_invitation_tries =
                    u8::try_from(offer.attempt).unwrap_or(u8::MAX);
                self.save();
                self.poll_storage(now_us);
                return Ok(());
            }
        }
        if let Some(receipt) = self.privacy_open_receipt(now_us) {
            let key = (
                receipt.controls_session.clone(),
                receipt.physical.reader_session_id.clone(),
                receipt.physical.stamp.sequence,
            );
            if self.privacy_flow.last_open.as_ref() != Some(&key)
                && let Some(attempt) = self.privacy_flow.attempt.as_mut()
                && attempt.phase() == privacy::Phase::Closed
            {
                self.privacy_flow.last_open = Some(key);
                match attempt.observe_open(receipt, now_us, true) {
                    Ok(privacy::OpenOutcome::Done) => {
                        let camera = attempt
                            .camera()
                            .map(|close| camera_receipt(self.eyes.as_ref(), close));
                        if let Some(proof) = camera {
                            self.records.push(json!({"kind":"onboarding_privacy_camera",
                                "state": if proof.is_ok() { "proven" } else { "not_proven" },
                                "why": proof.err(),"at_us":now_us}));
                        }
                        self.privacy_flow.camera_proven = camera == Some(Ok(()));
                        self.privacy_flow.pending_result = Some(match camera {
                            // The camera was to be proven and was not: the
                            // check failed, whatever the microphones did.
                            Some(Err(_)) => (Outcome::Failed, None),
                            _ => (Outcome::Done, Some(attempt.id())),
                        })
                    }
                    Ok(privacy::OpenOutcome::WaitingForReadiness) => {}
                    Ok(privacy::OpenOutcome::Expired) | Err(_) => {
                        self.privacy_flow.pending_result = Some((Outcome::Failed, None))
                    }
                }
            }
        }
        if let Some((outcome, attempt_id)) = self.privacy_flow.pending_result.take() {
            self.desired.steps.insert(
                Step::Privacy.name().into(),
                Kept {
                    outcome,
                    at_unix_s: unix_ms() / 1000,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: self
                        .desired
                        .steps
                        .get(Step::Privacy.name())
                        .filter(|_| outcome == Outcome::Later)
                        .map_or(0, |kept| kept.later_offers),
                    ended_at_unix_ms: Some(unix_ms()),
                },
            );
            self.desired.privacy_done_attempt = attempt_id;
            self.privacy_flow.offer = None;
            self.privacy_flow.attempt = None;
            self.led = None;
            self.pending_records.push(
                json!({"kind":"onboarding_step","step":"privacy","outcome":outcome,"at_us":now_us}),
            );
            let camera = std::mem::take(&mut self.privacy_flow.camera_proven);
            self.owed = Some(match outcome {
                Outcome::Done if camera => self.definition.words.privacy_done_camera.clone(),
                Outcome::Done => self.definition.words.privacy_done.clone(),
                Outcome::Later => self.later_line(Step::Privacy),
                _ => self.definition.words.privacy_failed.clone(),
            });
            self.erase_on_commit = true;
            self.save();
            self.poll_storage(now_us);
        }
        Ok(())
    }

    fn privacy_tick(&mut self, now_us: u64, quiet_us: u64, can_speak: bool, person_present: bool) {
        if self.privacy_flow.maintenance_failed
            || !self.privacy_flow.loaded
            || self.privacy_flow.pending_result.is_some()
            || self.privacy_flow.attempt.is_some()
        {
            return;
        }
        if self.privacy_flow.generation == 0 {
            let Ok(generation) = fresh_token() else {
                return;
            };
            self.privacy_flow.generation = generation;
        }
        let ready = can_speak
            && person_present
            && quiet_us >= START_QUIET_US
            && self.privacy_open_receipt(now_us).is_some();
        if let Some(offer) = self.privacy_flow.offer.as_mut() {
            offer.ready = ready && !offer.claimed;
            if offer.bound.is_none()
                && now_us.saturating_sub(offer.offered_us) >= STEP_GIVE_UP_US
                && quiet_us >= TIMED_OUT_QUIET_US
            {
                self.retry_privacy(now_us);
            }
            return;
        }
        if self.desired.privacy_invitation_tries >= 2 {
            // No close seen in either invitation is no attempt (#3996).
            let outcome = if self.was_tried(Step::Privacy) {
                Outcome::Skipped
            } else {
                Outcome::Later
            };
            self.privacy_flow.pending_result = Some((outcome, None));
            return;
        }
        if !ready || now_us < self.privacy_flow.retry_after_us {
            return;
        }
        let Ok(token) = fresh_token() else {
            return;
        };
        self.privacy_flow.offered = u64::from(self.desired.privacy_invitation_tries) + 1;
        self.privacy_flow.offer = Some(PrivacyOffer {
            token,
            attempt: self.privacy_flow.offered,
            ready: true,
            claimed: false,
            persisted: false,
            offered_us: now_us,
            claimed_us: now_us,
            bound: None,
        });
        if let Some(led) = self.led.as_mut() {
            led.asked_us = Some(now_us);
        }
        self.records.push(
            json!({"kind":"onboarding_step","step":"privacy","state":"offered","at_us":now_us}),
        );
    }

    /// The one pending invitation, of whichever measured step is led, and
    /// whether the walk is under way (#4367). Before its progress is read,
    /// the walk counts as under way: a pet then waits, the cautious way.
    pub(crate) fn pending(&self) -> lamp_msgs::OnboardingPending {
        let mut pending = match self.near_pending().or_else(|| self.giving_pending()) {
            Some(offer) => lamp_msgs::OnboardingPending {
                invitations: vec![offer],
                walk: false,
                done_at_unix_ms: self.committed.done_at_unix_ms,
                ..Default::default()
            },
            None => self.privacy_pending(),
        };
        // Stepped aside for the pet response after "touch" (#4080).
        pending.walk = self.pet_response_until_us.is_none() && self.under_way().unwrap_or(true);
        pending.walk_id = self.committed.walk_id;
        pending.steps_ended = self.steps_ended();
        // The four-angle face photos (`LAMP_FACE_ANGLES`): what lamp-cloud
        // pushes to the app, while the phase runs and a minute after.
        pending.face_capture = face_angles::heartbeat_now();
        // "Who you are"'s name offered to the app: each offer's id and how
        // it settled, never the name.
        pending.name_offers = name_offer::heartbeat_now();
        // The walk Lamp leads by voice (#8871): its steps, for the app.
        if self.walk_v2 {
            pending.walk_steps = self.walk_steps();
        }
        // The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`).
        if self.app.on && !self.walk_v2 {
            let running = self.app_running();
            app_leads::set_view(app_leads::View {
                walk_id: self.desired.walk_id,
                order: self.definition.order.clone(),
                under_way: self.under_way() == Some(true),
                running,
                app_leads: self.app.app,
                paused: self.app.paused,
            });
            app_leads::set_leads_now(self.app.app);
            app_leads::set_paused_now(self.app.app && self.app.paused);
            pending.app_walk = Some(lamp_msgs::AppWalk {
                order: self
                    .definition
                    .order
                    .iter()
                    .map(|step| step.name().to_owned())
                    .collect(),
                controlled_by: self.app.controlled_by().to_owned(),
                running: running.map(|step| step.name().to_owned()),
                asked: self
                    .app
                    .asked
                    .clone()
                    .map(|(redo, at)| lamp_msgs::RedoAsked { redo, at }),
                paused: self.app.app && self.app.paused,
                skipped: self.app.skipped,
            });
        }
        // The step asked while the walk is under way, in both walks: the
        // app shows a step only once the lamp begins saying it (Mobile, 9
        // Dec: on walk v1 the phone moved on the step before's end, while
        // the lamp had not begun the next).
        pending.asking = self
            .asked_told
            .filter(|_| self.under_way() == Some(true))
            .filter(|(step, _)| {
                !self.desired.steps.contains_key(step.name())
                    && self.led.as_ref().is_some_and(|led| led.step == *step)
            })
            .map(|(step, at)| lamp_msgs::OnboardingStepAsked {
                step: step.name().to_owned(),
                at,
                // "How you sound"'s calls counted (#8871 phase 2).
                tries: (self.walk_v2 && step == Step::HowYouSound).then(|| {
                    lamp_msgs::OnboardingTries {
                        ok: u8::from(self.desired.walk_v2_call_accepted),
                        need: 1,
                    }
                }),
            });
        pending
    }

    /// The walk's steps as the app counts them after Wi-Fi (#8871): the
    /// order's walk steps this lamp offers.
    fn walk_steps(&self) -> Vec<String> {
        self.definition
            .order
            .iter()
            .copied()
            .filter(|step| walk_v2::WALK.contains(step))
            .map(|step| step.name().to_owned())
            .collect()
    }

    /// The walk's four steps that ended, as committed, in the order they
    /// ended (#5979): for the app, through lamp-cloud's `onboarding.step`.
    /// Only with a walk id, and never a `later` step, which is offered
    /// again; a step ended on a build from before this has no date and is
    /// left out.
    /// Why `step` failed, one short word for the app (`onboarding.step`'s
    /// `why`): "how you sound", its last call try's refusal. None for a
    /// step with none known.
    fn why_failed(&self, step: Step) -> Option<&'static str> {
        match step {
            Step::HowYouSound => self.near.why,
            _ => None,
        }
    }

    fn steps_ended(&self) -> Vec<lamp_msgs::OnboardingStepEnded> {
        if self.committed.walk_id.is_none() {
            return Vec::new();
        }
        // The walk Lamp leads by voice (#8871): its six steps, and a step
        // left for later told as `later`, which the app shows so.
        let steps: Vec<Step> = if self.walk_v2 {
            self.definition
                .order
                .iter()
                .copied()
                .filter(|step| walk_v2::WALK.contains(step))
                .collect()
        } else {
            vec![
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::Touch,
                Step::HowYouSound,
            ]
        };
        let walk_v2 = self.walk_v2;
        let mut ended: Vec<_> = steps
            .into_iter()
            .filter_map(|step| {
                let kept = self
                    .committed
                    .steps
                    .get(step.name())
                    .filter(|kept| walk_v2 || kept.outcome != Outcome::Later)?;
                let at = kept.ended_at_unix_ms?;
                let why = (kept.outcome == Outcome::Failed)
                    .then(|| {
                        self.failed_why
                            .iter()
                            .find(|(failed, ended, _)| *failed == step && *ended == at)
                    })
                    .flatten()
                    .map(|(_, _, why)| (*why).to_owned());
                Some(lamp_msgs::OnboardingStepEnded {
                    step: step.name().to_owned(),
                    outcome: serde_json::to_value(kept.outcome)
                        .ok()?
                        .as_str()?
                        .to_owned(),
                    at,
                    tries: None,
                    why,
                })
            })
            .collect();
        // The step the app's `stop` cut, told `stopped` (Mobile on #9839)
        // until a step runs again; never over an end it has since had.
        if let Some((step, at)) = self.app.stopped.filter(|_| !walk_v2)
            && !ended.iter().any(|end| end.step == step.name())
        {
            ended.push(lamp_msgs::OnboardingStepEnded {
                step: step.name().to_owned(),
                outcome: app_leads::STOPPED.to_owned(),
                at,
                tries: None,
                why: None,
            });
        }
        ended.sort_by_key(|ended| ended.at);
        ended
    }

    pub(crate) fn take_invitation(&mut self, token: u64, now_us: u64) -> Option<String> {
        let words = if self.near_pending().is_some() {
            self.take_near_invitation(token, now_us)
        } else if self.giving_pending().is_some() {
            self.take_giving_invitation(token, now_us)
        } else {
            self.take_privacy_invitation(token, now_us)
        };
        words.map(|words| in_language::said(words, self.language))
    }

    pub(crate) fn bind_invitation(&mut self, token: u64, voice_boot: BootId, turn: u64) -> bool {
        self.bind_near_invitation(token, voice_boot, turn)
            || self.bind_giving_invitation(token, voice_boot, turn)
            || self.bind_privacy_invitation(token, voice_boot, turn)
    }

    pub(crate) fn invitation_binding(&self) -> Option<(BootId, u64)> {
        self.face_flow
            .binding()
            .or_else(|| self.near_binding())
            .or_else(|| self.giving_binding())
            .or_else(|| self.privacy_invitation_binding())
            .or(self.opener_turn)
            .or(self.owed_note.turn)
    }

    /// Binds a step's first note ("where you sit"'s intro among them),
    /// handed out by this loop's tick, to the turn it is said in; false for
    /// any other note.
    /// An owed line handed out by this loop's tick is bound the same way
    /// ([`OwedNote`]).
    pub(crate) fn bind_opener(&mut self, voice_boot: BootId, turn: u64) -> bool {
        if self.face_flow.bindable {
            return self.bind_required_face(voice_boot, turn);
        }
        if std::mem::take(&mut self.owed_note.bindable) && turn != 0 {
            self.owed_note.turn = Some((voice_boot, turn));
            let is_name = self.owed_note.line.as_ref().is_some_and(|(line, asking)| {
                *asking == self.asking()
                    && self
                        .led
                        .as_ref()
                        .and_then(|led| led.name_said.as_ref())
                        .and_then(|name| said_as_is(&format!("{name}, did I get that right?")))
                        .as_ref()
                        == Some(line)
            });
            if is_name {
                self.bind_name_invitation(voice_boot, turn);
            }
            return true;
        }
        if !std::mem::take(&mut self.opener_said) || turn == 0 {
            return false;
        }
        self.opener_turn = Some((voice_boot, turn));
        self.opener_asking = self.asking();
        self.bind_name_invitation(voice_boot, turn);
        true
    }

    fn bind_name_invitation(&mut self, boot: BootId, turn: u64) {
        if self.walk_v2
            && !self.voice_paused
            && !self.desired.walk_v2_name_decided
            && self
                .asking()
                .is_some_and(|(step, at)| step == Step::WhoYouAre && at.is_some())
            && self.desired.walk_id == self.committed.walk_id
            && self.desired.walk_v2_evidence_generation
                == self.committed.walk_v2_evidence_generation
            && let Some(walk) = self.committed.walk_id.filter(|id| *id != 0)
        {
            self.name_invitation = Some(NameInvitation {
                turn: (boot, turn),
                asking: self.asking(),
                walk,
                generation: self.desired.walk_v2_evidence_generation,
            });
        }
    }

    /// The intro is kept as said (`opened`) only when its turn was heard
    /// whole or played through; cut or never said, the next ask says it
    /// again, [`MOST_UNSAID`] times more at most. Never said, the step is
    /// asked again at once, as near and giving way offer an unsaid
    /// invitation again (jarvis's P3 on #4120): nobody heard what to do.
    /// Cut, the first cut only, it is asked again fresh once what cut it
    /// is known: the voice's wordless line ([`Self::lamp_words`];
    /// lamp-52e6, build 11372: a wordless cut-in after 100 ms, and nobody
    /// heard "Four quick steps") or a person's words ([`Self::heard_line`],
    /// or already heard before the cut; #6217: a noise heard as "And you're
    /// late." was answered and the step ended on the face). The fresh ask
    /// waits for quiet, so the chat's answer plays first. A touch stop or a
    /// privacy change gets neither, and the step goes on from what the eyes
    /// see.
    fn opener_finished(&mut self, voice_boot: BootId, turn: u64, delivery: Delivery, now_us: u64) {
        if self.opener_turn != Some((voice_boot, turn)) {
            return;
        }
        self.opener_turn = None;
        let then = self.opener_asking.take();
        let intro = then.is_some_and(|(step, _)| step == Step::WhereYouSit) && !self.desired.opened;
        if !intro {
            self.first_note_finished(then, delivery, now_us);
            return;
        }
        let heard = matches!(delivery, Delivery::Whole | Delivery::Gapped);
        if !heard {
            self.opener_unsaid = self.opener_unsaid.saturating_add(1);
        }
        let opened = heard || self.opener_unsaid > MOST_UNSAID;
        let led_ask = self
            .led
            .as_ref()
            .filter(|led| led.step == Step::WhereYouSit && led.asked_us.is_some())
            .map(|led| led.asked_us);
        // The first cut waits for what cut it ([`Self::ask_cut_intro_again`]).
        self.intro_cut = (delivery == Delivery::Cut && self.opener_unsaid == 1 && !opened)
            .then_some(led_ask)
            .flatten();
        let words_before =
            self.intro_cut.is_some() && self.led.as_ref().is_some_and(|led| led.words);
        let again = delivery == Delivery::Unsaid && !opened && led_ask.is_some();
        if again {
            self.led = Some(Led {
                step: Step::WhereYouSit,
                ..Led::default()
            });
        }
        self.records
            .push(json!({"kind":"onboarding_opener","heard":heard,
            "opened":opened,"asked_again":again,"at_us":now_us}));
        if opened && !self.desired.opened {
            self.desired.opened = true;
            self.save();
        }
        if words_before {
            self.ask_cut_intro_again("cut_words");
        }
    }

    /// The intro's first cut, once what cut it is known (`why`: the voice's
    /// wordless line or a person's words): while the step it was cut in is
    /// still led as it was, it is led fresh, so its intro is asked again
    /// after a face and [`START_QUIET_US`] of quiet, never a third time
    /// (`opener_unsaid` is then 2, so a second cut sets no `intro_cut`).
    fn ask_cut_intro_again(&mut self, why: &str) {
        let Some(asked) = self.intro_cut.take() else {
            return;
        };
        let again = self
            .led
            .as_ref()
            .is_some_and(|led| led.step == Step::WhereYouSit && led.asked_us == asked);
        if again {
            self.led = Some(Led {
                step: Step::WhereYouSit,
                ..Led::default()
            });
        }
        self.records
            .push(json!({"kind":"onboarding_opener",why:true,
            "asked_again":again,"at_us":lamp_ipc::monotonic_us()}));
    }

    /// A step's first note whose turn played none of it (lamp-52e6, build
    /// 10507: who_you_are's "What should I call you?" retired by a room
    /// line heard as no words) was never heard: the step is asked again as
    /// soon as the lamp may speak and the room is quiet, [`MOST_UNSAID`]
    /// times at most, not left waiting [`STEP_GIVE_UP_US`] in silence.
    /// In the legacy walk, only an unsaid ask before any person words is
    /// retried. V2 repeats its whole fixed ask after either Cut or Unsaid,
    /// including after words; the next tick still waits for quiet.
    fn first_note_finished(&mut self, then: Asking, delivery: Delivery, now_us: u64) {
        if delivery != Delivery::Unsaid && !(self.walk_v2 && delivery == Delivery::Cut) {
            return;
        }
        let Some(led) = self
            .led
            .as_mut()
            .filter(|led| led.asked_us.is_some() && then == Some((led.step, led.asked_us)))
        else {
            return;
        };
        // Run 11: an unsaid fixed first ask still needs to play after words.
        let v2_step = self.walk_v2 && walk_v2::WALK.contains(&led.step);
        let again = (!led.words || v2_step) && led.first_unsaid < MOST_UNSAID;
        if again {
            led.asked_us = None;
            led.guided_us = None;
            led.first_unsaid += 1;
        }
        let step = led.step.name();
        self.records
            .push(json!({"kind":"onboarding_note_unsaid","step":step,
            "first":true,"said_again":again,"at_us":now_us}));
    }

    /// The bound invitation's first audio reached the speaker
    /// (`latch_invitation_sounded`): only now is a how_you_sound prompt
    /// counted for good (#3754). Called on every poll while it is latched.
    pub(crate) fn invitation_sounded(&mut self, voice_boot: BootId, turn: u64) {
        self.near_invitation_sounded(voice_boot, turn);
        self.turn_sounded(voice_boot, turn);
    }

    /// A lamp turn's first audio reached the speaker (the coordinator, on
    /// every poll while it plays): if it asks the step led, the app is told
    /// that step asked now ([`Self::ask_playing`]).
    pub(crate) fn turn_sounded(&mut self, voice_boot: BootId, turn: u64) {
        self.playing = Some((voice_boot, turn));
        self.ask_playing(voice_boot, turn);
    }

    /// The lamp's words so far in its turn `turn`, cumulative (the
    /// coordinator, as they come): a step's ask in them tells the app once
    /// that turn is playing ([`Self::ask_playing`]).
    pub(crate) fn turn_words(&mut self, turn: u64, text: &str) {
        if !self.walk_v2 {
            return;
        }
        if self.words_turn != Some(turn) {
            self.words_turn = Some(turn);
            self.playing_words.clear();
        }
        if text.len() <= 4_096 {
            self.playing_words = text.to_owned();
        } else {
            self.playing_words.clear();
        }
        if let Some((boot, playing)) = self.playing.filter(|(_, playing)| *playing == turn) {
            self.ask_playing(boot, playing);
        }
    }

    /// The walk v2 (the owner, 30 Nov: the phone moves to a step's page
    /// when Lamp starts saying its ask, not when the step before ends): the
    /// step led is told to the app as asked ([`lamp_msgs::OnboardingPending
    /// ::asking`], `at` the Unix ms its ask began playing) once a turn that
    /// asks it is playing: the walk's own first line of it (its first note,
    /// "how you sound"'s call prompt), or any turn whose words say its ask
    /// with its own "step n of N" (a model turn, a fixed re-ask). Never
    /// while the ask is only queued (run 12 on lamp-9adf: told 15:57:18.74,
    /// before Lamp's line), never for another step's words (run 11:
    /// make a skill told on "Step 6 of 7", its own ask never said).
    ///
    /// Walk v1 (`LAMP_ONBOARDING_WALK_V2` off) too, any step in the
    /// installed order, and only by its own first line (or "how you sound"'s
    /// call prompt) playing: the app is told a step asked once the lamp
    /// begins saying it, never on the step before's end (Mobile, 9 Dec).
    fn ask_playing(&mut self, voice_boot: BootId, turn: u64) {
        if self.under_way() != Some(true)
            || self.voice_paused
            || self.storage_failed
            || !self.walk_start_allowed()
        {
            return;
        }
        let Some(step) = self
            .led
            .as_ref()
            .map(|led| led.step)
            .filter(|step| !self.walk_v2 || walk_v2::WALK.contains(step))
        else {
            return;
        };
        if self.desired.steps.contains_key(step.name())
            || self.asked_told.is_some_and(|(told, _)| told == step)
        {
            return;
        }
        let bound = Some((voice_boot, turn));
        let own = (self.opener_turn == bound
            && self.opener_asking.is_some_and(|(asked, _)| asked == step))
            || (step == Step::HowYouSound && self.near_binding() == bound);
        let place = self
            .state_key
            .filter(|(keyed, ..)| *keyed == step)
            .map(|(_, at, of, ..)| (at, of));
        let said = self.walk_v2
            && self.words_turn == Some(turn)
            && place.is_some()
            && !self.playing_words.trim().is_empty()
            && walk_v2::model_turn_misses(step, &self.playing_words, place).is_none();
        if !own && !said {
            return;
        }
        let at = (self.unix_clock)();
        self.asked_told = Some((step, at));
        eprintln!(
            "lamp-voice: onboarding: {}: its ask began playing: told to the app as asked ({})",
            step.name(),
            if own {
                "the walk's own line"
            } else {
                "a turn that says its ask"
            }
        );
        self.records
            .push(json!({"kind":"onboarding_step_told","step":step.name(),
            "state":"asked","playing_at_unix_ms":at,"at_us":lamp_ipc::monotonic_us()}));
    }

    pub(crate) fn invitation_refused(&mut self, token: u64, now_us: u64) {
        self.near_invitation_refused(token, now_us);
        self.giving_invitation_refused(token, now_us);
        self.privacy_invitation_refused(token, now_us);
    }

    pub(crate) fn invitation_finished(
        &mut self,
        voice_boot: BootId,
        turn: u64,
        delivery: Delivery,
        now_us: u64,
    ) {
        self.required_face_finished(voice_boot, turn, delivery, now_us);
        let bound = self.opener_turn == Some((voice_boot, turn))
            || self.owed_note.turn == Some((voice_boot, turn));
        if self.walk_v2 && bound && delivery == Delivery::Whole && !self.voice_paused {
            self.answer_opened_unix_ms = Some((self.unix_clock)());
            self.state_key = None;
        }
        if self
            .name_invitation
            .is_some_and(|name| name.turn == (voice_boot, turn))
        {
            let name = self.name_invitation.take().unwrap();
            if delivery == Delivery::Whole
                && !self.voice_paused
                && !self.desired.walk_v2_name_decided
                && name.asking == self.asking()
                && Some(name.walk) == self.desired.walk_id
                && name.generation == self.desired.walk_v2_evidence_generation
            {
                self.name_answer_since_us = Some(now_us);
            }
        }
        self.near_invitation_finished(voice_boot, turn, delivery, now_us);
        self.giving_invitation_finished(voice_boot, turn, delivery, now_us);
        self.privacy_invitation_finished(voice_boot, turn, delivery, now_us);
        self.opener_finished(voice_boot, turn, delivery, now_us);
        self.owed_finished(voice_boot, turn, delivery, now_us);
    }

    /// The step being led and when it was asked.
    fn asking(&self) -> Asking {
        self.led.as_ref().map(|led| (led.step, led.asked_us))
    }

    /// Whether a line handed out while [`Self::asking`] was `then` still
    /// stands: a step's own line while that step is led as it was; a line
    /// said between asks (how a step ended) while nothing has been asked
    /// since.
    fn still_owed(&self, then: Asking) -> bool {
        self.asking() == then
            || (then.is_none_or(|(_, asked)| asked.is_none())
                && self.led.as_ref().is_none_or(|led| led.asked_us.is_none()))
    }

    /// An owed line's turn ended ([`OwedNote`]): with none of it played,
    /// owed again, unless another line is owed, the walk has moved on
    /// ([`Self::still_owed`]), or it went unsaid [`MOST_UNSAID`] times in a
    /// row already.
    fn owed_finished(&mut self, voice_boot: BootId, turn: u64, delivery: Delivery, now_us: u64) {
        if self.owed_note.turn != Some((voice_boot, turn)) {
            return;
        }
        self.owed_note.turn = None;
        let Some((line, then)) = self.owed_note.line.take() else {
            return;
        };
        let closing = self.owed_note.closing.take();
        if delivery != Delivery::Unsaid {
            self.owed_note.unsaid = 0;
            // The closing played, whole or to its cut: the walk ends now.
            self.date_once_closed();
            return;
        }
        let again =
            self.owed.is_none() && self.still_owed(then) && self.owed_note.unsaid < MOST_UNSAID;
        self.records.push(json!({"kind":"onboarding_note_unsaid",
            "said_again":again,"at_us":now_us}));
        if again {
            self.owed_note.unsaid += 1;
            self.owed_note.again = true;
            match closing {
                Some(done) => self.closing = Some(done),
                None => self.owed = Some(line),
            }
        }
        self.date_once_closed();
    }

    /// The walk's end dated ([`Progress::done_at_unix_ms`], #6353) once
    /// its closing is neither owed nor playing: said, cut, or given up.
    fn date_once_closed(&mut self) {
        if self.desired.done_waits_closing
            && self.closing.is_none()
            && self.owed_note.closing.is_none()
        {
            self.desired.done_waits_closing = false;
            self.desired.done_at_unix_ms.get_or_insert_with(unix_ms);
            self.save();
        }
    }

    pub fn kept(&self) -> &Progress {
        &self.committed
    }

    /// Start authority is separate from saved walk progress. Marker I/O never
    /// runs here; only the startup probe or a current confirmed redo grants it.
    pub(crate) fn walk_start_allowed(&self) -> bool {
        !self.walk_v2
            || (self.start_gate.allowed()
                && self.desired.walk_v2_face_scrub.is_none()
                && self.face_flow.shared_ready())
    }

    fn prepare_start_control(&mut self) {
        // Loading or briefly contending on the face worker is not a new
        // product-start decision and must not invalidate setup generations.
        if !self.walk_v2
            || self.start_gate.allowed()
            || !self.initialized
            || self.start_gate.control_fenced
        {
            return;
        }
        self.start_gate.control_fenced = true;
        // A prior process's yes cannot start this process. Commit a fresh
        // generation before publishing a quiet explicit-start control binding.
        self.fence_walk_evidence();
        if !self.storage_failed {
            if self.desired.walk_id.is_none_or(|id| id == 0) {
                self.desired.walk_id = Some((self.unix_clock)().max(1));
            }
            self.save();
        }
    }

    /// Whether the lamp is in the middle of leading a step.
    pub fn leading(&self) -> bool {
        self.walk_start_allowed()
            && (self.owed.is_some()
                || self.closing.is_some()
                || self.led.as_ref().is_some_and(|led| led.asked_us.is_some()))
    }

    /// Whether the walk is under way (#3747, the lead on #1711: no sleep
    /// from the head then): from its start, waiting for its first ask
    /// included, until every step in the skill's order has its outcome,
    /// the gaps between steps among it, not only while a step is led; and
    /// while a step offered again after the walk is led. Read from the
    /// runner's own progress, so a step asked and then stopped (nobody
    /// there) and a restart mid-walk still count; `None` until that
    /// progress is read, for the caller to keep what it last knew. Not a
    /// walk whose storage failed: it leads nothing.
    pub fn under_way(&self) -> Option<bool> {
        if self.storage_failed || !self.walk_start_allowed() {
            return Some(false);
        }
        self.initialized.then(|| {
            self.leading()
                || self
                    .definition
                    .order
                    .iter()
                    .any(|step| !self.desired.steps.contains_key(step.name()))
        })
    }

    /// "Where you sit" is being led: the lamp looks at the person (the
    /// coordinator tells the body it listens, so its gaze turns the head to
    /// the face in small corrections) before it asks to be moved.
    pub fn looking(&self) -> bool {
        self.walk_start_allowed()
            && self
                .led
                .as_ref()
                .is_some_and(|led| led.step == Step::WhereYouSit && led.asked_us.is_some())
    }

    /// Inhibit ordinary ring output before announcing the required-face
    /// phase, and keep it inhibited through faults, pauses and retries.
    pub(crate) fn face_light_hold(&self) -> bool {
        self.walk_v2
            && ((self.walk_start_allowed()
                && self.desired.walk_v2_name_decided
                && !self.committed.steps.contains_key(Step::WhoYouAre.name()))
                || self.face_flow.needs_light_hold())
    }

    /// The walk has not begun and waits for a face (#5931): for [`RISE_US`]
    /// from its first wait the lamp rises and looks, as for a call, so a
    /// lamp folded after a reset sees the person who set it up.
    pub fn rising(&self, now_us: u64) -> bool {
        self.walk_start_allowed()
            && self
                .waiting_since_us
                .is_some_and(|since| now_us.saturating_sub(since) < RISE_US)
            && self.led.as_ref().is_some_and(|led| {
                led.step == Step::WhereYouSit && led.asked_us.is_none() && !self.desired.opened
            })
    }

    /// A finished line the person said (#1722 row 10): the steps the model
    /// leads by talk end on what is heard too, so a model that forgets its
    /// `setup_step` call does not fail them; the call stays a second way
    /// in. "Who you are": a name, then a yes. "Preferences": the quiet
    /// hours and the hello, each answered. The words are not kept. With the
    /// nudge on, "who you are" is [`Self::heard_line`]'s alone: its
    /// asked-back name and yes end the step, keeping the name, so the two
    /// never both end it (the first builder on #2526).
    pub fn heard(&mut self, text: &str, now_us: u64) {
        if self.required_face_retry_heard(text, now_us) {
            return;
        }
        self.heard_words(text);
        if text.chars().any(char::is_alphanumeric) {
            self.lamp_spoke_last = false;
            self.learn_later_heard(text, now_us);
        }
        let nudge = self.nudge;
        let face_kept = self.face_kept || self.walk_v2;
        let photos_step = !self.walk_v2 && face_photos_on();
        let language = self.language;
        let Some(led) = self.led.as_mut().filter(|led| led.asked_us.is_some()) else {
            return;
        };
        let read = reading(language, text);
        // The name told, as ids only (#5328): English words, as the name
        // read alone is ([`Self::heard_line`]).
        // A name spelled ("W a l t e r.") is the word it spells (#5564), so
        // after a no the spelled name is read back and confirmed as any
        // name told (Jarvis's P2 on #5677). It is read by the one reader the
        // spelled-name note uses ([`spelled_name_in`]), so the name the note
        // dictates is the name its yes confirms: "It's W, A, L, T, E, R."
        // and "Jane, J A Y N E." are Walter and Jayne here too (Jarvis's P1
        // on #5695).
        let english = language.is_none() && !led.face_only;
        let spelled = if english { spelled_name_in(text) } else { None };
        // A spelled line names someone as a name said does: the reading's
        // own test knows no spelling.
        let names_someone = read.names_someone || spelled.is_some();
        // Letters alone that the reader refuses (a digit among them, more
        // than 20) are no name said either.
        let told_name = if english {
            spelled.or_else(|| {
                crate::known_faces::letters_as_word(text)
                    .is_none()
                    .then(|| name_told(text))
                    .flatten()
            })
        } else {
            None
        };
        let told = told_name.as_deref().map(told_ids).unwrap_or_default();
        let mut ask_hello = false;
        let mut face_answer = None;
        // With a face to keep, the lamp's read-back of the name (#5669):
        // only a yes to it confirms the name; any other answer leaves it
        // unconfirmed, and a no takes it back below. The lamp's words are
        // read once, for this line.
        let read_back = face_kept
            && !nudge
            && led.step == Step::WhoYouAre
            && led.heard.name
            && led.heard.read_back != Some(true)
            && text.chars().any(char::is_alphanumeric)
            && led.read_back_now();
        if text.chars().any(char::is_alphanumeric) {
            led.lamp_words.clear();
            led.lamp_line_at = 0;
        }
        // A face to keep: the name's wait ([`NAME_WAIT_US`]) runs from the
        // name and every line after it.
        if face_kept && led.step == Step::WhoYouAre && (led.heard.name || names_someone) {
            led.heard.name_us = Some(now_us);
        }
        let done = match led.step {
            Step::WhoYouAre if nudge => false,
            // With the face photos as a step, "who you are" ends only on the
            // name confirmed (`name_confirmed`, or `setup_step` with the
            // name), never on the walk's own reading of a yes (lamp-0c89,
            // 9 Dec 15:52: ended with no name, the photos failed for it).
            Step::WhoYouAre if photos_step => false,
            Step::WhoYouAre => {
                // With a face to keep, the yes after a name is most often the
                // yes to "May I remember your face?": the step ends when the
                // face is saved (`face_saved`), or by the model's report, not
                // here. On lamp-29e7 (28 Oct, 8001) a name and a yes ended it
                // at 08:50:29 and no face was kept.
                //
                // A yes is only a short, firm answer that asks nothing, as
                // the hello's (`answers_hello`): on a tester's lamp-0c4e (3
                // Nov, #5139) a question with "okay" in it was taken as the
                // yes to the face, the wait ran out, and no face was kept.
                // Such a line is the model's to answer; the yes comes after.
                // The read-back takes its own yes phrases too ("You got
                // it.", "That's me."); no other yes does (the first
                // builder's P2 on #5677).
                let read = if read_back {
                    reading_with(language, text, &READ_BACK_YES_PHRASES)
                } else {
                    read
                };
                let yes = read.agrees
                    && read.answers_hello
                    && !read.asks
                    && !read.again
                    && !read.puts_off;
                if read_back {
                    led.heard.read_back = Some(yes);
                }
                if read_back && !yes && read.refuses && !names_someone {
                    // A no to the read-back ("No. That's not right.",
                    // #5669) takes the name back: the step no longer ends
                    // done with it, nor keeps its ids. The face wait is let
                    // go too: a yes before it was the name's, not the
                    // face's. A new name told is read back afresh.
                    eprintln!(
                        "lamp-voice: onboarding: who_you_are heard a no to the read-back: the name is not known"
                    );
                    led.heard.name = false;
                    led.heard.face_answered_us = None;
                    led.name_ids.clear();
                    led.name_said = None;
                    false
                } else if led.heard.name && yes {
                    // Every yes restarts the wait, so it runs from the
                    // latest: the first is often the name's ("Marie,
                    // right?"), and the face question, its yes, the model's
                    // call and the save can all come after it (the
                    // Reviewer-lead's P2 on #3992).
                    if face_kept {
                        led.heard.face_answered_us = Some(now_us);
                        led.heard.name_yes = true;
                    }
                    !face_kept
                } else if names_someone {
                    if !led.heard.name {
                        eprintln!(
                            "lamp-voice: onboarding: who_you_are heard a name; {}",
                            if face_kept {
                                "the face saved ends it"
                            } else {
                                "a yes ends it"
                            }
                        );
                    }
                    led.heard.name = true;
                    if !told.is_empty() {
                        led.name_ids = told;
                        led.name_said = told_name.clone();
                        led.heard.read_back = None;
                    }
                    false
                } else if face_kept && led.heard.name && read.refuses {
                    // Counts only, never the words (lamp-0c89, 9 Dec 12:05:
                    // an 11-word line read as a no).
                    eprintln!(
                        "lamp-voice: onboarding: who_you_are read: {} words, agrees {}, refuses {}, asks {}, again {}, puts off {}, read back {}, language {}",
                        text.split_whitespace().count(),
                        read.agrees,
                        read.refuses,
                        read.asks,
                        read.again,
                        read.puts_off,
                        read_back,
                        language.map_or("en", crate::language::Language::code)
                    );
                    // With a face to keep, a no after a name neither ends the
                    // step nor erases the name (the Reviewer-lead's P2 on
                    // #3992): a no to "Marie, right?" ended it before the
                    // face was asked, and a long face no ("No thanks, I'd
                    // rather not.") erased the name and the give-up asked it
                    // again. Like a yes, it restarts the face wait: a
                    // corrected name comes in through `names_someone` above,
                    // and the face's no ends it done, the name only, at
                    // `FACE_SAVE_WAIT_US` after quiet (`tick`).
                    eprintln!(
                        "lamp-voice: onboarding: who_you_are heard a no after the name: the face wait restarts"
                    );
                    led.heard.face_answered_us = Some(now_us);
                    led.heard.name_yes = false;
                    false
                } else {
                    // "No" to the name the lamp checked: not known.
                    if read.refuses && led.heard.name {
                        eprintln!(
                            "lamp-voice: onboarding: who_you_are heard a no: the name is not known"
                        );
                        led.heard.name = false;
                    }
                    false
                }
            }
            Step::Preferences => {
                let heard = &mut led.heard;
                // A line about hello is their answer only with a yes or a no in
                // it ("Yes, you can say hello", "Please don't greet me"): a
                // greeting or an opener is someone saying hello, not their
                // answer on whether the lamp may. On lamp-52e6 on 27 Oct
                // "Hello, Lamp." ended the step, and the lamp asked again
                // (reviewer-three's P2 on #3673: "Hi, how are you?" too).
                let about_hello = read.about_hello;
                // Once the hello question was said, a yes or a no answers it:
                // "That's fine." does, "Hi, I'm fine." doesn't, since a line
                // that greets takes only `hello_yes`'s yes. A line naming
                // hours never does: on lamp-52e6 (29 Oct) room speech gave
                // the quiet hours, the person's "Please stay quiet after 10PM
                // each day." took its "please" as the hello's yes, and the
                // step ended with the hello never asked.
                let greeting = read.greets;
                // Asking to hear it again is no answer ([`reading`]), nor in
                // the owner's language a maybe or a filler (#4506).
                let answer =
                    !greeting && !read.again && !read.asks && !read.empty && !read.puts_off;
                // Once asked, the hello takes its answer only as `reading`
                // says (`answers_hello`: a short line, or one opening with a
                // firm yes or no; in the owner's language a short, strict yes
                // or no), never from a line that asks it back or puts it off
                // (`holds_hello`, #4480 and #4506). A line that names the
                // hello is its answer at any length.
                if !read.holds_hello
                    && (about_hello
                        || (heard.hello_asked && !read.names_hours && read.answers_hello))
                {
                    heard.hello = true;
                } else if (answer || read.quiet_hours) && !heard.quiet_hours && !heard.hello {
                    // The hello question is the walk's own, owed once, after
                    // the first answer to the quiet hours, whatever its words:
                    // the model is told never to ask it, so "Only when I'm
                    // sleeping." left the walk silent until its give-up
                    // (Reviewer-two's P2 on #4326). On lamp-29e7 (29 Oct,
                    // 8545) the model answered "Already set" and asked nothing
                    // more. That answer is the quiet hours', and so is a line
                    // naming them asked as a question or after a greeting
                    // ("Hi, quiet after ten at night please.", Reviewer-two's
                    // P2 on #4346). The question's words alone name no hours
                    // ([`quiet_hours`]), so "What are quiet hours?" owes
                    // nothing and leaves the real answer to owe it.
                    ask_hello = true;
                    heard.quiet_hours = true;
                } else if read.quiet_hours {
                    heard.quiet_hours = true;
                }
                heard.quiet_hours && heard.hello
            }
            // "Face expressions": a plain yes or no after the walk's question
            // ends the step here, its consent kept as the model's
            // `setup_step` keeps it (`finish`). On lamp-52e6 (30 Oct 08:55,
            // #3769) "Yes. That's fine." got the model's words but no call,
            // and the step was asked 3 times and failed. A consent takes
            // only the strict reading, `yes_or_no`: four words at most, and
            // no "please", "okay" or "fine" as a yes, so "Okay, I'd rather
            // you didn't." or "Say that again please." is no yes (Fourth's
            // and Reviewer-three's P2s on #4469). A question or anything
            // else is no answer here: the model leads it, as before.
            Step::FaceExpressions => {
                face_answer = match read.yes_or_no.filter(|_| !read.asks) {
                    Some(true) => Some(Outcome::Done),
                    Some(false) => Some(Outcome::Skipped),
                    None => None,
                };
                false
            }
            _ => false,
        };
        if ask_hello {
            self.hello_after_us = Some(now_us);
        }
        if self.walk_v2 && led.step == Step::WhoYouAre && !self.desired.walk_v2_name_decided {
            if led.heard.read_back == Some(true) && led.heard.name_yes {
                self.desired.owner = led.name_said.clone();
                self.desired.walk_v2_name_decided = true;
                self.answer_opened_unix_ms = None;
                self.name_answer_since_us = None;
                self.state_key = None;
                self.save();
            } else if names_someone && let Some(name) = led.name_said.as_deref() {
                self.name_answer_since_us = None;
                self.name_invitation = None;
                self.owed = said_as_is(&format!("{name}, did I get that right?"));
            }
            return;
        }
        if done {
            let step = led.step;
            self.records
                .push(json!({"kind":"onboarding_heard","step":step.name(),
                    "name_kept":(step == Step::WhoYouAre).then_some(false),"at_us":now_us}));
            self.finish(step, Outcome::Done, None, now_us);
        }
        if let Some(outcome) = face_answer {
            self.records
                .push(json!({"kind":"onboarding_heard","step":FACE_EXPRESSIONS,
                    "outcome":outcome,"at_us":now_us}));
            self.finish(Step::FaceExpressions, outcome, None, now_us);
            let line = if outcome == Outcome::Done {
                skill::FACE_EXPRESSIONS_YES
            } else {
                skill::FACE_EXPRESSIONS_NO
            };
            self.owed = Some(own_line(line.to_owned()));
        }
    }

    /// What to record in the session, since last asked.
    pub fn take_records(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.records)
    }

    /// The near face on the eyes' bus topic now, for [`Self::tick`]: read
    /// at most every [`READ_EVERY_US`] / 2.
    pub fn face_now(&mut self, now_us: u64) -> Option<Framing> {
        match self.looked {
            Some((at, face)) if now_us.saturating_sub(at) < READ_EVERY_US / 2 => face,
            _ => {
                let (face, faces, speaking) = self.look();
                self.looked = Some((now_us, face));
                self.faces_in_view = faces;
                if self.learn_later {
                    self.moment.saw(now_us, faces, speaking);
                }
                face
            }
        }
    }

    /// Whether the head is still and no hand is on the lamp, from the
    /// body's topics (`body/joint_states`, `body/hand`), read as often as
    /// the face. No body on the bus: nothing moves the head, still.
    pub fn still_now(&mut self, now_us: u64) -> bool {
        if let Some((at, still)) = self.felt
            && now_us.saturating_sub(at) < READ_EVERY_US / 2
        {
            return still;
        }
        let read = |topic| {
            let read = self.eyes.as_ref().map_or(Ok(None), |bus| bus.latest(topic));
            heard(read, unix_ms())
        };
        let joints = read(lamp_msgs::JointState::TOPIC).parsed::<lamp_msgs::JointState>();
        let hand = read(lamp_msgs::Hand::TOPIC).parsed::<lamp_msgs::Hand>();
        // Any body topic or declaration on the bus is a body, whether or not
        // it has said these two. A bus that cannot be listed is not proof of
        // none.
        let body_on_bus = !self.body_heard
            && self.eyes.as_ref().is_some_and(|bus| {
                bus.topics().map_or(true, |topics| {
                    topics.iter().any(|topic| topic.name.starts_with("body/"))
                })
            });
        let still = self.judge(joints, hand, body_on_bus, now_us);
        self.felt = Some((now_us, still));
        still
    }

    /// Still only on positive, fresh evidence. Once there is any sign of a
    /// body (either topic present, fresh, stale, unreadable or not parsing,
    /// or any `body/` topic on the bus), it stays so: a reading that is not
    /// fresh is not still, and a hand not freshly released is still on it.
    /// Only a lamp with no body at all goes without that gate.
    fn judge(
        &mut self,
        joints: Heard<lamp_msgs::JointState>,
        hand: Heard<lamp_msgs::Hand>,
        body_on_bus: bool,
        now_us: u64,
    ) -> bool {
        if body_on_bus || !matches!(joints, Heard::Never) || !matches!(hand, Heard::Never) {
            self.body_heard = true;
        }
        let head = match joints {
            Heard::Fresh(joints) => head_still(&joints, &mut self.goals, now_us),
            Heard::Never if !self.body_heard => true,
            _ => {
                self.goals = None;
                false
            }
        };
        let released = match hand {
            Heard::Fresh(hand) => !hand.pushed,
            Heard::Never => !self.body_heard,
            Heard::Stale => false,
        };
        self.released = released;
        head && released
    }

    /// The near face on the eyes' topic now, how many faces they see (none
    /// read fresh: `None`), and whether one reads speaking.
    fn look(&self) -> (Option<Framing>, Option<usize>, bool) {
        let Some(message) = self
            .eyes
            .as_ref()
            .and_then(|eyes| eyes.latest(lamp_msgs::Faces::TOPIC).ok().flatten())
        else {
            return (None, None, false);
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        if message.expired || now_ms.saturating_sub(message.header.at_unix_ms) > FRESH_MS {
            return (None, None, false);
        }
        let Ok(faces) = message.parse::<lamp_msgs::Faces>() else {
            return (None, None, false);
        };
        let count = faces
            .faces
            .iter()
            .filter(|face| face.check().is_ok())
            .count();
        let speaking = faces.faces.iter().any(|face| {
            face.check().is_ok()
                && face
                    .speaking
                    .is_some_and(|speaking| speaking.state == lamp_msgs::SpeakingState::Yes)
        });
        (nearest(&faces), Some(count), speaking)
    }

    /// A line the person finished saying: with the nudge on, an answer to
    /// a step the model ends (the skill's nudge) being led.
    pub fn heard_line(&mut self, text: &str) {
        self.heard_words(text);
        if let Some(led) = self.led.as_mut().filter(|led| led.asked_us.is_some())
            && text.chars().any(char::is_alphanumeric)
        {
            led.words = true;
            self.ask_cut_intro_again("cut_words");
        }
        let language = self.language;
        let Some(led) = self.led.as_mut().filter(|led| {
            self.nudge && led.asked_us.is_some() && self.definition.nudge(led.step).is_some()
        }) else {
            return;
        };
        if !text.chars().any(char::is_alphanumeric) {
            return;
        }
        led.answers = led.answers.saturating_add(1);
        // Only the first line after the lamp has asked its question.
        if led.step == Step::WhoYouAre && led.spoke && !led.name_heard {
            led.name_heard = true;
            // ponytail: no name is taken from a line in another language, so
            // none is asked back and the model keeps the step; the nudge is
            // off in the product. Read names there if the nudge is turned on.
            led.name = language.is_none().then(|| name_in(text)).flatten();
        }
        if led.confirm == Confirm::Asked(None) {
            led.confirm = Confirm::Asked(reading(language, text).yes_or_no);
        }
    }

    /// The lamp's own words, as they come, at `now_us`: after a step's ask,
    /// its question has been spoken, and "who you are"'s face wait runs from
    /// its latest words ([`FACE_SAVE_WAIT_US`]).
    pub fn lamp_said(&mut self, now_us: u64) {
        self.lamp_spoke_last = true;
        if self.learn_later {
            self.moment.lamp_said(now_us);
        }
        if let Some(led) = self.led.as_mut().filter(|led| led.asked_us.is_some()) {
            led.spoke = true;
            led.lamp_said_us = Some(now_us);
        }
    }

    /// The lamp's own words, as they come: whether "who you are"'s face
    /// question was said, by the worker's own rule
    /// (`known_faces::asks_for_the_face`), so the walk never asks it again;
    /// and whether the intro just cut was cut by a sound with no words: the
    /// voice answers such a cut-in with its fixed line
    /// (`LAMP_CUT_IN_WORDLESS_ASKS`), and the intro is asked again
    /// ([`Self::ask_cut_intro_again`]). And, while "who you are" is asked,
    /// they are kept until the person's next line ([`Self::heard`]) to read
    /// whether the lamp said the name back (#5669), never recorded.
    pub fn lamp_words(&mut self, text: &str) {
        if self.intro_cut.is_some()
            && text.trim() == crate::language::fixed_in(self.language, crate::cut_in_wordless::LINE)
        {
            self.ask_cut_intro_again("cut_wordless");
        }
        if let Some(led) = self
            .led
            .as_mut()
            .filter(|led| led.step == Step::WhoYouAre && led.asked_us.is_some())
            && crate::known_faces::asks_for_the_face(text)
        {
            led.heard.face_asked = true;
        }
        // The coordinator gives the line so far, cumulative until it ends:
        // a text that extends the latest one replaces it, any other is a new
        // piece or line. ponytail: a new line that begins with the whole
        // previous one is read as its extension; harmless, the words stay.
        if let Some(led) = self
            .led
            .as_mut()
            .filter(|led| led.asked_us.is_some() && led.step == Step::WhoYouAre)
        {
            let at = led.lamp_line_at.min(led.lamp_words.len());
            if at < led.lamp_words.len() && text.starts_with(&led.lamp_words[at..]) {
                led.lamp_words.truncate(at);
            } else {
                led.lamp_line_at = led.lamp_words.len();
            }
            if led.lamp_words.len() + text.len() <= 4_096 {
                led.lamp_words.push_str(text);
            }
        }
    }

    /// With the nudge on, once a step the model ends is over: whether its
    /// note was answered, nudged and reported, as counts, never words.
    fn nudge_record(&mut self, reported: bool, now_us: u64) {
        if let Some(led) = self.led.as_ref()
            && self.nudge
            && led.asked_us.is_some()
            && self.definition.nudge(led.step).is_some()
        {
            self.records
                .push(json!({"kind":"onboarding_nudge","step":led.step.name(),
                "noted":true,"answers":led.answers,"nudged":led.nudged_us.is_some(),"reported":reported,
                "name_asked_back":led.confirm != Confirm::NotAsked,
                "name_confirmed":led.confirm == Confirm::Asked(Some(true)),"at_us":now_us}));
        }
    }

    /// [`Self::tick`]'s note as the coordinator begins it: a fixed line
    /// ("Say only this: ...") is the walk's own line ([`own_line`]), said as
    /// written with no chat (#5999: the model reworded or refused the walk's
    /// lines, and scene A's face question was not said word for word), in
    /// the owner's language. An "Ask exactly this" note tells the model how
    /// to take the answer, and stays the model's; so does a fixed line with
    /// no line in the owner's language.
    pub fn tick_line(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
        paused: bool,
        face: Option<Framing>,
        still: bool,
    ) -> Option<String> {
        self.line_moment = None;
        let note = self.tick(now_us, quiet_us, can_speak, paused, face, still)?;
        self.line_moment = Some(self.moment_of(&note));
        // A line with none in the owner's language stays a note, for the
        // model to say in it: never an own line in English.
        Some(if self.untranslated {
            note
        } else {
            own_line(note)
        })
    }

    /// Call every loop. `quiet_us` is how long nothing has been said to the
    /// lamp or by it; `can_speak` that it may begin a turn of its own now;
    /// `face` the near face; `still` that the head is still and no hand is
    /// on the lamp ([`Self::still_now`]). A note returned is a turn the
    /// caller begins now as a written request.
    pub fn tick(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
        paused: bool,
        face: Option<Framing>,
        still: bool,
    ) -> Option<String> {
        // The app's asks (`LAMP_ONBOARDING_APP_LEADS`), walk v1 only.
        if self.app.on && !self.walk_v2 {
            for command in app_leads::take_commands() {
                self.app_command(command, now_us);
            }
        }
        if self.walk_v2 {
            if !self.walk_start_allowed() {
                // Keep the bounded storage mailbox available for a direct
                // confirmed setup request, without invitations or face work.
                self.poll_storage(now_us);
                self.publish_state(false);
                if !self.walk_start_allowed() {
                    return None;
                }
            }
            // A step just asked again says no failed or later line.
            if self.reasked.take().is_some() {
                self.owed = None;
                self.owed_after = None;
            }
            self.publish_state(paused || self.voice_paused);
            if self.voice_paused {
                return self.tick_voice_paused(now_us, quiet_us, can_speak, face);
            }
        }
        // "Preferences"' hello: once the model has answered the quiet hours
        // (its words came), or [`HELLO_WAIT_US`] after them if it says
        // nothing, owed while that step is still led.
        if let Some(at) = self.hello_after_us
            && self.owed.is_none()
            && (self.lamp_spoke_last || now_us.saturating_sub(at) >= HELLO_WAIT_US)
        {
            self.hello_after_us = None;
            if self.led.as_ref().is_some_and(|led| {
                led.step == Step::Preferences && led.asked_us.is_some() && !led.heard.hello
            }) {
                self.owed = Some(skill::PREFERENCES_HELLO.to_owned());
            }
        }
        // A line owed again ([`OwedNote`]) waits for the room to be quiet,
        // unless it is "preferences"' hello and the lamp itself was the last
        // to speak: its own words are no one to wait for (the Reviewer-lead's
        // P3 on #4346 keeps the skip to the hello).
        let hello_after_lamp =
            self.lamp_spoke_last && self.owed.as_deref() == Some(skill::PREFERENCES_HELLO);
        let can_speak = can_speak
            && !(self.owed_note.again
                && (self.owed.is_some() || self.closing.is_some())
                && !hello_after_lamp
                && quiet_us < START_QUIET_US);
        // Handed out last loop and never bound to a turn: never said, never
        // owed again.
        if std::mem::take(&mut self.owed_note.bindable) {
            self.owed_note.closing = None;
        }
        let owed = self.owed.clone().or_else(|| self.closing_line());
        let closing = self.owed.is_none().then(|| self.closing.clone()).flatten();
        let note = self.tick_led(now_us, quiet_us, can_speak, paused, face, still)?;
        self.owed_note.again = false;
        if owed.as_ref() == Some(&note) {
            if self.owed_note.counted.as_ref() != Some(&note) {
                self.owed_note.counted = Some(note.clone());
                self.owed_note.unsaid = 0;
            }
            self.owed_note.line = Some((note.clone(), self.asking()));
            self.owed_note.closing = closing;
            self.owed_note.bindable = true;
            self.owed_note.turn = None;
        }
        // Kept in English above; said in the owner's language (#4473 (b)).
        let said = in_language::said(note.clone(), self.language);
        self.untranslated = self.language.is_some() && said == note;
        Some(said)
    }

    /// The state lines for where the walk stands now (#8871), set for the
    /// second route's worker as they change: the step led, else the next
    /// one, while the walk is under way; none once it is over.
    fn publish_state(&mut self, paused: bool) {
        if self.walk_v2 && !self.walk_start_allowed() {
            self.state_key = None;
            let ready = self.initialized
                && !self.storage_failed
                && self.start_gate.control_fenced
                && self.committed.walk_id.is_some_and(|id| id != 0)
                && self.desired.walk_id == self.committed.walk_id
                && self.committed.walk_v2_evidence_generation != 0
                && self.desired.walk_v2_evidence_generation
                    == self.committed.walk_v2_evidence_generation;
            walk_v2::set_state(ready.then(|| walk_v2::StateLines {
                explicit_start_required: true,
                walk_id: self.committed.walk_id,
                evidence_generation: self.committed.walk_v2_evidence_generation,
                ..walk_v2::state_lines(Step::WhereYouSit, 2, 7, self.language)
            }));
            return;
        }
        if self.walk_v2 && paused && self.state_key.is_some_and(|(_, _, _, waits, _)| waits) {
            self.fence_walk_evidence();
        }
        // The ask waits for an answer: led and asked, the walk not paused.
        let waits = !paused
            && self
                .led
                .as_ref()
                .is_some_and(|led| led.asked_us.is_some() && walk_v2::WALK.contains(&led.step));
        let step = self
            .led
            .as_ref()
            .map(|led| led.step)
            .or_else(|| self.next_step())
            .filter(|step| walk_v2::WALK.contains(step))
            .filter(|_| self.under_way() == Some(true));
        let key = step.and_then(|step| {
            let offered = self.walk_steps();
            let at = offered.iter().position(|name| name == step.name())?;
            Some((step, at + 2, offered.len() + 1, waits, self.voice_paused))
        });
        if key == self.state_key {
            return;
        }
        self.state_key = key;
        walk_v2::set_state(key.map(|(step, at, of, waits, paused)| {
            let mut lines = walk_v2::StateLines {
                waits,
                paused,
                walk_id: self.committed.walk_id,
                evidence_generation: self.desired.walk_v2_evidence_generation,
                name_pending: step == Step::WhoYouAre && !self.desired.walk_v2_name_decided,
                make_refused: self.desired.walk_v2_make_refused,
                step_closed: self.desired.steps.contains_key(step.name()),
                setup_done: self.walk_over(),
                closed_steps: walk_v2::WALK
                    .iter()
                    .filter(|step| self.desired.steps.contains_key(step.name()))
                    .map(|step| step.name().to_owned())
                    .collect(),
                ..walk_v2::state_lines(step, at, of, self.language)
            };
            if let Some(opened) = self.answer_opened_unix_ms {
                lines.open_answer_at(opened);
            }
            lines
        }));
    }

    /// The walk paused by voice (#8871 phase 2): nothing asked, the step
    /// kept to carry on at. When the person comes back into view after
    /// [`GONE_US`] away, one offer to carry on, then quiet again.
    fn tick_voice_paused(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
        face: Option<Framing>,
    ) -> Option<String> {
        if self.drop_led().is_some() {
            self.records
                .push(json!({"kind":"onboarding_stopped","why":"paused_by_voice","at_us":now_us}));
        }
        if face.is_none() {
            self.paused_gone_since_us.get_or_insert(now_us);
            return None;
        }
        let back = self
            .paused_gone_since_us
            .take()
            .is_some_and(|since| now_us.saturating_sub(since) >= GONE_US);
        if !back || self.paused_offered || !can_speak || quiet_us < START_QUIET_US {
            return None;
        }
        let step = self
            .next_step()
            .filter(|step| walk_v2::WALK.contains(step))?;
        self.paused_offered = true;
        self.records
            .push(json!({"kind":"onboarding_carry_on_offered","step":step.name(),"at_us":now_us}));
        Some(walk_v2::carry_on_offer(step, self.language))
    }

    fn tick_led(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
        paused: bool,
        face: Option<Framing>,
        still: bool,
    ) -> Option<String> {
        self.opener_said = false;
        self.poll_storage(now_us);
        if !self.walk_start_allowed() {
            return None;
        }
        self.look_for_receipt_eyes();
        // Read every tick, so what came before the ask is never taken. One
        // felt after "touch" was asked is kept with the step until it is
        // looked at: a tap is one event, read on one tick, and a tick may
        // return before the step is looked at (storage busy, a note owed),
        // which lost every tap on 3e83 and 29e7 (#3756).
        let touched = self.head_touched();
        if touched
            && let Some(led) = self
                .led
                .as_mut()
                .filter(|led| led.step == Step::Touch && led.asked_us.is_some())
        {
            led.touched = true;
        }
        if touched && let Some(until) = self.pet_response_until_us.as_mut() {
            *until = (*until).max(now_us + PET_RESPONSE_US);
        }
        if face.is_some() {
            self.seen_us = Some(now_us);
        }
        if face.is_some_and(|face| face.size >= NEAR) {
            self.near_since.get_or_insert(now_us);
        } else {
            self.near_since = None;
        }
        if paused {
            self.invalidate_privacy(privacy::Invalidation::FenceFailure);
            self.invalidate_near();
            // Giving way under the pause is not available: offered later.
            self.giving_way_paused(now_us);
            // The keeper's pause stops the walk; a step being led is asked
            // again afterwards.
            self.nudge_record(false, now_us);
            if self.drop_led().is_some_and(|led| led.asked_us.is_some()) {
                self.records
                    .push(json!({"kind":"onboarding_stopped","why":"paused","at_us":now_us}));
            }
            return None;
        }
        if self.privacy_open_receipt(now_us).is_some() {
            self.privacy_flow.no_receipt_since = None;
            self.privacy_flow.waited_out = false;
        }
        // A try is judged on its own evidence, whatever storage is doing.
        self.near_judge(now_us);
        self.giving_judge(now_us);
        if !self.storage_idle() {
            return None;
        }
        self.date_once_closed();
        // While the model service refuses (#4265), nothing is begun while
        // turns are held: once a minute the walk goes on, so its own re-offer
        // tries the service and the person is never left in silence.
        if self.model_held {
            return None;
        }
        // The first update after setup (#6284): a walk not yet begun waits.
        if let Some(line) = self.first_update_hold(now_us, quiet_us, can_speak) {
            return line;
        }
        if can_speak
            && let Some(note) = self.owed.take().or_else(|| {
                let line = self.closing_line();
                self.closing = None;
                line
            })
        {
            self.owed = self.owed_after.take();
            if note == skill::PREFERENCES_HELLO
                && let Some(led) = self.led.as_mut()
            {
                led.heard.hello_asked = true;
            }
            return Some(note);
        }
        // The pet response plays before the next step is asked (#4080).
        if let Some(until) = self.pet_response_until_us {
            if now_us < until {
                return None;
            }
            self.pet_response_until_us = None;
        }
        // A walk begun without the face photos never gains them.
        self.order_as_begun();
        // The walk led from the app: only the step it let run, then a wait.
        let step = match self.app_gate(now_us, can_speak) {
            AppGate::Hold => return None,
            AppGate::Step(step) => Some(step),
            AppGate::Lamp => self.next_step(),
        };
        let Some(step) = step else {
            if !self.finished_recorded && !self.desired.steps.is_empty() {
                self.finished_recorded = true;
                self.records
                    .push(json!({"kind":"onboarding_finished","at_us":now_us}));
            }
            return self
                .ask_face_again(now_us, quiet_us, can_speak, face)
                .or_else(|| self.ask_learn_later(now_us, can_speak, face));
        };
        // The walk begins with its first step asked, or a redo's (#5979): its
        // id, kept till a redo of the whole walk. Not by a re-offer after it.
        // Written with the walk's next save, never a write of its own, so no
        // step waits on it; the app reads it only beside an ended step.
        if self.desired.walk_id.is_none() && !self.walk_over() {
            self.desired.walk_id = Some(unix_ms());
            self.desired.order = self.order_names();
        }
        if !self.step_available(step) {
            self.finish(step, Outcome::NotAvailable, None, now_us);
            // Never stuck on missing hardware (#8871, the first builder's
            // change 2): the walk says so in one line and goes on.
            if self.walk_v2
                && let Some(line) = walk_v2::not_available_line(step)
            {
                self.owed = Some(line.to_owned());
            }
            return None;
        }
        // Settle the first mailbox/save before offering the first ask. The
        // app is told only at accepted playback in ask_playing; queued or
        // bound prompts do not move the phone to a new page.
        if self.walk_v2 && walk_v2::WALK.contains(&step) && !self.asked_lead_done {
            let since = *self.asked_held_us.get_or_insert(now_us);
            let waited = now_us.saturating_sub(since);
            if self.committed.walk_id.is_none() && waited >= ASKED_STORAGE_WAIT_US {
                self.storage_failed("walk progress did not commit before the first-ask bound");
                return None;
            }
            if waited < ASKED_LEAD_US || self.committed.walk_id.is_none() {
                self.save();
                return None;
            }
            self.asked_lead_done = true;
        }
        // A face saved before "who you are" was asked (#3640): done by it,
        // not asked for a name the lamp has just kept.
        if step == Step::WhoYouAre
            && !self.walk_v2
            && self.face_saved_unasked
            && self
                .led
                .as_ref()
                .is_none_or(|led| led.step != step || led.asked_us.is_none())
        {
            self.face_saved_unasked = false;
            if let Some(name) = self.face_saved_name.take() {
                self.desired.owner = Some(name);
            }
            self.records
                .push(json!({"kind":"onboarding_face_saved","step":step.name(),
                "before_asked":true,"at_us":now_us}));
            self.finish(step, Outcome::Done, None, now_us);
            return None;
        }
        if self.led.as_ref().is_none_or(|led| led.step != step) {
            // A `later` step is offered again only with someone there and the
            // room quiet, and opens with its one line naming the step, said
            // before its own invitation (the first builder's P2 on #4012).
            let later = self
                .desired
                .steps
                .get(step.name())
                .is_some_and(|kept| kept.outcome == Outcome::Later);
            if later && !(can_speak && face.is_some() && quiet_us >= START_QUIET_US) {
                return None;
            }
            let counted_from = self.begin_later_offer(step);
            self.led = Some(Led {
                step,
                counted_from,
                ..Led::default()
            });
            if later && let Some(line) = self.definition.later_reoffer(step) {
                self.owed = Some(line.to_owned());
                return None;
            }
        }
        // The face photos in "where you sit": the step's own guides, waits
        // and give-up rest while they are taken.
        if step == Step::WhereYouSit && self.sit_photos == SitPhotos::Running {
            return None;
        }
        if step == Step::Privacy {
            if self
                .seen_us
                .is_some_and(|seen| now_us.saturating_sub(seen) >= GONE_US)
            {
                self.invalidate_privacy(privacy::Invalidation::FenceFailure);
                self.drop_led();
                return None;
            }
            // A receipt that never turns open and fresh (faulted, stale, or a
            // reader that stopped) would hold the walk here with nothing
            // said: past the sitting step's own give-up time the step is not
            // available, and the next open, fresh receipt offers it again.
            let unopened = self.privacy_open_receipt(now_us).is_none();
            let flow = &mut self.privacy_flow;
            if unopened
                && flow.offer.is_none()
                && flow.attempt.is_none()
                && flow.pending_result.is_none()
            {
                let since = *flow.no_receipt_since.get_or_insert(now_us);
                if now_us.saturating_sub(since) >= SIT_GIVE_UP_US {
                    flow.waited_out = true;
                    self.records.push(
                        json!({"kind":"onboarding_stopped","why":"no_open_privacy_receipt","step":"privacy","at_us":now_us}),
                    );
                    self.finish(step, Outcome::NotAvailable, None, now_us);
                    return None;
                }
            }
            self.privacy_tick(now_us, quiet_us, can_speak, face.is_some());
            return None;
        }
        if step == Step::HowYouSound {
            self.near_tick(now_us, quiet_us, can_speak, face.is_some());
            return None;
        }
        if step == Step::GivingWay {
            self.giving_tick(now_us, quiet_us, can_speak, face.is_some());
            return None;
        }
        let gone = self
            .seen_us
            .is_none_or(|seen| now_us.saturating_sub(seen) >= GONE_US);
        // Asked again after a miss (#8871): its gap first, then its coached
        // line in place of the first note.
        let coach = if self.led.as_ref().is_some_and(|led| led.asked_us.is_none()) {
            match self.coach_due(step, now_us) {
                Some(None) => return None,
                coach => coach.flatten(),
            }
        } else {
            None
        };
        let led = self.led.as_mut()?;
        let Some(asked_us) = led.asked_us else {
            // With the nudge on, the walk's first ask waits for someone
            // near and staying ([`LINGER_US`]); before that, nothing is said.
            let there = if self.nudge && step == Step::WhereYouSit {
                self.near_since
                    .is_some_and(|since| now_us.saturating_sub(since) >= LINGER_US)
            } else {
                face.is_some()
            };
            // #5931: a walk not yet begun waits from its first tick; with
            // no face by [`INVITE_AFTER_US`] the lamp invites once.
            let fresh = step == Step::WhereYouSit && !self.desired.opened;
            let since = if fresh {
                Some(*self.waiting_since_us.get_or_insert(now_us))
            } else {
                None
            };
            if can_speak && there && quiet_us >= START_QUIET_US {
                led.asked_us = Some(now_us);
                led.guided_us = Some(now_us);
                let again = self.desired.steps.get_mut(step.name()).map(|kept| {
                    kept.offered_at_unix_s = Some(unix_ms() / 1_000);
                });
                self.records.push(
                    json!({"kind":"onboarding_step","step":step.name(),"state":"asked",
                        "offered_again":again.is_some(),"at_us":now_us}),
                );
                if let Some(coach) = coach {
                    self.opener_said = self.walk_v2;
                    self.save();
                    return Some(coach);
                }
                if again.is_some() {
                    self.save();
                    self.owed = Some(self.step_note(step, true, true));
                    return None;
                }
                let opened = step == Step::WhereYouSit && self.desired.opened;
                // Bound to its turn, so one never said is asked again at
                // once ([`Self::first_note_finished`]).
                self.opener_said = true;
                let note = self.step_note(step, opened, false);
                let intro = step == Step::WhereYouSit && !opened;
                return Some(self.counted_note(step, note, intro));
            }
            if let Some(since) = since
                && !self.invited
                && face.is_none()
                && can_speak
                && quiet_us >= START_QUIET_US
                && now_us.saturating_sub(since) >= INVITE_AFTER_US
            {
                self.invited = true;
                self.records
                    .push(json!({"kind":"onboarding_invite","at_us":now_us}));
                // The walk's own line, said as it is with no chat asked
                // (Third's P2 on #5937): never a note the model words.
                return Some(own_line(INVITE.to_owned()));
            }
            return None;
        };
        if gone && !(self.walk_v2 && step == Step::WhoYouAre && self.desired.walk_v2_name_decided) {
            if self.walk_v2 {
                self.fence_walk_evidence();
            }
            self.nudge_record(false, now_us);
            self.drop_led();
            self.records.push(
                json!({"kind":"onboarding_stopped","why":"nobody_there","step":step.name(),"at_us":now_us}),
            );
            return None;
        }
        // Required face has its own receipt/playback lifecycle. A quiet
        // person, a model report, or an old five-print save cannot finish it.
        if self.walk_v2 && step == Step::WhoYouAre && self.desired.walk_v2_name_decided {
            return self.required_face_line(can_speak && quiet_us >= START_QUIET_US, now_us);
        }
        if self.walk_v2
            && step == Step::WhoYouAre
            && self
                .name_answer_since_us
                .is_some_and(|since| now_us.saturating_sub(since) >= 30_000_000)
            && can_speak
            && quiet_us >= START_QUIET_US
        {
            // Optional information may stay unknown. This is neither a
            // decline nor a failed task attempt, and never completes face.
            self.desired.owner = None;
            self.desired.walk_v2_name_decided = true;
            self.name_answer_since_us = None;
            self.answer_opened_unix_ms = None;
            self.state_key = None;
            self.records
                .push(json!({"kind":"onboarding_name_unanswered","at_us":now_us}));
            self.save();
            return None;
        }
        // The name phase has its own actual-playback timer. It must never
        // fall through to the legacy name timeout or the seat geometry path.
        if self.walk_v2 && step == Step::WhoYouAre {
            return None;
        }
        // One reminder is sufficient for a quiet prompt. Silence does not
        // create failed attempts or an unlimited coaching loop.
        if self.walk_v2
            && walk_v2::WALK.contains(&step)
            && step != Step::HowYouSound
            && step != Step::WhoYouAre
            && !self.coached.contains_key(&step)
            && !led.words
            && !led.touched
            && !touched
            && can_speak
            && !(step == Step::WhoYouAre && (led.heard.name || led.heard.save_held_us.is_some()))
        {
            let times = self
                .coached
                .get(&step)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            let gap = walk_v2::reask_gap_us(times);
            let since = asked_us
                .max(led.guided_us.unwrap_or(0))
                .max(led.lamp_said_us.unwrap_or(0));
            if now_us.saturating_sub(since) >= gap && quiet_us >= gap.min(walk_v2::REMIND_QUIET_US)
            {
                led.asked_us = Some(now_us);
                led.guided_us = Some(now_us);
                self.coached.insert(step, times);
                self.records
                    .push(json!({"kind":"onboarding_asked_again","step":step.name(),
                    "not":"silence","times":times,"at_us":now_us}));
                eprintln!(
                    "lamp-voice: onboarding: {}: nothing said in {} s: asked again, coached, time {times}",
                    step.name(),
                    gap / 1_000_000
                );
                self.opener_said = true;
                return Some(self.coached_note(step, times));
            }
        }
        if step == Step::Touch {
            // Done only by a touch Controls felt; one reminder, then failed.
            // Either end is said before the next step is asked (#3769).
            if touched || led.touched {
                self.finish(step, Outcome::Done, None, now_us);
                self.owed = self.definition.words.touch_done.clone();
                self.pet_response_until_us = Some(now_us + PET_RESPONSE_US);
            } else if now_us.saturating_sub(asked_us)
                >= match led.guided_us.filter(|&at| at != asked_us) {
                    // Reminded: 60 s, or the remind heard out, within 70 s.
                    Some(reminded) => (reminded.saturating_sub(asked_us) + TOUCH_REMIND_HEARD_US)
                        .clamp(TOUCH_GIVE_UP_US, TOUCH_GIVE_UP_US + TOUCH_REMIND_GRACE_US),
                    // Never reminded (the room never quiet): 70 s.
                    None => TOUCH_GIVE_UP_US + TOUCH_REMIND_GRACE_US,
                }
            {
                // No touch felt after the one reminder: failed, said, and the
                // walk moves on (#4080, the lead's rule; it was `later`, #3996).
                if self.touch_later || self.walk_v2 {
                    self.finish(step, Outcome::Later, None, now_us);
                    self.owed = Some(self.later_line(step));
                } else {
                    self.finish(step, Outcome::Failed, None, now_us);
                    self.owed = self.definition.words.touch_failed.clone();
                }
            } else if can_speak
                && (quiet_us >= GUIDE_EVERY_US
                    || (now_us.saturating_sub(asked_us) >= TOUCH_REMIND_BY_US
                        && quiet_us >= START_QUIET_US))
                && led.guided_us == Some(asked_us)
                && now_us.saturating_sub(asked_us)
                    <= TOUCH_GIVE_UP_US + TOUCH_REMIND_GRACE_US - TOUCH_REMIND_HEARD_US
                // Asked again, coached (#8871 phase 2): the coaching is its
                // reminder.
                && !self.coached.contains_key(&step)
            {
                led.guided_us = Some(now_us);
                self.records
                    .push(json!({"kind":"onboarding_guide","step":step.name(),"at_us":now_us}));
                return Some(self.definition.words.touch_remind.as_str().into());
            }
            return None;
        }
        // A yes to the face with no face saved in [`FACE_SAVE_WAIT_US`] (a
        // refused save, the eyes away, or no call): done, the name only, not
        // left silent until the give-up (the Reviewer-lead's P2 on #3992).
        // Like the give-up it waits for quiet, but the short bar a step
        // starts on ([`START_QUIET_US`]): a lamp mid-sentence, or the save
        // still being talked through, is not cut off. The wait runs from the
        // lamp's latest words too, not only the person's yes: on a tester's
        // lamp-0c4e (3 Nov, #5139) it ran out while the lamp's own "Shall
        // I?" was still waiting for its answer.
        // A save the voice holds for the yes to its read-back keeps the step
        // open as long as the voice holds it (the Reviewer-lead's P1 on
        // #5415): the read-back's yes comes after this wait, and once the
        // step is done the save is no longer one at setup.
        let save_held = led
            .heard
            .save_held_us
            .is_some_and(|at| now_us.saturating_sub(at) < FACE_SAVE_HELD_US);
        // A name and a yes with no face question said (#5931, lamp-52e6 10
        // Nov: "Yes. That's my name." got "your name settled" and nothing
        // more): the walk asks it itself, once, after the short quiet a step
        // starts on. Its yes runs the save in the worker; the face wait runs
        // from the question, as from any of the lamp's words.
        if step == Step::WhoYouAre
            && !self.walk_v2
            && self.face_kept
            && !self.face_no_ask
            && !led.face_only
            && !led.heard.face_asked
            && led.heard.name
            && led.heard.name_yes
            && can_speak
            && quiet_us >= START_QUIET_US
            && !save_held
        {
            led.heard.face_asked = true;
            led.heard.face_answered_us = Some(now_us);
            eprintln!(
                "lamp-voice: onboarding: who_you_are: a name and a yes, no face question said: the walk asks it"
            );
            self.records
                .push(json!({"kind":"onboarding_face_asked","at_us":now_us}));
            // The owner's shorter face question with the walk Lamp leads
            // by voice (#8871).
            return Some(
                if self.walk_v2 {
                    walk_v2::FACE_ASK
                } else {
                    skill::FACE_ASK
                }
                .to_owned(),
            );
        }
        if step == Step::WhoYouAre
            && !self.walk_v2
            && !face_photos_on()
            && quiet_us >= START_QUIET_US
            && !save_held
            && (led.heard.done_while_held
                || led.heard.face_answered_us.is_some_and(|at| {
                    now_us.saturating_sub(at.max(led.lamp_said_us.unwrap_or(0)))
                        >= FACE_SAVE_WAIT_US
                })
                || led.heard.name_us.is_some_and(|at| {
                    now_us.saturating_sub(at.max(led.lamp_said_us.unwrap_or(0))) >= NAME_WAIT_US
                })
                // A save let go before its yes: the lamp's own retry line
                // ("Look toward me and say it again") does not push the
                // close past the let-go's bound; an answer to it does.
                || led.heard.let_go_us.is_some_and(|at| {
                    now_us.saturating_sub(at) >= LET_GO_CLOSE_US
                        && led.heard.face_answered_us.is_none_or(|yes| yes <= at)
                        && led.heard.name_us.is_none_or(|name| name <= at)
                }))
        {
            if led.name_unconfirmed() {
                self.nudge_record(false, now_us);
                self.unconfirmed_later(now_us);
                return None;
            }
            eprintln!(
                "lamp-voice: onboarding: who_you_are: no face saved after the yes: done, the name only"
            );
            let (face_only, told) = (led.face_only, led.told());
            self.nudge_record(false, now_us);
            self.records
                .push(json!({"kind":"onboarding_heard","step":step.name(),
                "name_kept":false,"at_us":now_us}));
            self.finish(step, Outcome::Done, None, now_us);
            self.name_only(face_only, told);
            return None;
        }
        // The walk Lamp leads by voice (#8871): one reminder after a quiet
        // ask, then the give-up asks once more, then it is later, said so.
        if walk_v2::STEPS.contains(&step) {
            // A make takes up to its own bound before it answers.
            let give_up = STEP_GIVE_UP_US
                + if step == Step::MakeSkill {
                    crate::make_skill_local::longest_make().as_micros() as u64
                } else {
                    0
                };
            let since = asked_us.max(led.lamp_said_us.unwrap_or(0));
            if now_us.saturating_sub(since) >= give_up && quiet_us >= TIMED_OUT_QUIET_US {
                let again = led.asked_again == 0 && !led.words;
                self.records.push(json!({"kind":"onboarding_stopped",
                    "why":"no conversation","step":step.name(),
                    "asked_again":again,"at_us":now_us}));
                if again {
                    self.led = Some(Led {
                        step,
                        asked_again: 1,
                        ..Led::default()
                    });
                } else {
                    self.finish(step, Outcome::Later, None, now_us);
                    self.owed = Some(self.later_line(step));
                }
            }
            return None;
        }
        if step != Step::WhereYouSit && !(self.walk_v2 && step == Step::WhoYouAre) {
            // Nor does the give-up end it while a face save is held (the
            // Reviewer-lead's P3 on #5415): a hold that began late in the
            // step still gets its yes.
            if now_us.saturating_sub(asked_us) >= STEP_GIVE_UP_US
                && quiet_us >= TIMED_OUT_QUIET_US
                && !save_held
            {
                // A name heard and never taken back is known, call or not;
                // one read back with no yes is not (#5669).
                // The name's words are not kept: the record says so.
                let unconfirmed =
                    step == Step::WhoYouAre && self.face_kept && led.name_unconfirmed();
                let named = step == Step::WhoYouAre && led.heard.name && !unconfirmed;
                let (face_only, told) = (led.face_only, led.told());
                let asked_again = led.asked_again;
                if led.answers > 0 {
                    self.mark_tried(step);
                }
                self.nudge_record(false, now_us);
                if unconfirmed {
                    self.unconfirmed_later(now_us);
                    return None;
                }
                if named {
                    self.records
                        .push(json!({"kind":"onboarding_heard","step":step.name(),
                        "name_kept":false,"at_us":now_us}));
                    self.finish(step, Outcome::Done, None, now_us);
                    self.name_only(face_only, told);
                    return None;
                }
                // Timed out only after `TIMED_OUT_QUIET_US` of quiet, past
                // the lamp's own 20 s of conversation: nobody is in one with
                // it, so it is no answer of the person's (lamp-29e7, 27 Oct
                // 14:22:20, `preferences: failed` 100 s after the last line
                // answered, #3754). Asked again once someone is there, as a
                // dropped invitation is, [`MOST_UNSAID`] times; only then,
                // asked and given its time each time, it fails.
                let again = asked_again < MOST_UNSAID;
                self.records.push(json!({"kind":"onboarding_stopped",
                    "why":"no conversation","step":step.name(),
                    "asked_again":again,"at_us":now_us}));
                if again {
                    self.led = Some(Led {
                        step,
                        asked_again: asked_again + 1,
                        ..Led::default()
                    });
                } else if self.was_tried(step)
                    || !matches!(step, Step::WhoYouAre | Step::Preferences)
                {
                    // Room sounds and face expressions: silence is a no,
                    // kept as before, so each stays off (#3996's list).
                    self.finish(step, Outcome::Failed, None, now_us);
                } else {
                    // Nothing heard in any ask: later, said so (#3996).
                    self.finish(step, Outcome::Later, None, now_us);
                    self.owed = Some(self.later_line(step));
                }
                return None;
            }
            let (nudge, answers) = self.definition.nudge(step).filter(|_| self.nudge)?;
            // "Did I get that right?" answered yes: kept as the model's
            // done would be. No: asked once more, then as before.
            if led.confirm == Confirm::Asked(Some(true)) {
                self.nudge_record(false, now_us);
                self.finish(step, Outcome::Done, None, now_us);
                return None;
            }
            let at_rest = can_speak && quiet_us >= START_QUIET_US;
            if led.confirm == Confirm::Asked(Some(false)) && at_rest {
                led.confirm = Confirm::Over;
                return Some(self.definition.words.who_again.as_str().into());
            }
            // Answered and not reported: one note, at the next quiet moment.
            if led.answers >= answers && led.nudged_us.is_none() && at_rest {
                led.nudged_us = Some(now_us);
                return Some(nudge.into());
            }
            // Nudged and still not reported: the name heard, asked back,
            // and not while an answer on the face may still be coming.
            if led
                .nudged_us
                .is_some_and(|at| now_us.saturating_sub(at) >= ASK_BACK_AFTER_US)
                && led.confirm == Confirm::NotAsked
                && at_rest
                && let Some(name) = led.name.as_ref()
            {
                let note = self.definition.who_confirm(name);
                led.confirm = if note.is_some() {
                    Confirm::Asked(None)
                } else {
                    Confirm::Over
                };
                return note;
            }
            return None;
        }
        // Where you sit: what the eyes see ends it, and only while the head
        // is still and no hand is on the lamp: a lamp being turned can pass
        // through a good framing mid-move. The body's own small looks do
        // not count as motion ([`head_still`], #4034); any other motion
        // starts the three seconds again. After the one guide, any
        // steady face is taken where it is: a person beside the lamp would
        // just say "there's fine" (row 10 on lamp-52e6). With the nudge on,
        // after a guide, any face that stays where it is ([`Framing::steady`])
        // is taken there while no hand is on the lamp, still head or not: the
        // body's gaze kept nudging the head, so it was never still for 3 s
        // (row 10 try 4 on lamp-52e6).
        let guided = led.guided_us.is_some_and(|at| at > asked_us);
        led.looked_since = face.and(led.looked_since.or(Some(now_us)));
        // With the face photos, a face held steady 3 s is taken where it
        // is, from the first look: the photos' own countdown frames it, and
        // the body's gaze keeps the head moving, so "still" never came and a
        // face in the middle heard "at the edge" (lamp-0c89, 10 Dec 10:51).
        let photos = face_photos_on();
        let settled = (self.nudge && guided) || photos;
        let released = self.released;
        let held = if settled {
            face.filter(|face| released && (!photos || face.size >= NEAR))
        } else {
            face.filter(|face| still && (face.good() || guided))
        };
        match held {
            Some(framing) => {
                // A face that moved begins the hold again where it is now.
                if settled && led.held_at.is_some_and(|from| !framing.steady(&from)) {
                    led.held_since = None;
                }
                if led.held_since.is_none() {
                    led.held_at = Some(framing);
                }
                let since = *led.held_since.get_or_insert(now_us);
                if now_us.saturating_sub(since) >= HOLD_US {
                    // Said once: never again while the photos it began run.
                    let photos_before = self.sit_photos;
                    self.finish(step, Outcome::Done, Some(framing), now_us);
                    if photos_before != SitPhotos::Running {
                        self.owed = Some(self.definition.words.sit_done.clone());
                    }
                    return None;
                }
                // Settled, a face that never stays still fails at 60 s.
                if !settled {
                    return None;
                }
            }
            None => {
                led.held_since = None;
                led.held_at = None;
                // Why the seat is not taken yet, every 5 s (lamp-0c89, 10
                // Dec: 31 s from the ask's end to the photos, a face there).
                static LAST_SEAT_LOG_US: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let last = LAST_SEAT_LOG_US.load(std::sync::atomic::Ordering::Relaxed);
                if now_us.saturating_sub(last) >= 5_000_000 {
                    LAST_SEAT_LOG_US.store(now_us, std::sync::atomic::Ordering::Relaxed);
                    eprintln!(
                        "lamp-voice: onboarding: where_you_sit: no seat yet {} ms after the ask: face {}, still {still}, hand off {released}, settled {settled}",
                        now_us.saturating_sub(asked_us) / 1_000,
                        face.map_or("none".to_owned(), |face| format!(
                            "size {:.2} at {:.2},{:.2}",
                            face.size, face.x, face.y
                        )),
                    );
                }
            }
        }
        if now_us.saturating_sub(asked_us) >= SIT_GIVE_UP_US {
            self.finish(step, Outcome::Failed, face, now_us);
            self.owed = Some(self.definition.words.sit_failed.clone());
            return None;
        }
        // A face off the middle is looked at first, as a creature turns to
        // someone (rule 8): the person is asked to turn the lamp only once
        // its own look has had time and still has them off the middle.
        let looked = led
            .looked_since
            .is_some_and(|since| now_us.saturating_sub(since) >= LOOK_FIRST_US);
        let off_middle = face.is_some_and(|face| face.size >= NEAR);
        if held.is_none()
            && can_speak
            && quiet_us >= GUIDE_EVERY_US
            && led.guided_us == Some(asked_us)
            && (!off_middle || looked)
            // With the photos, a face in the middle is never told it is at
            // the edge: held back only by a hand on the lamp, it waits.
            && !(photos && face.is_some_and(|face| face.good()))
        {
            led.guided_us = Some(now_us);
            let note = match face {
                None => self.definition.words.sit_no_face.as_str(),
                Some(face) if face.size < NEAR => self.definition.words.sit_closer.as_str(),
                Some(_) => self.definition.words.sit_turn.as_str(),
            };
            self.records.push(
                json!({"kind":"onboarding_guide","step":step.name(),"face":face,"at_us":now_us}),
            );
            return Some(note.into());
        }
        None
    }

    /// The first step with no outcome; once every step has one, a step that
    /// was not available then and is now, offered at the skill's interval
    /// (one day in the shipped data) and
    /// never before the walk is over (First's addition 2).
    fn next_step(&self) -> Option<Step> {
        if self.walk_v2 {
            // Later is a truthful end for non-face steps, not an automatic
            // restart of their attempt budget. An explicit confirmed redo
            // is the only way to start those steps again.
            return self
                .definition
                .order
                .iter()
                .copied()
                .find(|step| !self.desired.steps.contains_key(step.name()));
        }
        let unix_s = unix_ms() / 1_000;
        // With the app leading (`LAMP_ONBOARDING_APP_LEADS`) the lamp never
        // picks a step up by itself: no `later` or not-available step is
        // offered again by voice, only by the app's `start`/`go` (the owner,
        // 10 Dec: on lamp-0c89, 30 min after the app's `stop skipped`, the
        // name was asked three times unbidden).
        let reoffer = !self.app.on;
        if self.privacy_flow.context.is_some()
            && self.definition.order.contains(&Step::Privacy)
            && self.desired.steps.get("privacy").is_none_or(|kept| {
                kept.outcome == Outcome::NotAvailable && self.privacy_available()
            })
        {
            return Some(Step::Privacy);
        }
        self.definition
            .order
            .iter()
            .copied()
            .find(|step| !self.desired.steps.contains_key(step.name()))
            .or_else(|| {
                // One being offered again now is led to its end, a `later`
                // one from its naming line on, before it is asked.
                self.led
                    .as_ref()
                    .filter(|led| {
                        led.asked_us.is_some()
                            || self.desired.steps.get(led.step.name()).is_some_and(|kept| {
                                kept.outcome == Outcome::Later || kept.later_offers > 0
                            })
                    })
                    .map(|led| led.step)
            })
            .or_else(|| {
                self.definition.order.iter().copied().find(|step| {
                    reoffer
                        && self.step_available(*step)
                        && self.desired.steps.get(step.name()).is_some_and(|kept| {
                            kept.outcome == Outcome::NotAvailable
                                // One that came from `later` and has had its
                                // re-offers is never asked again (#3996).
                                && kept.later_offers < MOST_LATER_OFFERS
                                && kept.offered_at_unix_s.is_none_or(|at| {
                                    unix_s.saturating_sub(at) >= self.definition.reoffer_after_s
                                })
                        })
                })
            })
            .or_else(|| {
                // A step nobody tried (#3996): once the walk is over, first
                // `later_after_s` after its end, then once `reoffer_after_s`
                // after that offer; at most [`MOST_LATER_OFFERS`] times.
                let ended = self
                    .desired
                    .steps
                    .values()
                    .map(|kept| kept.at_unix_s)
                    .max()
                    .unwrap_or(0);
                self.definition.order.iter().copied().find(|step| {
                    reoffer
                        && self.step_available(*step)
                        && self.desired.steps.get(step.name()).is_some_and(|kept| {
                            kept.outcome == Outcome::Later
                                && kept.later_offers < MOST_LATER_OFFERS
                                && match kept.offered_at_unix_s.filter(|_| kept.later_offers > 0) {
                                    // An offer given back ([`Self::drop_led`])
                                    // waits from when it was dropped.
                                    None => {
                                        unix_s.saturating_sub(
                                            ended.max(kept.offered_at_unix_s.unwrap_or(0)),
                                        ) >= self.definition.later_after_s
                                    }
                                    Some(at) => {
                                        unix_s.saturating_sub(at) >= self.definition.reoffer_after_s
                                    }
                                }
                        })
                })
            })
    }

    /// Words said while a step that is answered in words is led: an
    /// attempt, so its end is `failed`, never `later` (#3996).
    fn heard_words(&mut self, text: &str) {
        if let Some(step) = self
            .led
            .as_ref()
            // The face asked for once more is no try of a step already done.
            .filter(|led| led.asked_us.is_some() && !led.face_only)
            .map(|led| led.step)
            .filter(|step| matches!(step, Step::WhoYouAre | Step::Preferences))
            && text.chars().any(char::is_alphanumeric)
        {
            self.mark_tried(step);
        }
    }

    /// An attempt seen in `step` while it is led, kept in the progress file.
    pub(super) fn mark_tried(&mut self, step: Step) {
        if !self.was_tried(step) {
            self.desired.tried.push(step.name().to_owned());
            self.save();
        }
    }

    /// Whether an attempt was seen in `step` since it was last ended: one
    /// that ends with none is `later`, never `failed` (#3996).
    pub(super) fn was_tried(&self, step: Step) -> bool {
        self.desired.tried.iter().any(|tried| tried == step.name())
    }

    /// A `later` step led again: counted as one of its re-offers, and its
    /// own tries given back, so the person has the step's whole chance.
    /// Returns the count before this offer, when it counted one.
    fn begin_later_offer(&mut self, step: Step) -> Option<u8> {
        let kept = self.desired.steps.get_mut(step.name())?;
        // A `later` step, or one that came from `later` and whose offer was
        // left unsaid: each such offer counts toward the cap (the first
        // builder's P2 on #4012).
        if kept.outcome != Outcome::Later
            && !(kept.outcome == Outcome::NotAvailable && kept.later_offers > 0)
        {
            return None;
        }
        let counted_from = kept.later_offers;
        kept.later_offers = kept.later_offers.saturating_add(1);
        kept.offered_at_unix_s = Some(unix_ms() / 1_000);
        match step {
            Step::GivingWay => self.desired.giving_way_tries = 0,
            Step::Privacy => {
                self.desired.privacy_invitation_tries = 0;
                // Its invitations left unsaid are counted anew, as giving
                // way's are (Seventh's P3 1 on #4192).
                self.privacy_flow.unsaid = 0;
            }
            Step::HowYouSound => {
                self.desired.near_call_tries.clear();
                self.desired.near_call_prompts = 0;
                self.desired.walk_v2_call_started_unix_ms = 0;
                self.near.v2_started_us = None;
                self.desired.sentence_prompts = 0;
                self.desired.near_call_unheard = 0;
                self.desired.sentence_unheard = 0;
                self.desired.near_call_given_back = false;
                self.desired.sentence_given_back = false;
                // The whole step again, from its call part: the part is
                // chosen by whether the name part ended (`near.named`),
                // which a silent first walk left failed in this process, so
                // the re-offer went straight to the sentence (Seventh's P2
                // on #4192). Its answers and unsaid prompts start anew too.
                self.forget_near();
            }
            _ => {}
        }
        self.save();
        Some(counted_from)
    }

    /// The step being led, dropped by the keeper's pause or by nobody
    /// there. A `later` re-offer dropped before it was asked (only its
    /// naming line out, or not even that) is given back: its count as
    /// before, so the cap is not spent on an offer nobody had, and its date
    /// kept, so it comes back at its usual spacing from now, never at once
    /// (Seventh's P3 4 on #4192). Once asked it stays spent: walking away
    /// from an ask is an answer, and giving that back would re-ask every
    /// `later_after_s` with no cap (the Reviewer-lead's P2 on #4311).
    fn drop_led(&mut self) -> Option<Led> {
        let led = self.led.take()?;
        if let Some(count) = led.counted_from
            && led.asked_us.is_none()
            && !self.was_tried(led.step)
            && let Some(kept) = self.desired.steps.get_mut(led.step.name())
        {
            kept.later_offers = count;
            self.save();
        }
        Some(led)
    }

    /// The line a step that ends `later` says: the skill's `later`, or, on
    /// its last re-offer, when it is never offered again, that the setup
    /// can be redone (#3996's later re-offers).
    pub(super) fn later_line(&self, step: Step) -> String {
        if self
            .desired
            .steps
            .get(step.name())
            .is_some_and(|kept| kept.later_offers >= MOST_LATER_OFFERS)
        {
            skill::LAST_LATER.to_owned()
        } else {
            self.definition.later_line()
        }
    }

    /// The move to ask of the body for a step just done, once.
    pub fn take_gesture(&mut self) -> Option<&'static str> {
        if self.storage_idle() {
            self.gesture.take()
        } else {
            None
        }
    }

    /// Whether the model service refuses turns now, and whether turns are
    /// held this minute (#4265): set by the coordinator each loop, only with
    /// `LAMP_SECOND_REFUSED_HOLD=on`.
    pub fn set_model_refusing(&mut self, refusing: bool, held: bool) {
        self.model_refusing = refusing;
        self.model_held = refusing && held;
    }

    /// The first update's hold (#6284, [`FIRST_UPDATE_ENVIRONMENT`]): `Some`
    /// while the walk waits to begin, holding [`FIRST_UPDATE_LINE`] the one
    /// time it is said; `None` when the walk goes on as before. A walk begun
    /// (an outcome kept, its intro heard or a step asked) is never held, and
    /// once the file is gone or no longer owed the walk is let go for the
    /// rest of this voice start. The file and `update/status` are read at
    /// most once a second.
    fn first_update_hold(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
    ) -> Option<Option<String>> {
        let held = self.first_update_held(now_us, quiet_us, can_speak);
        // While it holds the walk for an owed update, a person who talks to
        // the lamp hears the waiting line (`updating_words`).
        let updating = held.is_some()
            && self
                .first_update
                .as_ref()
                .is_some_and(|hold| hold.owed.is_some());
        set_updating(updating.then(|| {
            in_language::said(own_line(FIRST_UPDATE_WAIT_LINE.to_owned()), self.language)
        }));
        held
    }

    fn first_update_held(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
    ) -> Option<Option<String>> {
        self.first_update.as_ref()?;
        let begun = !self.desired.steps.is_empty()
            || self.desired.opened
            || self.led.as_ref().is_some_and(|led| led.asked_us.is_some());
        let mut hold = self.first_update.take()?;
        if !begun
            && hold
                .looked_us
                .is_none_or(|at| now_us.saturating_sub(at) >= FIRST_UPDATE_LOOK_US)
        {
            hold.looked_us = Some(now_us);
            let now_ms = (self.unix_clock)();
            hold.owed = lamp_msgs::FirstUpdate::read(&hold.file)
                .filter(|first| first.owed(now_ms))
                .map(|first| first.at_unix_ms)
                .filter(|at| !update_ended(self.eyes.as_ref(), *at));
            if let Some(at) = hold.owed
                && hold.fetching != Some(at)
                && update_fetching(self.eyes.as_ref(), at)
            {
                hold.fetching = Some(at);
            }
        }
        if let Some(at) = hold.owed {
            hold.seen = Some(at);
        }
        // Done: the file gone, its round switched the lamp: one line before
        // the walk begins, at a quiet moment, waited for at most 15 s.
        if !begun
            && hold.owed.is_none()
            && let Some(at) = hold.seen
            && hold.done != Some(at)
            && update_switched(self.eyes.as_ref(), at)
        {
            let since = *hold.done_since_us.get_or_insert(now_us);
            if can_speak && quiet_us >= START_QUIET_US {
                hold.done = Some(at);
                self.records.push(
                    json!({"kind":"onboarding_first_update","state":"done_told","at_us":now_us}),
                );
                self.first_update = Some(hold);
                return Some(Some(own_line(if self.walk_v2 {
                    "(Say only this, nothing before or after it: \"My software update is finished.\")".to_owned()
                } else {
                    FIRST_UPDATE_DONE_LINE.to_owned()
                })));
            }
            if now_us.saturating_sub(since) < FIRST_UPDATE_DONE_WAIT_US {
                self.first_update = Some(hold);
                return Some(None);
            }
            hold.done = Some(at);
        }
        let Some(at) = hold.owed.filter(|_| !begun) else {
            if hold.held {
                self.records.push(
                    json!({"kind":"onboarding_first_update","state":"let_go","at_us":now_us}),
                );
            }
            return None;
        };
        if !hold.held {
            hold.held = true;
            self.records
                .push(json!({"kind":"onboarding_first_update","state":"held","at_us":now_us}));
        }
        let line = (hold.fetching == Some(at)
            && hold.told != Some(at)
            && can_speak
            && quiet_us >= START_QUIET_US)
            .then(|| {
                hold.told = Some(at);
                self.records
                    .push(json!({"kind":"onboarding_first_update","state":"told","at_us":now_us}));
                own_line(if self.walk_v2 {
                    "(Say only this, nothing before or after it: \"Just a moment, I'm getting my latest update.\")".to_owned()
                } else {
                    FIRST_UPDATE_LINE.to_owned()
                })
            });
        self.first_update = Some(hold);
        Some(line)
    }

    fn finish(&mut self, step: Step, outcome: Outcome, framing: Option<Framing>, now_us: u64) {
        // With the face photos at setup (walk v1), "where you sit" seen is
        // where they are taken: the step ends once they end (the owner, 9
        // Dec).
        // While they are taken nothing else ends the step, whatever its own
        // checks say (lamp-0c89, 9 Dec 16:38: the person turning for the
        // angles ended "where you sit" mid-photos, told to the app).
        if step == Step::WhereYouSit && self.sit_photos == SitPhotos::Running {
            return;
        }
        if step == Step::WhereYouSit
            && outcome == Outcome::Done
            && face_photos_on()
            && !self.walk_v2
            && self.sit_photos == SitPhotos::Idle
            && self.begin_sit_photos(now_us)
        {
            return;
        }
        // "Who you are" ended: the photos kept under its name, or let go.
        if step == Step::WhoYouAre
            && face_photos_on()
            && !self.walk_v2
            && self.sit_photos == SitPhotos::Taken
        {
            self.settle_sit_photos(outcome);
            self.sit_photos = SitPhotos::Idle;
        }
        if self.walk_v2
            && step == Step::WhoYouAre
            && (outcome != Outcome::Done
                || !self.required_face_complete
                || self.desired.walk_v2_face_redo
                || self.committed.walk_v2_face_redo)
        {
            // This capability is private to the verified receipt + whole
            // success playback path. No generic report can end required face.
            self.records
                .push(json!({"kind":"onboarding_face_end_refused",
                "why":"required_receipt_playback","at_us":now_us}));
            return;
        }
        let mut outcome = outcome;
        if self.walk_v2
            && outcome == Outcome::Failed
            && step != Step::HowYouSound
            && let Some(index) = walk_v2::WALK
                .iter()
                .position(|candidate| *candidate == step)
        {
            let attempts = self.desired.walk_v2_failures[index]
                .saturating_add(1)
                .min(2);
            self.desired.walk_v2_failures[index] = attempts;
            if attempts < 2 {
                self.ask_again(step, outcome, now_us);
                self.save();
                return;
            }
            outcome = Outcome::Later;
        }
        self.answer_opened_unix_ms = None;
        self.state_key = None;
        // A step that fails or goes unsaid while the model service refuses
        // is no answer of the person's (#4265): held as `later`, never failed
        // on it, and offered again by `next_step`'s `later` rules.
        let held_later =
            self.model_refusing && matches!(outcome, Outcome::Failed | Outcome::NotAvailable);
        let outcome = if held_later {
            eprintln!(
                "lamp-voice: onboarding: {} held as later, not {}: the model service refuses turns",
                step.name(),
                serde_json::to_value(outcome)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default()
            );
            Outcome::Later
        } else {
            outcome
        };
        // The walk Lamp leads by voice (#8871): a step tried that didn't
        // work is offered again as one nobody tried, and the app shows it
        // as later. Mapped here alone.
        let outcome = if self.walk_v2 && outcome == Outcome::Failed && walk_v2::again_later(step) {
            Outcome::Later
        } else {
            outcome
        };
        let at_unix_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        // A re-offer that ends not available again keeps its date, so the
        // next waits `reoffer_after_s` (the Reviewer-lead's P2 on #4045);
        // only `next_step` reads it, and only for `not_available`. A `later`
        // step offered again keeps its count and when it was offered too, so
        // it is offered at most [`MOST_LATER_OFFERS`] times; kept through
        // `not_available` (an invitation left unsaid), so the cap is never
        // escaped (the Reviewer-lead's P3 on #4012).
        let over_before = self.walk_over();
        let kept = self.desired.steps.get(step.name());
        // The step had already ended with an answer this walk: led again
        // only by the face asked for once more, which says nothing more.
        let ended_before = kept.is_some_and(|kept| {
            matches!(
                kept.outcome,
                Outcome::Done | Outcome::Skipped | Outcome::Failed
            )
        });
        let later_offers = kept
            .filter(|kept| {
                matches!(outcome, Outcome::Later | Outcome::NotAvailable) && kept.later_offers > 0
            })
            .map_or(0, |kept| kept.later_offers)
            // A re-offer the refusal cut is given back, so the cap counts
            // only offers the person could answer (Reviewer-three's P3 on
            // #4279).
            .saturating_sub(u8::from(held_later));
        let offered_at_unix_s = kept
            .filter(|_| outcome == Outcome::NotAvailable || later_offers > 0)
            .and_then(|kept| kept.offered_at_unix_s);
        self.desired.tried.retain(|tried| tried != step.name());
        if outcome == Outcome::Skipped {
            self.desired.took_back(step.name());
        }
        let ended_at_unix_ms = unix_ms();
        self.failed_why.retain(|(failed, ..)| *failed != step);
        if outcome == Outcome::Failed
            && let Some(why) = self.why_failed(step)
        {
            self.failed_why.push((step, ended_at_unix_ms, why));
        }
        self.desired.steps.insert(
            step.name().to_owned(),
            Kept {
                outcome,
                at_unix_s,
                framing,
                offered_at_unix_s,
                later_offers,
                ended_at_unix_ms: Some(ended_at_unix_ms),
            },
        );
        // The owner's #841 decision: giving way is the only onboarding
        // step that may move the body. Other success is spoken, never a nod.
        if outcome == Outcome::Done && step == Step::GivingWay {
            self.gesture = Some(step.gesture());
        }
        // "Preferences" done, by its answers heard or by the model's report:
        // the walk says its done line as soon as the lamp may speak, never
        // waiting for the person's next line (lamp-29e7, 29 Oct, 8545).
        // Also the walk's last offered step, however it ended (#5499: the
        // two-step walk), once per walk: the last step in the skill's order,
        // or the step whose end leaves the order all ended, a step after it
        // not available (the Reviewer-lead on #5809). Not when an ask made
        // after the walk (the face asked for once more) ends it again; a
        // redo removes the step's outcome, so its new end says it again.
        let answered = |kept: &Kept| {
            matches!(
                kept.outcome,
                Outcome::Done | Outcome::Skipped | Outcome::Failed
            )
        };
        let last = self.definition.order.last() == Some(&step)
            && matches!(outcome, Outcome::Done | Outcome::Skipped | Outcome::Failed);
        let ended_the_walk = !over_before
            && self.walk_over()
            && outcome != Outcome::Later
            && self
                .definition
                .order
                .iter()
                .any(|step| self.desired.steps.get(step.name()).is_some_and(answered));
        // While the app leads, the closing waits for its `finish` (or the
        // lamp's own lead once the app goes quiet, [`Self::app_gate`]).
        if !self.app.app
            && ((outcome == Outcome::Done && step == Step::Preferences)
                || (step != Step::Preferences && !ended_before && (last || ended_the_walk)))
        {
            // Kept without a name: the name is the one known when it is said.
            // The walk Lamp leads by voice says what it learned (#8871).
            self.closing = Some(if self.walk_v2 {
                walk_v2::done_line()
            } else {
                self.preferences_done().to_owned()
            });
            // Dated once per setup, for the app, once the closing finished
            // (`Progress::done_at_unix_ms`, #6353).
            if self.desired.done_at_unix_ms.is_none() {
                self.desired.done_waits_closing = true;
            }
        }
        if self.redoing_one == Some(step) {
            self.redoing_one = None;
        }
        if self.led.as_ref().is_some_and(|led| led.step == step) {
            self.led = None;
        }
        self.pending_records.push(
            json!({"kind":"onboarding_step","step":step.name(),"outcome":outcome,
            "framing":framing,"at_us":now_us}),
        );
        self.park_out_of_order(at_unix_s, now_us);
        self.save();
    }

    /// A walk step not done, asked again (#8871): its led state let go,
    /// its failed or later line not said ([`Self::reasked`]), and its next
    /// ask a coached line after [`walk_v2::reask_gap_us`].
    fn ask_again(&mut self, step: Step, outcome: Outcome, now_us: u64) {
        let times = self.coached.entry(step).or_insert(0);
        *times = times.saturating_add(1);
        let times = *times;
        eprintln!(
            "lamp-voice: onboarding: {} not done ({}): asked again, coached, time {times}: every walk step is needed",
            step.name(),
            serde_json::to_value(outcome)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_default()
        );
        self.records
            .push(json!({"kind":"onboarding_asked_again","step":step.name(),
            "not":outcome,"times":times,"at_us":now_us}));
        if self.led.as_ref().is_some_and(|led| led.step == step) {
            self.led = None;
        }
        let after = now_us.saturating_add(walk_v2::reask_gap_us(times));
        if step == Step::HowYouSound {
            // Its calls start anew: a bar that couldn't be made from them
            // is no start for the next.
            self.invalidate_near();
            self.desired.near_call_tries.clear();
            self.desired.near_call_prompts = 0;
            self.desired.walk_v2_call_started_unix_ms = 0;
            self.near.v2_started_us = None;
            self.desired.sentence_prompts = 0;
            self.desired.near_call_unheard = 0;
            self.desired.sentence_unheard = 0;
            self.desired.near_call_given_back = false;
            self.desired.sentence_given_back = false;
            self.forget_near();
            self.near.missed = 0;
            self.near.miss = None;
            self.near.retry_after_us = after;
            self.save();
        }
        self.reask = Some((step, after));
        self.reasked = Some(step);
        self.owed = None;
        self.owed_after = None;
    }

    /// The coached ask for `step` when it is asked again, once its gap is
    /// over: `Some(None)` while it waits, `Some(Some(line))` when due (the
    /// coached line, or none for a step asked with its own note again),
    /// `None` when it isn't being asked again.
    fn coach_due(&mut self, step: Step, now_us: u64) -> Option<Option<String>> {
        let (again, after) = self.reask?;
        if again != step {
            return None;
        }
        if now_us < after {
            return Some(None);
        }
        self.reask = None;
        let times = self.coached.get(&step).copied().unwrap_or(1);
        Some(Some(self.coached_note(step, times)))
    }

    fn coached_note(&self, step: Step, times: u8) -> String {
        if self.walk_v2
            && step == Step::MakeSkill
            && (self.desired.walk_v2_make_refused
                || !self.desired.walk_v2_failed_calls[1].is_empty())
        {
            return walk_v2::MAKE_FALLBACK.to_owned();
        }
        walk_v2::coach(step, times)
            .map(str::to_owned)
            .unwrap_or_else(|| self.step_note(step, true, false))
    }

    /// The closing owed, as said now: "All done, {Name}!" with the owner
    /// the walk knows at this moment (#4080), the nameless line once their
    /// face is forgotten (the reviewers' P1 on #5809).
    fn closing_line(&self) -> Option<String> {
        self.closing.as_deref().map(|done| {
            in_language::with_name(&self.with_call_guide(done), self.desired.owner.as_deref())
        })
    }

    /// With the switch on, the walk's closing (done, or ended by the app's
    /// stop) ends with how to call the lamp ([`app_leads::CALL_GUIDE`]),
    /// inside its quoted line; never the paused walk's line.
    fn with_call_guide(&self, done: &str) -> String {
        if !self.app.on
            || done == app_leads::STOPPED_CLOSED
            || fixed_words(done).is_none()
        {
            return done.to_owned();
        }
        match done.strip_suffix("\")") {
            Some(line) => format!("{line} {}\")", app_leads::CALL_GUIDE),
            None => done.to_owned(),
        }
    }

    /// Every step in the skill's order has an outcome.
    /// The walk's steps' names, as its file keeps them ([`Progress::order`]).
    fn order_names(&self) -> Vec<String> {
        self.definition
            .order
            .iter()
            .map(|step| step.name().to_owned())
            .collect()
    }

    /// A walk keeps the order it began with ([`Progress::order`]): a step
    /// of today's order it never had is kept as skipped, silently, never led
    /// nor told to the app, so a restart on another build adds nothing to a
    /// walk under way or over. A walk from before it, ended, is kept so too.
    fn order_as_begun(&mut self) {
        if self.desired.walk_id.is_none() {
            return;
        }
        let begun: Vec<String> = if self.desired.order.is_empty() {
            // A walk from before the order was kept: as it is, if it ended.
            let ended = self
                .definition
                .order
                .iter()
                .filter(|step| **step != Step::Privacy)
                .all(|step| self.desired.steps.contains_key(step.name()));
            if !ended {
                self.desired.order = self.order_names();
                self.save();
                return;
            }
            self.desired.steps.keys().cloned().collect()
        } else {
            self.desired.order.clone()
        };
        let missing: Vec<Step> = self
            .definition
            .order
            .iter()
            .copied()
            .filter(|step| {
                !begun.iter().any(|name| name == step.name())
                    && !self.desired.steps.contains_key(step.name())
                    && self.led.as_ref().is_none_or(|led| led.step != *step)
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let at_unix_s = unix_ms() / 1_000;
        for step in missing {
            eprintln!(
                "lamp-voice: onboarding: {}: not in the order this walk began with: not owed",
                step.name()
            );
            self.desired.steps.insert(
                step.name().to_owned(),
                Kept {
                    outcome: Outcome::Skipped,
                    at_unix_s,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: None,
                },
            );
        }
        self.save();
    }

    /// "Where you sit" seen done, with the face photos at setup: the four
    /// angles begin there, the person sat facing the lamp (the owner, 9
    /// Dec), and the step ends once they do ([`face_angles::BY_PHOTOS`]).
    /// The photos are kept pending in the eyes, under no name, until "who
    /// you are" confirms one. False when they can't begin (no eyes here,
    /// one running): the step ends as before.
    fn begin_sit_photos(&mut self, now_us: u64) -> bool {
        #[cfg(test)]
        if let Some(begun) = SIT_PHOTOS_FOR_TEST.get() {
            self.sit_photos = SitPhotos::Running;
            let _ = now_us;
            return begun;
        }
        let Some(eyes) = std::env::var_os(crate::known_faces::ENVIRONMENT)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
        else {
            return false;
        };
        let save = face_angles::Save {
            name: String::new(),
            one_face: std::env::var(crate::known_faces::NAMES_ENVIRONMENT).as_deref()
                == Ok("checked"),
            apart: false,
            known_only: false,
            pending: true,
        };
        if !face_angles::begin(&eyes, &self.file, save) {
            return false;
        }
        self.sit_photos = SitPhotos::Running;
        self.records
            .push(json!({"kind":"onboarding_sit_photos","state":"begun","at_us":now_us}));
        eprintln!("lamp-voice: onboarding: where_you_sit: seen; the face photos begin");
        true
    }

    /// The face photos taken at setup, with "who you are" ended: kept under
    /// the name it confirmed (replacing any face kept for that name or
    /// face), or let go with no name, so nothing unnamed stays.
    fn settle_sit_photos(&mut self, outcome: Outcome) {
        let name = (outcome == Outcome::Done)
            .then(|| self.desired.owner.clone())
            .flatten();
        #[cfg(test)]
        {
            SIT_PHOTOS_SETTLED.with(|settled| settled.borrow_mut().push(name.clone()));
            return;
        }
        #[cfg(not(test))]
        {
            let Some(eyes) = std::env::var_os(crate::known_faces::ENVIRONMENT).map(PathBuf::from)
            else {
                return;
            };
            match name {
                Some(name) => face_angles::attach_pending(
                    &eyes,
                    &name,
                    std::env::var(crate::known_faces::NAMES_ENVIRONMENT).as_deref()
                        == Ok("checked"),
                ),
                None => face_angles::discard_pending(&eyes),
            }
        }
    }

    /// The step running now: led and not ended.
    fn app_running(&self) -> Option<Step> {
        self.led
            .as_ref()
            .map(|led| led.step)
            .filter(|step| !self.desired.steps.contains_key(step.name()))
            .filter(|_| self.under_way() == Some(true))
    }

    /// One of the app's asks ([`app_leads::Command`]), taken at `now_us`.
    pub(crate) fn app_command(&mut self, command: app_leads::Command, now_us: u64) {
        let lead_back = |app: &mut app_leads::Lead| {
            app.app = true;
            app.lamp = false;
            app.waiting_since_us = None;
            app.heard_us = Some(now_us);
            app.paused = false;
            app.stopped = None;
            app.skipped = false;
        };
        match command {
            app_leads::Command::Lead { walk_id } => {
                lead_back(&mut self.app);
                if self.desired.walk_id.is_none() {
                    self.desired.walk_id = Some(walk_id);
                    self.desired.order = self.order_names();
                    self.save();
                }
            }
            app_leads::Command::Over { walk_id } => {
                // Start over: no name check of before stays (Mobile on
                // #9839, 14 Dec).
                name_offer::reset();
                self.app.by_app = true;
                self.apply_mailbox("{\"redo\":true}", now_us);
                self.app.by_app = false;
                lead_back(&mut self.app);
                self.app.permitted = None;
                self.app.asked = None;
                self.desired.walk_id = Some(walk_id);
                self.desired.order = self.order_names();
                self.save();
            }
            app_leads::Command::Go { step } => {
                // An older app's `go how_you_sound`, out of the order with
                // the switch on: taken, and done at once (`near_told_only`).
                if !self.definition.order.contains(&step) && step != Step::HowYouSound {
                    return;
                }
                if self.app_running().is_some_and(|running| running != step) {
                    return;
                }
                // "Who you are" begun (again) by the app: its name check
                // starts anew, never one already settled.
                let again = self.app_running() == Some(step);
                if step == Step::WhoYouAre && !again {
                    name_offer::reset();
                }
                lead_back(&mut self.app);
                // The step running asked again (the app's Retry, Mobile on
                // #9839, 14 Dec): cut, as a stop cuts it, and run anew from
                // its first line; the walk and the other steps' ends stay.
                if again {
                    eprintln!(
                        "lamp-voice: onboarding: the app asked {} again while it ran: begun anew",
                        step.name()
                    );
                    self.drop_led();
                    if step == Step::WhereYouSit && face_angles::running() {
                        face_angles::stop(false);
                    }
                    self.app.by_app = true;
                    self.redo_step(step, now_us);
                    self.app.by_app = false;
                }
                if self.desired.steps.contains_key(step.name()) {
                    self.app.by_app = true;
                    self.redo_step(step, now_us);
                    self.app.by_app = false;
                } else if step == Step::WhereYouSit
                    && face_photos_on()
                    && !self.walk_v2
                    && self.sit_photos == SitPhotos::Idle
                    && sit_photos_complete(self.desired.walk_id)
                {
                    // "Where you sit" cut by `stop closed` with all four
                    // photos already kept this walk: done at once, not
                    // taken again (Mobile's question on #9839, 10 Dec).
                    eprintln!(
                        "lamp-voice: onboarding: where_you_sit: the four photos are kept from before: done"
                    );
                    self.records.push(json!({"kind":"onboarding_sit_photos",
                        "state":"kept_from_before","at_us":now_us}));
                    self.sit_photos = SitPhotos::Taken;
                    self.finish(step, Outcome::Done, None, now_us);
                    self.owed = Some(app_leads::PHOTOS_ALREADY.to_owned());
                    // The name already confirmed: kept under it at once.
                    if self
                        .desired
                        .steps
                        .get(Step::WhoYouAre.name())
                        .is_some_and(|kept| kept.outcome == Outcome::Done)
                        && self.desired.owner.is_some()
                    {
                        self.settle_sit_photos(Outcome::Done);
                        self.sit_photos = SitPhotos::Idle;
                    }
                    self.records.push(json!({"kind":"onboarding_app",
                        "command":format!("{command:?}"),"at_us":now_us}));
                    return;
                }
                self.app.permitted = Some(step);
            }
            app_leads::Command::Finish => {
                // Each finish of the app's is told it (`onboarding.done`),
                // a redo's too (Mobile, 9 Dec): dated again once its
                // closing has played, so lamp-cloud sends the new date.
                if self.desired.done_at_unix_ms.is_some() {
                    self.desired.done_at_unix_ms = None;
                    self.desired.done_waits_closing = true;
                    if self.closing.is_none() {
                        self.closing = Some(self.preferences_done().to_owned());
                    }
                }
                let left: Vec<Step> = self
                    .definition
                    .order
                    .iter()
                    .copied()
                    .filter(|step| !self.desired.steps.contains_key(step.name()))
                    .collect();
                self.drop_led();
                for step in left {
                    self.finish(step, Outcome::Later, None, now_us);
                }
                self.app_closing();
                // The walk is over: later offers go on as the lamp's own.
                self.app = app_leads::Lead {
                    on: self.app.on,
                    lamp: true,
                    ..app_leads::Lead::default()
                };
            }
            // Any stop of the app's ends onboarding for good, `closed` as
            // `skipped` (the owner, 11 Dec): `onboarding.done` with
            // `skipped`, nothing resumed or offered again, the photos still
            // pending dropped. Only the app's silence pauses the walk.
            app_leads::Command::Stop { .. } => self.app_stop(true, now_us),
            app_leads::Command::Seen => {
                if self.app.app {
                    self.app.heard_us = Some(now_us);
                }
                // Not a record: it comes every 10 s.
                return;
            }
        }
        self.records.push(
            json!({"kind":"onboarding_app","command":format!("{command:?}"),
            "at_us":now_us}),
        );
    }

    /// The app stopped the walk (`onboarding.stop`, Mobile on #9839, 10
    /// Dec), or went quiet while it led (as `closed`): the step running is
    /// cut and its face photos ended, the step told `stopped`. `closed`
    /// pauses the walk with one short line, nothing more until the app's
    /// `start` or `go`; `skipped` ends it as `finish` does, with its own
    /// line for the closing and `onboarding.done` saying `skipped`.
    fn app_stop(&mut self, skipped: bool, now_us: u64) {
        let cut = self.app_running();
        let led = self.drop_led();
        self.app.permitted = None;
        // The photos are stopped whenever they run in this process, even
        // when this walk's state no longer says so (lamp-e82d, 14 Dec: a
        // skip with "no step cut" left them taking angles for a minute).
        if self.sit_photos == SitPhotos::Running || face_angles::running() {
            // Paused, the angles kept so far stay pending for this walk.
            face_angles::stop(!skipped);
            self.sit_photos = SitPhotos::Idle;
        }
        // A name offered to the app is void.
        name_offer::stopped();
        let stopped = cut
            .or(led.map(|led| led.step))
            .filter(|step| !self.desired.steps.contains_key(step.name()))
            .map(|step| (step, unix_ms()));
        eprintln!(
            "lamp-voice: onboarding: the app stopped the walk ({}), {} cut",
            if skipped { "skipped" } else { "closed" },
            stopped.map_or("no step", |(step, _)| step.name())
        );
        if !skipped {
            self.app.paused = true;
            self.app.stopped = stopped;
            self.owed = Some(app_leads::STOPPED_CLOSED.to_owned());
            return;
        }
        // Dated (again) once its line has played, as a finish's is: the
        // app's `onboarding.done` with `skipped`, a first walk's too.
        self.desired.done_at_unix_ms = None;
        self.desired.done_waits_closing = true;
        self.closing = Some(app_leads::STOPPED_SKIPPED.to_owned());
        let left: Vec<Step> = self
            .definition
            .order
            .iter()
            .copied()
            .filter(|step| !self.desired.steps.contains_key(step.name()))
            .collect();
        for step in left {
            self.finish(step, Outcome::Later, None, now_us);
        }
        self.app_closing();
        self.app = app_leads::Lead {
            on: self.app.on,
            lamp: true,
            stopped,
            skipped: true,
            ..app_leads::Lead::default()
        };
    }

    /// The walk's closing, said once the app ends the walk (or the lamp
    /// takes the lead back with every step ended).
    fn app_closing(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(self.preferences_done().to_owned());
            if self.desired.done_at_unix_ms.is_none() {
                self.desired.done_waits_closing = true;
            }
            self.save();
        }
    }

    /// A redo asked by voice while the app leads: told to the app
    /// (`onboarding.asked`), nothing redone here.
    fn app_redo_asked(&mut self, what: &str) {
        let what = if what == REDO_ALL {
            Some(REDO_ALL.to_owned())
        } else {
            Step::named(what)
                .filter(|step| self.definition.order.contains(step))
                .map(|step| step.name().to_owned())
        };
        if let Some(what) = what {
            eprintln!("lamp-voice: onboarding: a redo of {what} asked by voice, left to the app");
            self.app.asked = Some((what, unix_ms()));
        }
        // Its own fixed line, never the model's: where in the app to go.
        self.owed = Some(app_leads::REDO_IN_THE_APP.to_owned());
    }

    /// Which step the walk may lead now, with `LAMP_ONBOARDING_APP_LEADS`:
    /// the lamp's own choice ([`AppGate::Lamp`]) with the switch off or the
    /// lamp leading; while the app leads, the step running or the one its
    /// `go` let run, else nothing until it says ([`AppGate::Hold`]). A walk
    /// not yet begun waits [`app_leads::WAIT_US`] for the app's `start`,
    /// then the lamp leads it. Once an app led, the lamp never goes on by
    /// itself (the owner, 10 Dec): no word from it for
    /// [`app_leads::WAIT_US`] (`start`, `go`, `stop` or its `get`, `seen`)
    /// pauses the walk as its `stop closed` would.
    fn app_gate(&mut self, now_us: u64, _quiet: bool) -> AppGate {
        if !self.app.on || self.walk_v2 {
            return AppGate::Lamp;
        }
        if !self.app.app {
            let not_begun = self.led.is_none()
                && self.desired.steps.is_empty()
                && self.under_way() == Some(true);
            if self.app.lamp || !not_begun {
                return AppGate::Lamp;
            }
            let since = *self.app.waiting_since_us.get_or_insert(now_us);
            if now_us.saturating_sub(since) < app_leads::WAIT_US {
                return AppGate::Hold;
            }
            self.app.lamp = true;
            self.app.waiting_since_us = None;
            eprintln!("lamp-voice: onboarding: no app asked to lead the walk: the lamp leads it");
            return AppGate::Lamp;
        }
        if self.app.paused {
            return AppGate::Hold;
        }
        let heard = *self.app.heard_us.get_or_insert(now_us);
        if now_us.saturating_sub(heard) >= app_leads::WAIT_US {
            eprintln!("lamp-voice: onboarding: no word from the app that leads: the walk paused");
            self.records.push(
                json!({"kind":"onboarding_app","command":"quiet: paused","at_us":now_us}),
            );
            self.app_stop(false, now_us);
            return AppGate::Hold;
        }
        if let Some(running) = self.app_running() {
            return AppGate::Step(running);
        }
        if let Some(step) = self.app.permitted {
            if !self.desired.steps.contains_key(step.name()) {
                return AppGate::Step(step);
            }
            self.app.permitted = None;
        }
        AppGate::Hold
    }

    fn walk_over(&self) -> bool {
        self.definition
            .order
            .iter()
            .all(|step| self.desired.steps.contains_key(step.name()))
    }

    /// Every step in the order ended: each step out of it is kept
    /// `not_available` (#5499), so any lamp-update, which waits for all
    /// nine, sees the walk over. Never offered again: re-offers follow
    /// the order. Run when a step ends and at load, so a lamp that ended
    /// the walk on a build without it is filled too (El's P3 on #5521).
    fn park_out_of_order(&mut self, at_unix_s: u64, now_us: u64) {
        if self.walk_over() {
            for parked in Step::IDS {
                if !self.desired.steps.contains_key(parked)
                    && Step::named(parked).is_some_and(|s| !self.definition.order.contains(&s))
                {
                    self.desired.steps.insert(
                        parked.to_owned(),
                        Kept {
                            outcome: Outcome::NotAvailable,
                            at_unix_s,
                            framing: None,
                            offered_at_unix_s: None,
                            later_offers: 0,
                            ended_at_unix_ms: None,
                        },
                    );
                    self.pending_records
                        .push(json!({"kind":"onboarding_step","step":parked,
                        "outcome":Outcome::NotAvailable,"why":"parked","at_us":now_us}));
                }
            }
        }
    }

    fn save(&mut self) {
        self.dirty = self.desired != self.committed || self.erase_on_commit;
    }

    fn fence_walk_evidence(&mut self) {
        self.playing = None;
        self.words_turn = None;
        self.playing_words.clear();
        self.name_answer_since_us = None;
        self.name_invitation = None;
        self.fence_required_face(lamp_ipc::monotonic_us());
        match self.desired.walk_v2_evidence_generation.checked_add(1) {
            Some(next) => self.desired.walk_v2_evidence_generation = next,
            None => self.storage_failed = true,
        }
        self.state_key = None;
        self.answer_opened_unix_ms = None;
        self.save();
    }

    /// "Who you are" ended with a name read back and never said yes to, and
    /// no face saved, on a lamp that keeps faces (#5669): no name is known,
    /// so nothing is said about one and no id of it is kept. It ends
    /// `later`, as a step with no attempt does: its later line now, and the
    /// whole step ("Earlier we didn't get to your name") offered again after
    /// the walk, as `next_step`'s `later` rules offer any.
    fn unconfirmed_later(&mut self, now_us: u64) {
        eprintln!(
            "lamp-voice: onboarding: who_you_are: the name read back got no yes: later, no name kept"
        );
        self.records.push(
            json!({"kind":"onboarding_heard","step":Step::WhoYouAre.name(),
            "name_kept":false,"name_confirmed":false,"at_us":now_us}),
        );
        self.finish(Step::WhoYouAre, Outcome::Later, None, now_us);
        self.owed = Some(self.later_line(Step::WhoYouAre));
    }

    /// The note a step is asked with: the file's (`again`, its reoffer; on a
    /// later `visit`, [`skill::Definition::visit_reoffer`]), except "who you
    /// are" with nothing asked ([`Self::face_no_ask`]), whose note is the
    /// walk's own ([`skill::WHO_YOU_ARE_NO_ASK`]): the file's asks for the
    /// face and a read-back's yes first, and an older lamp-skills refuses a
    /// new key.
    fn step_note(&self, step: Step, again: bool, visit: bool) -> String {
        if self.walk_v2
            && step == Step::MakeSkill
            && (self.desired.walk_v2_make_refused
                || !self.desired.walk_v2_failed_calls[1].is_empty())
        {
            return walk_v2::MAKE_FALLBACK.to_owned();
        }
        if step == Step::WhoYouAre && self.face_no_ask {
            return skill::WHO_YOU_ARE_NO_ASK.to_owned();
        }
        let note = if visit {
            self.definition.visit_reoffer(step).to_owned()
        } else {
            self.definition.note(step, again).to_owned()
        };
        // The four-angle photos (`LAMP_FACE_ANGLES`, walk v1): one yes, the
        // name's, and no face question (lamp-0c89, 9 Dec 14:18: the name's
        // yes, then "May I remember your face?" and its yes, looped).
        if step == Step::WhoYouAre && face_angles::on() && !self.walk_v2 {
            return note.replace(FACE_QUESTION_ASKED, PHOTOS_ON_THE_NAMES_YES);
        }
        note
    }

    /// "Who you are" just ended done with no face saved, on a lamp that
    /// keeps faces (#5139): a conversation with nobody known in view keeps
    /// nothing, so the walk says that what it remembers waits for a face,
    /// and asks for the face once more later ([`Progress::face_again`]).
    /// Not after that ask itself (`face_only`): it is asked once more, not
    /// again and again.
    fn name_only(&mut self, face_only: bool, told: Vec<String>) {
        if !self.face_kept || face_only {
            return;
        }
        // With nothing asked (`LAMP_FACE_NO_ASK`): the name only, the face
        // never asked for once more, and a line that promises nothing about
        // the face ([`skill::NAME_ONLY_NO_ASK`]).
        if self.face_no_ask {
            eprintln!(
                "lamp-voice: onboarding: who_you_are done with the name only: memory waits for a face, not asked for again (LAMP_FACE_NO_ASK)"
            );
            self.owed_after = self.owed.replace(skill::NAME_ONLY_NO_ASK.to_owned());
            self.save();
            return;
        }
        self.desired.face_again_names = told.into_iter().take(MOST_TOLD_IDS).collect();
        eprintln!(
            "lamp-voice: onboarding: who_you_are done with the name only: memory waits for a face, asked for once more later"
        );
        self.desired.face_again = true;
        // A last line the step's end owed is said after it (#5499).
        self.owed_after = self.owed.replace(skill::NAME_ONLY.to_owned());
        self.save();
    }

    /// A line the person finished, for [`Self::learn_later`]: "forget my
    /// face" stops the ask for good. Whether it was answered or declined
    /// is the model's to judge ([`learn_later::declined`]), told by the
    /// mailbox ([`Self::learn_later_told`]).
    fn learn_later_heard(&mut self, text: &str, now_us: u64) {
        if self.learn_later && self.moment.heard(text, now_us) {
            self.learn_later_stopped("forget my face");
        }
    }

    /// The model's judgment of the ask's answer, from the mailbox: answered
    /// gives the ask back; declined stops it for good.
    fn learn_later_told(&mut self, told: &str) {
        if self.desired.learn_later.asked_at_unix_s.is_none() {
            return;
        }
        match told {
            "answered" => {
                self.desired.learn_later.unanswered =
                    self.desired.learn_later.unanswered.saturating_sub(1);
                self.save();
            }
            "declined" => self.learn_later_stopped("declined"),
            _ => {}
        }
    }

    /// Never asked again, kept in the file.
    fn learn_later_stopped(&mut self, why: &str) {
        if !self.desired.learn_later.stopped {
            eprintln!(
                "lamp-voice: onboarding: \"What should I call you?\" is never asked again: {why} (LAMP_FACE_LEARN_LATER)"
            );
        }
        self.desired.learn_later.stopped = true;
        self.save();
    }

    /// "What should I call you?" once (`LAMP_FACE_LEARN_LATER`, #7876),
    /// the walk over and nothing of it led: the eyes know nobody, one face
    /// in view, seen saying the conversation's first line, a greeting only,
    /// the lamp's answer to it over a moment ago, and the bounds kept in the
    /// file ([`learn_later::Kept::may_ask`]). English only, as the walk's
    /// name reading is. Its own line: no chat, so nothing is read from
    /// memory for it, and the second route keeps it out of memory
    /// ([`learn_later::is_ask`]).
    fn ask_learn_later(
        &mut self,
        now_us: u64,
        can_speak: bool,
        face: Option<Framing>,
    ) -> Option<String> {
        let knows_nobody = || {
            self.learn_known
                .as_ref()
                .and_then(|known| known.lock().ok().and_then(|known| *known))
                == Some(0)
        };
        let now_s = (self.unix_clock)() / 1_000;
        let due = self.learn_later
            && can_speak
            && self.led.is_none()
            && self.language.is_none()
            && face.is_some()
            && self.faces_in_view == Some(1)
            && self.moment.is_now(now_us)
            && self.desired.learn_later.may_ask(now_s)
            && knows_nobody();
        if !due {
            return None;
        }
        self.moment.asked(now_us);
        self.desired.learn_later.asked(now_s);
        self.save();
        self.records
            .push(json!({"kind":"onboarding_learn_later","asked":true,
                "unanswered":self.desired.learn_later.unanswered,"at_us":now_us}));
        eprintln!(
            "lamp-voice: onboarding: the eyes know nobody: \"What should I call you?\" asked after the greeting (LAMP_FACE_LEARN_LATER)"
        );
        Some(learn_later::ASK.to_owned())
    }

    /// The face asked for once more ([`Progress::face_again`]), once the
    /// walk is over: [`skill::Definition::later_after_s`] after its end, as
    /// a `later` step is, with someone there and the room quiet. "Who you
    /// are" is led again, its name known, for the face only: the save ends
    /// it and keeps the owner as the walk's own save does; a no or silence
    /// ends it as before, with nothing more said.
    fn ask_face_again(
        &mut self,
        now_us: u64,
        quiet_us: u64,
        can_speak: bool,
        face: Option<Framing>,
    ) -> Option<String> {
        // One face in view: with two, "may I remember your face" is no
        // one's in particular, nor is the face a save takes.
        let due = !self.walk_v2
            && self.desired.face_again
            && self.face_kept
            && !self.face_no_ask
            && can_speak
            && face.is_some()
            && self.faces_in_view.is_none_or(|faces| faces == 1)
            && quiet_us >= START_QUIET_US;
        if !due {
            return None;
        }
        let ended = self
            .desired
            .steps
            .values()
            .map(|kept| kept.at_unix_s)
            .max()
            .unwrap_or(0);
        if (unix_ms() / 1_000).saturating_sub(ended) < self.definition.later_after_s {
            return None;
        }
        // Spent once asked: a pause, nobody there or a restart never asks it
        // a third time.
        self.desired.face_again = false;
        let owner_ids = std::mem::take(&mut self.desired.face_again_names);
        self.save();
        self.led = Some(Led {
            step: Step::WhoYouAre,
            asked_us: Some(now_us),
            heard: Answers {
                name: true,
                ..Answers::default()
            },
            // The nudge's name read and ask-back are for a name not yet known.
            name_heard: true,
            face_only: true,
            owner_ids,
            ..Led::default()
        });
        self.records.push(
            json!({"kind":"onboarding_step","step":Step::WhoYouAre.name(),"state":"asked",
                "face_only":true,"at_us":now_us}),
        );
        eprintln!("lamp-voice: onboarding: who_you_are: the face asked for once more");
        Some(skill::FACE_AGAIN.to_owned())
    }

    /// Whether the line about Harness is said, decided once and kept
    /// ([`Progress::harness_line`]), from the tasks part's last read, with
    /// its session record.
    ///
    /// Not known (the tasks part did not say) is not kept: the closing is
    /// said without the sentence and the next closing reads again (#5488
    /// review). Decided, the read is let go.
    fn decide_harness_line(&mut self) -> harness_line::Kept {
        let linked = match (&self.harness_read, &self.harness_socket) {
            (Some(read), _) => Some(
                read.lock()
                    .map_or(harness_line::Linked::Unknown, |read| *read),
            ),
            (None, Some(_)) => Some(harness_line::Linked::Unknown),
            (None, None) => None,
        };
        let kept = harness_line::decide(linked);
        if kept.is_final() {
            self.desired.harness_line = Some(kept);
        }
        self.keep_harness_read();
        eprintln!(
            "lamp-voice: onboarding: the line about Harness: {}",
            kept.name()
        );
        self.pending_records.push(
            json!({"kind":"onboarding_harness_line","outcome":kept.name(),
                "at_unix_ms":(self.unix_clock)()}),
        );
        kept
    }

    /// Whether the sentence is decided for good (a file from the build
    /// before may keep `unknown`, which is read again).
    fn harness_line_decided(&self) -> bool {
        self.desired
            .harness_line
            .is_some_and(harness_line::Kept::is_final)
    }

    /// Keeps the read of Harness's sign-in only while it can still matter:
    /// with the switch on and the sentence not decided, started on the
    /// tasks part's socket if not yet; otherwise let go, so its thread ends
    /// at its next wake rather than asking for the voice's whole life
    /// (#5488 review). Run when the file loads (a restart on a decided file
    /// starts nothing that lasts; a reset starts it again) and at each
    /// closing handed out; a read whose thread could not be started is
    /// kept as none, so the next of these starts it again.
    fn keep_harness_read(&mut self) {
        if !self.harness_line || self.harness_line_decided() {
            self.harness_read = None;
        } else if self.harness_read.is_none()
            && let Some(socket) = &self.harness_socket
        {
            self.harness_read = harness_line::start(socket.clone(), self.harness_spawn);
        }
    }

    /// "Preferences"' done line: with [`FIRST_TRIES_ENVIRONMENT`] on, the
    /// first time only, the one that also names a few things to try first
    /// (#5316); kept as said once handed to [`Self::owed`], so a cut line
    /// offered again is the same line, and nothing later says it again.
    ///
    /// With [`harness_line::ENVIRONMENT`] on, the first done line handed
    /// out also ends with the one sentence about Harness (#5488) when
    /// Harness is not signed in: inside the same quoted line, one turn,
    /// never a second speech; signed in, it is dropped. It rides on the done
    /// line wherever that is said. Decided once
    /// ([`Progress::harness_line`]), so no later done line says it; not
    /// known, decided at the next done line handed out.
    fn preferences_done(&mut self) -> &'static str {
        let tries = self.first_tries && !self.desired.tries_said;
        if tries {
            self.desired.tries_said = true;
        }
        let harness = self.harness_line
            && !self.harness_line_decided()
            && self.decide_harness_line() == harness_line::Kept::Said;
        match (tries, harness) {
            (true, true) => skill::PREFERENCES_DONE_TRIES_HARNESS,
            (true, false) => skill::PREFERENCES_DONE_TRIES,
            (false, true) => skill::PREFERENCES_DONE_HARNESS,
            (false, false) => skill::PREFERENCES_DONE,
        }
    }

    /// One step asked for again: its outcome and its own counts go, and
    /// every other step keeps what it ended with.
    fn redo_step(&mut self, step: Step, now_us: u64) {
        self.storage_failed = false;
        // The step redone is told asked again once its ask plays.
        self.asked_told = None;
        if step == Step::WhoYouAre {
            name_offer::reset();
        }
        if step == Step::WhereYouSit {
            // Photos still running from before end first, their angles let go.
            if self.sit_photos == SitPhotos::Running || face_angles::running() {
                face_angles::stop(false);
            }
            self.sit_photos = SitPhotos::Idle;
        }
        if self.walk_v2 {
            self.fence_walk_evidence();
            if let Some(index) = walk_v2::WALK
                .iter()
                .position(|candidate| *candidate == step)
            {
                self.desired.walk_v2_failures[index] = 0;
            }
            match step {
                Step::TrySkill => self.desired.walk_v2_failed_calls[0].clear(),
                Step::MakeSkill => {
                    self.desired.walk_v2_failed_calls[1].clear();
                    self.desired.walk_v2_make_refused = false;
                }
                _ => {}
            }
        }
        self.desired.steps.remove(step.name());
        self.desired.yes_redone(step.name());
        self.redoing_one = Some(step);
        match step {
            Step::HowYouSound => {
                self.forget_near();
                self.near.generation = 0;
                self.desired.call_told_only = false;
                self.desired.near_call_prompts = 0;
                self.desired.walk_v2_call_started_unix_ms = 0;
                self.near.v2_started_us = None;
                self.desired.near_call_tries.clear();
                self.desired.sentence_prompts = 0;
                self.desired.near_call_unheard = 0;
                self.desired.sentence_unheard = 0;
                self.desired.near_call_given_back = false;
                self.desired.sentence_given_back = false;
            }
            Step::GivingWay => {
                self.redo_giving();
                self.desired.giving_way_tries = 0;
            }
            Step::WhoYouAre => {
                if self.walk_v2 {
                    self.fence_walk_evidence();
                    self.desired.walk_v2_face_redo = true;
                    self.desired.walk_v2_face_existing_required |=
                        self.desired.walk_v2_face_receipt.is_some();
                    self.desired.walk_v2_face_receipt = None;
                    self.desired.walk_v2_face_target = None;
                    self.desired.walk_v2_name_decided = false;
                    self.desired.walk_v2_face_fault_lines = 0;
                    self.desired.walk_v2_face_fault_paused = false;
                    self.required_face_complete = false;
                }
                self.face_saved_unasked = false;
                self.face_saved_name = None;
                self.desired.face_again = false;
                self.desired.face_again_names.clear();
            }
            _ => {}
        }
        if self.led.as_ref().is_some_and(|led| led.step == step) {
            self.led = None;
            self.owed = None;
            self.owed_after = None;
            self.closing = None;
        }
        self.finished_recorded = false;
        self.pending_records
            .push(json!({"kind":"onboarding_redo","step":step.name(),"at_us":now_us}));
        self.save();
        self.fence_storage();
    }

    /// What the model reported through the provider worker: a step's end,
    /// one step asked for again, or that the walk starts again.
    fn current_walk_control(&self, told: &Value) -> bool {
        self.committed.walk_id.is_some_and(|id| id != 0)
            && self.desired.walk_id == self.committed.walk_id
            && told.get("walk_id").and_then(Value::as_u64) == self.committed.walk_id
            && self.desired.walk_v2_evidence_generation != 0
            && self.desired.walk_v2_evidence_generation
                == self.committed.walk_v2_evidence_generation
            && told.get("evidence_generation").and_then(Value::as_u64)
                == Some(self.desired.walk_v2_evidence_generation)
    }

    fn current_walk_skill_evidence(&self, told: &Value) -> bool {
        self.walk_start_allowed()
            && self.current_walk_control(told)
            && self.desired.walk_v2_face_target == self.committed.walk_v2_face_target
            && walk_v2::same_face_target(told, self.committed.walk_v2_face_target)
    }

    /// Consume only current, durably bound walk controls and task outcomes.
    fn apply_mailbox(&mut self, lines: &str, now_us: u64) {
        for line in lines.lines() {
            let Ok(mut told) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let verified_forget = self.walk_v2
                && told
                    .get("required_face_forgotten")
                    .and_then(|value| serde_json::from_value::<forget::Effect>(value.clone()).ok())
                    .is_some_and(|effect| {
                        effect.matches(
                            &self.committed,
                            &self.desired,
                            self.face_flow.forget_target(),
                        )
                    });
            if self.walk_v2 && told.get("required_face_forgotten").is_some() {
                if !verified_forget {
                    self.records
                        .push(json!({"kind":"onboarding_forget_refused","at_us":now_us}));
                    continue;
                }
                told = json!({"face_forgotten":true});
            }
            // The walk paused or carried on by voice (#8871 phase 2): the
            // worker's, after the person's own words.
            if self.walk_v2
                && let Some(walk) = told.get("walk").and_then(Value::as_str)
            {
                if !self.current_walk_control(&told) {
                    self.records.push(json!({"kind":"onboarding_voice_refused",
                        "walk":walk,"why":"stale_binding","at_us":now_us}));
                    continue;
                }
                match walk {
                    "name_declined"
                        if !self.desired.walk_v2_name_decided
                            && !self.voice_paused
                            && self.led.as_ref().is_some_and(|led| {
                                led.step == Step::WhoYouAre && led.asked_us.is_some()
                            }) =>
                    {
                        self.desired.owner = None;
                        self.desired.walk_v2_name_decided = true;
                        self.name_answer_since_us = None;
                        self.answer_opened_unix_ms = None;
                        self.state_key = None;
                        self.save();
                    }
                    "pause" if !self.voice_paused => {
                        self.fence_walk_evidence();
                        eprintln!(
                            "lamp-voice: onboarding: paused by voice: nothing asked until they carry on"
                        );
                        self.voice_paused = true;
                        self.desired.walk_v2_paused = true;
                        self.paused_offered = false;
                        self.paused_gone_since_us = None;
                        self.invalidate_near();
                        self.answer_opened_unix_ms = None;
                        self.state_key = None;
                        self.save();
                    }
                    "resume"
                        if self.walk_start_allowed()
                            && self.voice_paused
                            && self.committed.walk_v2_paused =>
                    {
                        eprintln!("lamp-voice: onboarding: carried on by voice");
                        self.voice_paused = false;
                        self.desired.walk_v2_paused = false;
                        self.save();
                    }
                    _ => {}
                }
                self.records
                    .push(json!({"kind":"onboarding_voice","walk":walk,"at_us":now_us}));
                continue;
            }
            // A face forgotten ([`face_forgotten`]): one saved earlier no
            // longer answers "who you are", and the owner mark goes, whoever's
            // face it was, so a later face saved under that name is never
            // taken for the owner (Reviewer-three's and the Reviewer-lead's
            // P2 on #4290). One that names the owner it drops
            // ([`owner_gone`]) is let go when the owner is another by now
            // ([`owner_renamed`]): their face was renamed, not forgotten.
            // A setup face save held for the yes to its read-back
            // ([`face_save_held`]): "who you are" stays open for it.
            // One let go before its yes ([`face_save_let_go`]) no longer
            // keeps it open (the Reviewer-lead's P3 on #5415).
            if let Some(held) = told.get("face_save_held").and_then(Value::as_bool) {
                if let Some(led) = self.led.as_mut()
                    && led.step == Step::WhoYouAre
                {
                    eprintln!(
                        "lamp-voice: onboarding: who_you_are: {}",
                        if held {
                            "a face save is held for the read-back's yes: the step stays open"
                        } else {
                            "the held face save was let go"
                        }
                    );
                    // A new hold clears an earlier let-go; a let-go counts
                    // only for a hold that was on.
                    if held {
                        led.heard.let_go_us = None;
                    } else if led.heard.save_held_us.is_some() {
                        led.heard.let_go_us = Some(now_us);
                    }
                    led.heard.save_held_us = held.then_some(now_us);
                }
                continue;
            }
            if told.get("face_forgotten").and_then(Value::as_bool) == Some(true) {
                if self.walk_v2 && !verified_forget {
                    continue;
                }
                if let Some(gone) = told.get("owner").and_then(Value::as_str)
                    && !self
                        .desired
                        .owner
                        .as_ref()
                        .is_some_and(|owner| same_owner(owner, gone))
                {
                    continue;
                }
                if self.walk_v2 {
                    self.fence_required_face(now_us);
                    self.required_face_complete = false;
                    self.desired.walk_v2_face_receipt = None;
                    self.desired.walk_v2_face_target = None;
                    self.desired.walk_v2_name_decided = false;
                    self.desired.walk_v2_face_redo = false;
                    self.desired.walk_v2_face_existing_required = false;
                    self.desired.steps.remove(Step::WhoYouAre.name());
                    self.desired.walk_v2_paused = true;
                    self.voice_paused = true;
                    self.fence_walk_evidence();
                }
                self.face_saved_unasked = false;
                self.face_saved_name = None;
                if self.desired.owner.take().is_some() || self.walk_v2 {
                    self.save();
                }
                continue;
            }
            // Legacy name-only rows cannot bind an association to a v2 face.
            // A qualified producer captured this exact identity before its work.
            if self.walk_v2
                && (told.get("owner_linked").is_some() || told.get("owner_renamed").is_some())
                && (!self.face_flow.shared_ready()
                    || !self.current_walk_control(&told)
                    || self.committed.walk_v2_face_target.is_none()
                    || self.committed.walk_v2_face_target != self.desired.walk_v2_face_target
                    || !walk_v2::same_face_target(&told, self.committed.walk_v2_face_target)
                    || self.committed.walk_v2_face_receipt.is_none()
                    || self.committed.walk_v2_face_receipt != self.desired.walk_v2_face_receipt
                    || told
                        .get("face_receipt")
                        .and_then(|v| serde_json::from_value::<BootId>(v.clone()).ok())
                        != self.committed.walk_v2_face_receipt)
            {
                continue;
            }
            // The owner's face renamed ([`owner_renamed`]): the owner is
            // the new name, only while it is still the old one, bounded as
            // a saved name is.
            if let Some(renamed) = told.get("owner_renamed") {
                let from = renamed.get("from").and_then(Value::as_str);
                let to = renamed
                    .get("to")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && name.len() <= 64);
                if let (Some(from), Some(to)) = (from, to)
                    && self
                        .desired
                        .owner
                        .as_ref()
                        .is_some_and(|owner| same_owner(owner, from))
                {
                    self.desired.owner = Some(to.to_owned());
                    self.save();
                }
                continue;
            }
            // The owner's face linked to the typed name by their own words
            // ([`owner_linked`], #7501): kept as the owner only while none
            // is kept, never over one, bounded as a saved name is.
            if let Some(linked) = told.get("owner_linked") {
                let name = linked
                    .as_str()
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && name.len() <= 64);
                if let Some(name) = name
                    && self.desired.owner.is_none()
                {
                    self.desired.owner = Some(name.to_owned());
                    self.save();
                    eprintln!(
                        "lamp-voice: onboarding: the owner's face linked to the typed name, kept as the owner"
                    );
                }
                continue;
            }
            // A redo by voice while the app leads is the app's to decide
            // (`LAMP_ONBOARDING_APP_LEADS`): asked of it, nothing redone.
            if let Some(what) = told.get("redo_asked").and_then(Value::as_str) {
                self.app_redo_asked(what);
                continue;
            }
            // With the switch on, a redo by voice is never done here,
            // whoever leads and walk or none (re-onboarding starts from
            // the app, the owner, 9 Dec).
            if self.app.on && !self.walk_v2 && !self.app.by_app {
                if told.get("redo").and_then(Value::as_bool) == Some(true) {
                    self.app_redo_asked(REDO_ALL);
                    continue;
                }
                if let Some(step) = told.get("redo_step").and_then(Value::as_str) {
                    let step = step.to_owned();
                    self.app_redo_asked(&step);
                    continue;
                }
            }
            if told.get("redo").and_then(Value::as_bool) == Some(true) {
                if self.walk_v2
                    && (told.get("walk_confirmed").and_then(Value::as_bool) != Some(true)
                        || !self.current_walk_control(&told)
                        || !self.face_flow.confirm_erased_redo())
                {
                    self.records.push(json!({"kind":"onboarding_redo_refused",
                        "why":"confirmation_missing","at_us":now_us}));
                    continue;
                }
                self.storage_failed = false;
                if !self.walk_v2 {
                    self.invalidate_privacy(privacy::Invalidation::Redo);
                }
                self.forget_near();
                self.near.generation = 0;
                self.redo_giving();
                self.near.v2_started_us = None;
                self.face_saved_unasked = false;
                self.face_saved_name = None;
                self.privacy_flow.loaded = true;
                self.privacy_flow.maintenance_failed = false;
                self.privacy_flow.failures = 0;
                self.privacy_flow.unsaid = 0;
                self.privacy_flow.no_receipt_since = None;
                self.privacy_flow.waited_out = false;
                self.privacy_flow.generation = 0;
                let previous = self.desired.clone();
                self.desired = self.desired.redone();
                if self.walk_v2 {
                    self.start_gate.explicitly_started = true;
                    self.start_gate.result = None;
                    self.desired.walk_v2_face_fault_lines = 0;
                    self.desired.walk_v2_face_fault_paused = false;
                    // This walk has no privacy lesson; redo does not revoke
                    // unrelated existing permissions or acoustic calibration.
                    self.desired.yes_redone_at_unix_s = previous.yes_redone_at_unix_s;
                    self.desired.yes_taken_back = previous.yes_taken_back;
                    self.voice_paused = false;
                    self.desired.walk_v2_face_redo = true;
                    self.desired.walk_v2_face_existing_required = previous
                        .walk_v2_face_existing_required
                        || previous.walk_v2_face_receipt.is_some();
                    self.desired.walk_v2_evidence_generation = previous.walk_v2_evidence_generation;
                    self.fence_walk_evidence();
                    self.coached.clear();
                    self.reask = None;
                    self.reasked = None;
                    self.paused_offered = false;
                    self.paused_gone_since_us = None;
                    self.asked_told = None;
                    self.asked_held_us = None;
                    self.asked_lead_done = false;
                    self.state_key = None;
                    self.answer_opened_unix_ms = None;
                    self.required_face_complete = false;
                }
                self.redoing_one = None;
                self.opener_turn = None;
                self.opener_unsaid = 0;
                // The new walk's first step is told asked again, with its id.
                self.asked_told = None;
                // Photos waiting for a name from the walk before: let go.
                if self.sit_photos == SitPhotos::Taken {
                    self.settle_sit_photos(Outcome::Skipped);
                }
                self.sit_photos = SitPhotos::Idle;
                self.led = None;
                self.owed = None;
                self.owed_after = None;
                self.closing = None;
                self.finished_recorded = false;
                self.pending_records.clear();
                self.pending_records
                    .push(json!({"kind":"onboarding_redo","at_us":now_us}));
                self.save();
                self.fence_storage();
                continue;
            }
            // The model's judgment of "What should I call you?"'s answer
            // (`LAMP_FACE_LEARN_LATER`, #7876).
            if let Some(learn) = told.get("learn_later").and_then(Value::as_str) {
                self.learn_later_told(learn);
                continue;
            }
            if let Some(step) = told
                .get("redo_step")
                .and_then(Value::as_str)
                .and_then(Step::named)
                .filter(|step| *step != Step::Privacy)
            {
                if self.walk_v2 {
                    // V2 reset is the local whole-walk confirmation protocol.
                    // Old queued model packets cannot reopen an individual step.
                    self.records.push(json!({"kind":"onboarding_redo_refused",
                        "why":"confirmation_missing","at_us":now_us}));
                    continue;
                }
                // A step out of the order keeps its outcome (#5499): the walk
                // never leads it, and lamp-update reads it as over.
                if self.definition.order.contains(&step) {
                    self.redo_step(step, now_us);
                } else {
                    eprintln!(
                        "lamp-voice: onboarding: redo of {} refused: not in the walk's order",
                        step.name()
                    );
                }
                continue;
            }
            // A report naming no step is for the step led now (#5499): the
            // model is told no step's name but in that step's own words.
            let step = match told.get("step") {
                Some(name) => name.as_str().and_then(Step::named),
                None => self.led.as_ref().map(|led| led.step),
            };
            if told.get("example_refused").and_then(Value::as_bool) == Some(true) {
                if self.walk_v2
                    && step == Some(Step::MakeSkill)
                    && told.get("by").and_then(Value::as_str) == Some(crate::made_skill::MAKE)
                    && told.get("outcome").is_none()
                    && !self.voice_paused
                    && !self.desired.walk_v2_make_refused
                    && self
                        .led
                        .as_ref()
                        .is_some_and(|led| led.step == Step::MakeSkill && led.asked_us.is_some())
                    && !self.desired.steps.contains_key(Step::MakeSkill.name())
                    && self.current_walk_skill_evidence(&told)
                {
                    self.desired.walk_v2_make_refused = true;
                    self.state_key = None;
                    self.save();
                }
                continue;
            }
            // No name in the walk's own "who you are" answers (`who_words`,
            // the face photos on): the step it leads ends `later`.
            if step == Some(Step::WhoYouAre)
                && !self.walk_v2
                && told.get("by").and_then(Value::as_str) == Some("read_back")
                && told.get("outcome").and_then(Value::as_str) == Some("later")
            {
                if self
                    .led
                    .as_ref()
                    .is_some_and(|led| led.step == Step::WhoYouAre)
                {
                    eprintln!(
                        "lamp-voice: onboarding: who_you_are: no name in {} lines: later",
                        who_words::MOST_TRIES
                    );
                    self.finish(Step::WhoYouAre, Outcome::Later, None, now_us);
                }
                continue;
            }
            let outcome = told
                .get("outcome")
                .and_then(Value::as_str)
                .and_then(Outcome::named);
            let (Some(step), Some(outcome)) = (step, outcome) else {
                continue;
            };
            if self.walk_v2 && step == Step::WhoYouAre {
                self.records
                    .push(json!({"kind":"onboarding_face_report_ignored",
                    "why":"required_receipt_only","at_us":now_us}));
                continue;
            }
            // The face photos' end in "where you sit" ([`face_angles::BY_PHOTOS`]):
            // the step ends done, the sitting seen before them.
            if step == Step::WhereYouSit
                && told.get("by").and_then(Value::as_str) == Some(face_angles::BY_PHOTOS)
            {
                if self.sit_photos == SitPhotos::Running && outcome == Outcome::Failed {
                    self.sit_photos = SitPhotos::Idle;
                    self.records.push(json!({"kind":"onboarding_sit_photos",
                        "state":"camera_fault","at_us":now_us}));
                    self.finish(step, Outcome::Failed, None, now_us);
                } else if self.sit_photos == SitPhotos::Running {
                    self.sit_photos = SitPhotos::Taken;
                    self.finish(step, Outcome::Done, None, now_us);
                    // Taken again with the name already confirmed (the
                    // app's go of "where you sit" after "who you are"):
                    // kept under it at once.
                    if self
                        .desired
                        .steps
                        .get(Step::WhoYouAre.name())
                        .is_some_and(|kept| kept.outcome == Outcome::Done)
                        && self.desired.owner.is_some()
                    {
                        self.settle_sit_photos(Outcome::Done);
                        self.sit_photos = SitPhotos::Idle;
                    }
                }
                continue;
            }
            // "Who you are" done with no name and none confirmed before, with
            // the photos as a step: not taken, the step waits for the name
            // (lamp-0c89, 9 Dec 15:52).
            if step == Step::WhoYouAre
                && outcome == Outcome::Done
                && face_photos_on()
                && !self.walk_v2
                && self.desired.owner.is_none()
                && told
                    .get("name")
                    .and_then(Value::as_str)
                    .is_none_or(|name| name.trim().is_empty())
            {
                eprintln!(
                    "lamp-voice: onboarding: who_you_are done with no name: not taken, the face photos need it"
                );
                continue;
            }
            // "Who you are" done with the name confirmed: the photos keep the
            // face under it (`LAMP_FACE_ANGLES`).
            if step == Step::WhoYouAre
                && outcome == Outcome::Done
                && face_photos_on()
                && let Some(name) = told
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && name.len() <= 64)
            {
                self.desired.owner = Some(name.to_owned());
            }
            // Only the step being led, and a measured step only skipped:
            // "where you sit" is done by what the eyes see and "touch" by
            // what Controls feels, never by a word.
            // "Who you are" answered by the walk's own lines (the name said
            // back and one yes) before its ask began playing counts as asked:
            // the name is the step's (lamp-e82d, 12 Dec 10:25: the yes was
            // refused twice as not asked yet, and the name asked again).
            if step == Step::WhoYouAre
                && told.get("by").and_then(Value::as_str) == Some("read_back")
                && let Some(held) = self
                    .led
                    .as_mut()
                    .filter(|held| held.step == Step::WhoYouAre && held.asked_us.is_none())
            {
                held.asked_us = Some(now_us);
                eprintln!(
                    "lamp-voice: onboarding: who_you_are answered before its ask played: taken as asked"
                );
            }
            let led = self
                .led
                .as_ref()
                .is_some_and(|led| led.step == step && led.asked_us.is_some());
            if self.walk_v2 && led && outcome == Outcome::Failed && walk_v2::STEPS.contains(&step) {
                let by = told.get("by").and_then(Value::as_str);
                let from_attempt = matches!(
                    (step, by),
                    (Step::TrySkill, Some("light_colour")) | (Step::MakeSkill, Some("make_skill"))
                );
                if from_attempt && !self.voice_paused && self.current_walk_skill_evidence(&told) {
                    let Some(key) = told
                        .get("attempt_key")
                        .and_then(Value::as_str)
                        .filter(|key| {
                            key.len() == 64
                                && key
                                    .bytes()
                                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        })
                    else {
                        continue;
                    };
                    let index = usize::from(step == Step::MakeSkill);
                    let calls = &mut self.desired.walk_v2_failed_calls[index];
                    if calls.len() >= 2 || calls.iter().any(|seen| seen == key) {
                        continue;
                    }
                    calls.push(key.to_owned());
                    self.finish(step, Outcome::Failed, None, now_us);
                    if self
                        .desired
                        .steps
                        .get(step.name())
                        .is_some_and(|kept| kept.outcome == Outcome::Later)
                    {
                        self.owed = Some(self.later_line(step));
                    }
                }
                continue;
            }
            // The walk Lamp leads by voice (#8871): "try a skill" and "make a
            // skill" end done only by a call the worker saw run from the
            // person's own line, and only while led; the walk says the end.
            if led && outcome == Outcome::Done && walk_v2::STEPS.contains(&step) {
                // A delayed worker result cannot finish a later retry, redo or
                // resumed walk, even when the same public step is led again.
                if self.walk_v2 && (self.voice_paused || !self.current_walk_skill_evidence(&told)) {
                    continue;
                }
                let by = told.get("by").and_then(Value::as_str);
                let line = match step {
                    Step::TrySkill if by.is_some_and(walk_v2::is_light_call) => {
                        Some(walk_v2::TRY_DONE.to_owned())
                    }
                    Step::MakeSkill if by == Some(crate::made_skill::MAKE) => walk_v2::read_back(
                        told.get("made").and_then(Value::as_str).unwrap_or_default(),
                        told.get("does").and_then(Value::as_str).unwrap_or_default(),
                        self.language,
                    ),
                    _ => None,
                };
                if let Some(line) = line {
                    eprintln!(
                        "lamp-voice: onboarding: {} done by {}",
                        step.name(),
                        by.unwrap_or_default()
                    );
                    self.records.push(
                        json!({"kind":"onboarding_heard","step":step.name(),"by":by,"at_us":now_us}),
                    );
                    self.finish(step, Outcome::Done, None, now_us);
                    self.owed_after = self.owed.replace(line);
                    continue;
                }
            }
            // A face `remember_my_face` saved (#3740) is no report of the
            // model's: its nudge record says so, and the walk's record names
            // the face save as what ended the step (the Reviewer-lead's P3s on
            // #3746).
            let by_face =
                told.get("by").and_then(Value::as_str) == Some(crate::known_faces::REMEMBER);
            // The name saved with the face, the owner's if it ends "who you
            // are" (#4118).
            let saved_name = by_face
                .then(|| told.get("name").and_then(Value::as_str))
                .flatten()
                .map(str::trim)
                .filter(|name| !name.is_empty() && name.len() <= 64)
                .map(|name| crate::language::without_vocative(name, self.language).to_owned());
            // The face asked for once more (#5139): only a save ends it as
            // the step's own end. The model's own report (a no, a skip)
            // ends the ask and leaves the step as it was kept, done.
            if led && !by_face && self.led.as_ref().is_some_and(|led| led.face_only) {
                self.led = None;
                self.records
                    .push(json!({"kind":"onboarding_heard","step":step.name(),
                    "face_only":true,"name_kept":false,"at_us":now_us}));
                continue;
            }
            // The model's done while a face save is held for the read-back's
            // yes waits for the hold (the Reviewer-lead's P3 on #5415): it
            // ends the step done, the name only, once the hold is over
            // (`tick`), unless the face is saved first.
            if led
                && !by_face
                && step == Step::WhoYouAre
                && outcome == Outcome::Done
                && let Some(held) = self.led.as_mut().filter(|held| {
                    held.heard
                        .save_held_us
                        .is_some_and(|at| now_us.saturating_sub(at) < FACE_SAVE_HELD_US)
                })
            {
                eprintln!(
                    "lamp-voice: onboarding: who_you_are: the model's done waits for the held face save"
                );
                held.heard.done_while_held = true;
                continue;
            }
            // The model's done with the name read back and no yes to it, and
            // no face saved, on a lamp that keeps faces (#5669): no name is
            // known, so it ends `later`, as the walk's own wait does.
            if led
                && !by_face
                && self.face_kept
                && step == Step::WhoYouAre
                && outcome == Outcome::Done
                && self.led.as_ref().is_some_and(Led::name_unconfirmed)
            {
                eprintln!(
                    "lamp-voice: onboarding: who_you_are: the model's done with the name unconfirmed"
                );
                self.nudge_record(true, now_us);
                self.unconfirmed_later(now_us);
                continue;
            }
            // The model's done after the name, with no face saved, on a lamp
            // that keeps faces: done with the name only (#5139).
            let name_only = led && !by_face && step == Step::WhoYouAre && outcome == Outcome::Done;
            let told = self.led.as_ref().map(Led::told).unwrap_or_default();
            if led && step.reportable(outcome) {
                self.nudge_record(!by_face, now_us);
                if by_face {
                    self.records.push(
                        json!({"kind":"onboarding_face_saved","step":step.name(),"at_us":now_us}),
                    );
                    // The face asked for once more (#5139) keeps the face, never
                    // the owner: it is asked of whoever is in front half an
                    // hour on, and nothing ties them to the setup's person
                    // (Thirteen's P2 on #5328).
                    if let Some(again) = self.led.as_ref().filter(|led| led.face_only) {
                        // Only under the name told at setup: anyone else in
                        // front keeps their face as an ordinary known face.
                        let same = saved_name.as_deref().is_some_and(|name| {
                            told_ids(name).iter().any(|id| again.owner_ids.contains(id))
                        });
                        if same {
                            self.desired.owner = saved_name.clone();
                        }
                        eprintln!(
                            "lamp-voice: onboarding: who_you_are: the face asked for once more was saved: {}",
                            if same {
                                "under the name told at setup: the owner"
                            } else {
                                "not under the name told at setup: a known face, not the owner"
                            }
                        );
                    } else if step == Step::WhoYouAre
                        && outcome == Outcome::Done
                        && saved_name.is_some()
                    {
                        self.desired.owner = saved_name.clone();
                    }
                }
                if step == Step::Privacy {
                    self.invalidate_privacy(privacy::Invalidation::Redo);
                    self.privacy_flow.pending_result = Some((outcome, None));
                } else if step == Step::HowYouSound {
                    // A skip leaves any earlier bar as it is; late evidence
                    // and a late write of this walk are dropped.
                    self.invalidate_near();
                    self.finish(step, outcome, None, now_us);
                } else if step == Step::GivingWay {
                    // Late evidence of this walk's try is dropped.
                    self.forget_giving();
                    self.finish(step, outcome, None, now_us);
                } else {
                    self.finish(step, outcome, None, now_us);
                }
                if name_only {
                    self.name_only(false, told);
                }
                // The step said is the step the record skipped (#3769),
                // before the walk's closing line when it was the last step
                // (the Reviewer-lead's P2 on #5809).
                if outcome == Outcome::Skipped
                    && let Some(line) = self.definition.skipped(step)
                {
                    self.owed_after = self.owed.replace(line.to_owned());
                }
            } else if by_face && step == Step::WhoYouAre && face_angles::on() && !self.walk_v2 {
                // The four-angle photos take the face when "who you are"
                // comes (lamp-0c89, 9 Dec 14:19: a save before it was asked
                // ended it at once, and no photos were taken).
                eprintln!(
                    "lamp-voice: onboarding: a face saved before \"who you are\" was asked: not kept for it, the photos take it (LAMP_FACE_ANGLES)"
                );
            } else if by_face && step == Step::WhoYouAre {
                // Saved while another step was led, or before this one was
                // asked (a tester's 7071 lamp, 27 Oct: the name told while
                // "where you sit" was asked): kept for when it comes up.
                self.face_saved_unasked = true;
                self.face_saved_name = saved_name.clone();
                // A face saved on their own ask after a name-only end: it
                // is not asked for again.
                if self.desired.face_again {
                    self.desired.face_again = false;
                    self.desired.face_again_names.clear();
                    self.save();
                }
                eprintln!(
                    "lamp-voice: onboarding: a face saved before \"who you are\" was asked: kept for it"
                );
            } else {
                let leading = self.led.as_ref().map(|led| {
                    let asked = if led.asked_us.is_some() {
                        ""
                    } else {
                        ", not asked yet"
                    };
                    format!("{}{asked}", led.step.name())
                });
                eprintln!(
                    "lamp-voice: onboarding: {} {:?} not taken: the step led is {}",
                    step.name(),
                    outcome,
                    leading.as_deref().unwrap_or("none")
                );
                self.records.push(
                    json!({"kind":"onboarding_report_refused","step":step.name(),
                    "outcome":outcome,"at_us":now_us}),
                );
            }
        }
    }
}

impl Drop for Onboarding {
    fn drop(&mut self) {
        self.fence_required_face(lamp_ipc::monotonic_us());
        #[cfg(test)]
        if let Some(owner) = self.fixture_storage.as_mut() {
            let _ = owner.finish(std::time::Duration::from_secs(2));
        }
    }
}

/// The joints that move the camera, as the eyes' full look has them (#842).
const HEAD: [&str; 3] = ["base_yaw", "head_pitch", "head_roll"];
/// How long a head is given to settle after the body last moved its own
/// goals: its gaze ramps the goals and the servos trail them, which is the
/// lamp looking, not a hand.
const SETTLE_US: u64 = 1_000_000;
/// Six of a servo's 4096 counts a turn from where it was asked to be.
const ARRIVED_RADIANS: f64 = 6.0 * std::f64::consts::TAU / 4_096.0;
/// Slower than this is not turning (the full look's line).
const STILL_RADIANS_A_SECOND: f64 = 25.0 * std::f64::consts::TAU / 4_096.0;

/// "yup", "exactly", "perfect", "uh-huh", "mm-hmm" and "mhm" too: common
/// answers to the name's read-back that were read as a new name (the
/// first builder's P2 on #5677).
const YES: [&str; 17] = [
    "yes", "yeah", "yep", "sure", "ok", "okay", "fine", "right", "correct", "please", "alright",
    "yup", "exactly", "perfect", "uh-huh", "mm-hmm", "mhm",
];
/// "wrong" and "incorrect" too: with the read-back's yes phrases, "You got it
/// wrong." must stay a no (the Reviewer-lead's P2 on #5677). "didn't" is no no
/// of its own: "I didn't catch that." asks again. "uh-uh", "mm-mm" and
/// "nuh-uh" too: they were kept as a name (Jarvis's P2 on #5677).
const NO: [&str; 11] = [
    "no",
    "nope",
    "not",
    "don't",
    "never",
    "none",
    "wrong",
    "incorrect",
    "uh-uh",
    "mm-mm",
    "nuh-uh",
];

/// Common ways of saying yes that hold a no word or none of [`YES`]: "No
/// problem", "I don't mind", "Of course", "Go ahead". On lamp-29e7 on 27 Oct
/// "who you are" took 5 minutes (#3883); a "no problem" there also cleared
/// the name heard.
const YES_PHRASES: [&[&str]; 7] = [
    &["no", "problem"],
    &["don't", "mind"],
    &["do", "not", "mind"],
    // "Yes, I wouldn't mind" (Third's P3 on #4529).
    &["wouldn't", "mind"],
    &["would", "not", "mind"],
    &["of", "course"],
    &["go", "ahead"],
];

/// Answers to the name's read-back (the first builder's P2 on #5677), a yes
/// there only: beside [`YES_PHRASES`] they would reach the consents, and
/// "That's it, forget it." would be a yes to face expressions.
const READ_BACK_YES_PHRASES: [&[&str]; 4] = [
    &["you", "got", "it"],
    &["that's", "it"],
    &["you", "did"],
    &["that's", "me"],
];

/// The read-back's no beside [`NO`] and any "…n't": the "…n't" words
/// written without their apostrophe, and "nah" (the Reviewer-lead's P3s at
/// e659c04e5b on #5768).
const READ_BACK_NO: [&str; 8] = [
    "not", "nah", "isnt", "wasnt", "didnt", "doesnt", "arent", "dont",
];

/// Lines no longer than this are an answer as a whole: "Sure, go ahead."
const SHORT_ANSWER_WORDS: usize = 4;

/// Yes phrases that are a yes only as the whole answer, after yes words
/// alone, or followed by "right" or "exactly": "You got it!", "Yep, you
/// did.", "You got it right." but never "You got it backwards." nor "You
/// did it backwards." (Jarvis's P2 on #5677).
const WHOLE_YES_PHRASES: [&[&str]; 2] = [&["you", "got", "it"], &["you", "did"]];

/// Where a [`YES_PHRASES`] phrase, or one of `more`, starting at `at` in
/// `words` ends, when one counts there as an answer.
fn yes_phrase_at(words: &[String], at: usize, more: &[&[&str]]) -> Option<usize> {
    YES_PHRASES.iter().chain(more).find_map(|phrase| {
        let end = at + phrase.len();
        let said = end <= words.len()
            && words[at..end]
                .iter()
                .zip(phrase.iter())
                .all(|(w, p)| w == p);
        let whole = !WHOLE_YES_PHRASES.contains(phrase)
            || (words[..at].iter().all(|w| YES.contains(&w.as_str()))
                && words
                    .get(end)
                    .is_none_or(|next| next == "right" || next == "exactly"));
        (said && whole).then_some(end)
    })
}

/// A line's words with its [`YES_PHRASES`] (and `more`) taken out, and
/// whether it had one. A phrase counts only as an answer: leading the line,
/// or in a short one. In a statement ("I'll go ahead and sit down", "There is
/// no problem with the wifi") it is only words (Fourteen's P2 on #3893).
fn without_yes_phrases<'a>(words: &'a [String], more: &[&[&str]]) -> (Vec<&'a str>, bool) {
    let mut rest = Vec::with_capacity(words.len());
    let mut found = false;
    let mut at = 0;
    let short = words.len() <= SHORT_ANSWER_WORDS;
    while at < words.len() {
        if let Some(end) = yes_phrase_at(words, at, more).filter(|_| short || at == 0) {
            found = true;
            at = end;
            continue;
        }
        rest.push(words[at].as_str());
        at += 1;
    }
    (rest, found)
}

/// A yes, with no no word; `more` yes phrases count too: the read-back's.
fn agrees(words: &[String], more: &[&[&str]]) -> bool {
    let (rest, phrase) = without_yes_phrases(words, more);
    (phrase || rest.iter().any(|word| YES.contains(word)))
        && !rest.iter().any(|word| NO.contains(word))
}

fn refuses(words: &[String]) -> bool {
    let (rest, _) = without_yes_phrases(words, &[]);
    rest.iter().any(|word| NO.contains(word))
}

/// Words that follow "I'm", "it's", "call me" or "my name is" without
/// being a name: "I'm fine", "it's okay", "I'm not sure" (the first
/// builder's P2 on #2526). The lamp's own name too.
/// ponytail: "lamp" stands for the lamp's name; read the configured name if
/// a lamp is ever called something else.
/// "that's", "you", "it", "did" and "got" too: "That's it." and "You did."
/// to the read-back were kept as a name (the first builder's P2 on #5677).
/// "That's" leads a name as "it's" does ("That's Walter.", the
/// Reviewer-lead's P3 on #5677), so what follows it in an answer is no name
/// either: "me", "my", "the", "what", "one", "great", "cool", "nice",
/// "lovely" and "awesome".
const NOT_A_NAME: [&str; 29] = [
    "fine", "good", "okay", "ok", "not", "sure", "here", "ready", "sorry", "just", "back", "busy",
    "tired", "lamp", "that's", "you", "it", "did", "got", "me", "my", "the", "what", "one",
    "great", "cool", "nice", "lovely", "awesome",
];
/// What a line of only a word or two is when it is not a name.
const NOT_A_NAME_ALONE: [&str; 8] = ["what", "huh", "hmm", "um", "uh", "hey", "hi", "hello"];

/// A "…n't" is never a name: "Nah, isn't." to the read-back was kept as one
/// (the Reviewer-lead's P3 at e659c04e5b on #5768).
fn not_a_name(word: &str) -> bool {
    NOT_A_NAME.contains(&word) || YES.contains(&word) || NO.contains(&word) || word.ends_with("n't")
}

/// Where a name starts in `words` (of `text`): after "call me", "name is",
/// "I am", "I'm" or "it's"; after "that's" only when the next word is
/// written with a capital and is no [`not_a_name`] word, so "That's Walter."
/// names him and "That's awful.", "That's a shame." and "That's so wrong."
/// name nobody, while "That's close, it's Wally." names him by its "it's"
/// (Jarvis's P2 on #5677).
fn name_from(text: &str, words: &[String]) -> Option<usize> {
    let at = |i: usize| words.get(i).map(String::as_str);
    // The words as written, one for each of `words` ([`words_of`]).
    let written: Vec<&str> = text
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .collect();
    let capital = |i: usize| {
        written
            .get(i)
            .and_then(|word| word.chars().next())
            .is_some_and(char::is_uppercase)
    };
    (0..words.len()).find_map(|i| match (at(i), at(i + 1)) {
        (Some("call"), Some("me")) | (Some("name"), Some("is")) | (Some("i"), Some("am")) => {
            Some(i + 2)
        }
        (Some("i'm" | "it's"), _) => Some(i + 1),
        (Some("that's"), Some(next)) if capital(i + 1) && !not_a_name(next) => Some(i + 1),
        _ => None,
    })
}

/// "Call me Marie", "my name is Marie", "I'm Marie", or the name alone,
/// never a question.
/// ponytail: English only, as the notes are; a word list, not a parser.
fn names_someone(text: &str, words: &[String]) -> bool {
    let at = |i: usize| words.get(i).map(String::as_str);
    match name_from(text, words) {
        Some(i) => at(i).is_some_and(|word| !not_a_name(word)),
        None => {
            (1..=2).contains(&words.len())
                && !text.contains('?')
                && !words
                    .iter()
                    .any(|word| not_a_name(word) || NOT_A_NAME_ALONE.contains(&word.as_str()))
        }
    }
}

/// The name a line tells, as [`names_someone`] finds it: the words after
/// "call me", "name is", "I am", "I'm" or "it's" (two at most), or a line
/// of one or two words. English words only; none when it tells none.
fn name_told(text: &str) -> Option<String> {
    let words = words_of(text);
    if !names_someone(text, &words) {
        return None;
    }
    let name: Vec<String> = match name_from(text, &words) {
        Some(i) => words[i..].iter().take(2).cloned().collect(),
        None => words,
    };
    (!name.is_empty()).then(|| name.join(" "))
}

/// Whether the lamp's words `lamp` read back the person's `name` (#5669):
/// they hold the name, as said or spelled (`known_faces::said_back`, never
/// the face question), and one of their questions asks whether it is right
/// ([`asks_if_right`]). Any wording the model uses counts (Jarvis's P2 on
/// #5677); a question about the name that asks something else ("Walter,
/// lovely! Is that short for anything?") does not.
fn is_read_back(name: &str, lamp: &str) -> bool {
    if !crate::known_faces::said_back(name, lamp) {
        return false;
    }
    let name_words = words_of(name);
    questions(lamp).any(|question| asks_if_right(&words_of(question), &name_words))
}

/// The sentences of `text` that end in a question mark, each without it. A
/// ':' or ';' ends one too: "Let me say it right away, Walter: is that short
/// for anything?" asks only its last part (Jarvis's P3 on #5677).
fn questions(text: &str) -> impl Iterator<Item = &str> {
    let mut from = 0;
    text.char_indices().filter_map(move |(at, mark)| {
        if !matches!(mark, '?' | '.' | '!' | ':' | ';') {
            return None;
        }
        let sentence = &text[from..at];
        from = at + mark.len_utf8();
        (mark == '?').then_some(sentence)
    })
}

/// Whether one question's own `words` ask if the name is right (Jarvis's
/// P2 on #5677, at `651c9dba`): "get" or "got" then "right" ("did I get
/// that right", "did I get Walter right"); "is that right" or "is that
/// correct"; a last "right" or "correct" ("Walter, right?", "So it's
/// Walter, correct?") but never "all right"; "the name you" ("Is that the
/// name you want me to know you by?"); or "is it" and the name. "All
/// right, Walter! Is that short for anything?", "are you sitting right in
/// front of me?", "Is that the name of someone in your family?" and
/// "what's the correct way to say it?" ask something else.
fn asks_if_right(words: &[String], name: &[String]) -> bool {
    let is = |at: usize, word: &str| words.get(at).is_some_and(|w| w == word);
    // "hear" and "say" too: "Did I hear that right?", "Am I saying it
    // right?", "Did I hear you correctly?" (the Reviewer-lead's P3 on #5677).
    // The "right" comes straight after the verb, with only "that", "it", "you",
    // "me", "the/my/your name" or the name between, so "Got it, Walter, are
    // you sitting right in front of me?" and "let me get this right: …" ask
    // something else (Jarvis's P2 at `d76f2960`).
    let between = |word: &str| {
        ["that", "it", "you", "me", "the", "my", "your", "name"].contains(&word)
            || name.iter().any(|part| part == word)
    };
    // "right here", "right now", "right away", … is no "right": "Walter, I
    // got you right here, shall we start?" (Jarvis's P3 on #5677).
    let gets_right = (0..words.len()).any(|at| {
        if !["get", "got", "hear", "heard", "say", "saying", "said"].contains(&words[at].as_str()) {
            return false;
        }
        let cue = (at + 1..words.len().min(at + 5)).find(|&cue| !between(words[cue].as_str()));
        cue.is_some_and(|cue| {
            words[cue] == "correctly"
                || (words[cue] == "right"
                    && !words.get(cue + 1).is_some_and(|next| {
                        ["here", "there", "now", "away", "back"].contains(&next.as_str())
                    }))
        })
    });
    let is_that = (0..words.len()).any(|at| {
        is(at, "is") && is(at + 1, "that") && (is(at + 2, "right") || is(at + 2, "correct"))
    });
    let last = words.len().checked_sub(1);
    let ends_on = last
        .is_some_and(|at| (is(at, "right") || is(at, "correct")) && !(at > 0 && is(at - 1, "all")));
    let the_name_you =
        (0..words.len()).any(|at| is(at, "the") && is(at + 1, "name") && is(at + 2, "you"));
    let is_it_name = !name.is_empty()
        && words
            .windows(2 + name.len())
            .any(|run| run[0] == "is" && run[1] == "it" && run[2..] == *name);
    gets_right || is_that || ends_on || the_name_you || is_it_name
}

/// A name's ids, never its words: the whole name and its first word
/// (`lamp_msgs::known::person_id`, as the eyes key a name), so "Marie" told
/// and "Marie Curie" saved, or the other way round, are one name.
fn told_ids(name: &str) -> Vec<String> {
    let name = name.trim();
    let mut ids = vec![lamp_msgs::known::person_id(name)];
    if let Some(first) = name.split_whitespace().next()
        && first != name
    {
        ids.push(lamp_msgs::known::person_id(first));
    }
    ids
}

/// A yes beside "hello" in a line ([`Onboarding::heard`]'s `preferences`):
/// [`YES`] without the words a greeting has too ("Hi, I'm fine", "Hello,
/// right"), and with no no word.
fn hello_yes(words: &[String]) -> bool {
    const HELLO_YES: [&str; 7] = ["yes", "yeah", "yep", "sure", "ok", "okay", "alright"];
    words.iter().any(|word| HELLO_YES.contains(&word.as_str())) && !refuses(words)
}

/// Whether `first` is said right before `then` in `words`.
fn said_together(words: &[String], first: &str, then: &str) -> bool {
    words
        .windows(2)
        .any(|pair| pair[0] == first && pair[1] == then)
}

/// Words that put the hello off rather than answer it, alone ("Hold on,
/// okay, one second.", "No, tell me more first.", "Maybe later.").
const PUTS_OFF: [&str; 14] = [
    "wait", "hold", "moment", "second", "minute", "slower", "first", "more", "check", "later",
    "maybe", "perhaps", "unsure", "dunno",
];

/// Words that put it off only together, so "No, I don't think so." and "Yes,
/// I mean it." still answer: "let me think", "not sure", "I don't know",
/// "no idea", "think about it".
const PUTS_OFF_TOGETHER: [(&str, &str); 5] = [
    ("let", "me"),
    ("not", "sure"),
    ("don't", "know"),
    ("no", "idea"),
    ("think", "about"),
];

/// A line that puts the walk's hello question off rather than answers it
/// ([`Onboarding::heard`]'s `preferences`, Reviewer-three's P2s on #4480):
/// a word of [`PUTS_OFF`], a pair of [`PUTS_OFF_TOGETHER`], or "what" with
/// "mean" ("Okay, what does that mean.").
fn puts_off_the_hello(words: &[String]) -> bool {
    let has = |word: &str| words.iter().any(|said| said == word);
    PUTS_OFF.iter().any(|word| has(word))
        || PUTS_OFF_TOGETHER
            .iter()
            .any(|(first, then)| said_together(words, first, then))
        || (has("what") && has("mean"))
}

/// The parts of the day "good" makes a greeting of.
const DAY_PARTS: [&str; 4] = ["morning", "afternoon", "evening", "night"];

/// A greeting: "hello", "hi", "hey" or "greet", or a part of the day right
/// after "good" ("Good evening, Lamp.", Fourteen's P2 on #3673).
fn greets(words: &[String]) -> bool {
    words.iter().enumerate().any(|(at, word)| {
        matches!(word.as_str(), "hello" | "hellos" | "hi" | "hey" | "greet")
            || (at > 0 && words[at - 1] == "good" && DAY_PARTS.contains(&word.as_str()))
    })
}

/// An answer about the hours to keep quiet: a time named, or none. The
/// question's own words ("quiet", "hours") are no answer: "What are quiet
/// hours?" names none (Reviewer-three's P2 on #4346). An hour said as a
/// word, two to twelve, is a time here too, so "Quiet from ten until I wake
/// up again." answers despite its "again". Not "one": "Can you say that one
/// more time?" asks again, and the hour one comes with "am", "pm" or
/// "o'clock". Not in [`names_hours`]: "Yes, any time from seven." answers the
/// hello (Reviewer-three's P2s on #4384). An hour word counts only beside a
/// time cue, "from ten", "at six", "ten to six", so a question that only
/// says a number ("Which two questions?", "What, ten?") is no answer
/// (Fourth's P3 on #4384).
fn quiet_hours(words: &[String]) -> bool {
    const HOUR_WORDS: [&str; 11] = [
        "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    ];
    const CUE_BEFORE: [&str; 10] = [
        "from", "until", "till", "til", "to", "at", "around", "by", "between", "past",
    ];
    // After an hour, only what can't be a question's word: "ten to six" is
    // counted by "to six", and "at night" or "in the morning" by
    // `names_a_time`, while "Which two to pick?" or "the two in the middle"
    // name none (Seventh's P3s on #4399).
    const CUE_AFTER: [&str; 4] = ["o'clock", "am", "pm", "thirty"];
    let hour_named = words.iter().enumerate().any(|(at, word)| {
        HOUR_WORDS.contains(&word.as_str())
            && (at
                .checked_sub(1)
                .is_some_and(|before| CUE_BEFORE.contains(&words[before].as_str()))
                || words
                    .get(at + 1)
                    .is_some_and(|after| CUE_AFTER.contains(&after.as_str())))
    });
    names_a_time(words) || hour_named || words.iter().any(|word| NO.contains(&word.as_str()))
}

/// Hours named, in any words: a time, or "quiet" or "hours" ("Please stay
/// quiet after 10PM", for the hello's yes).
fn names_hours(words: &[String]) -> bool {
    names_a_time(words)
        || words
            .iter()
            .any(|word| matches!(word.as_str(), "quiet" | "hour" | "hours"))
}

/// A time or a part of the day. A part of the day right after "good" is a
/// greeting, not an hour: "Good evening, Lamp." names none.
fn names_a_time(words: &[String]) -> bool {
    const WHEN: [&str; 11] = [
        "night",
        "morning",
        "evening",
        "afternoon",
        "o'clock",
        "am",
        "pm",
        "noon",
        "midnight",
        "after",
        "before",
    ];
    words.iter().enumerate().any(|(at, word)| {
        let greeting = at > 0 && words[at - 1] == "good" && DAY_PARTS.contains(&word.as_str());
        !greeting && (WHEN.contains(&word.as_str()) || word.chars().any(|c| c.is_ascii_digit()))
    })
}

/// Where the head joints were last asked to be, and the body's own move of
/// that goal: where the move began and when the goal last changed. None
/// before the goal has changed since the first reading.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    goals: [f64; 3],
    moving: Option<([f64; 3], u64)>,
}

/// Whether the head is still, as far as the walk cares: every head joint
/// within [`ARRIVED_RADIANS`] of its goal and turning slower than
/// [`STILL_RADIANS_A_SECOND`], or trailing the body's own move of that goal.
/// The body's gaze keeps ramping its goals while it listens and speaks (8080
/// on lamp-52e6: base_yaw 1670 to 1807 in a minute, #4034); a servo behind
/// such a goal is the lamp looking, not someone moving it. Trailing means:
/// within [`SETTLE_US`] of the goal's last change, between where the move
/// began and the goal (give or take [`ARRIVED_RADIANS`]), and not turning
/// away from the goal. A joint past the goal, back beyond where the move
/// began, turning away from it, or off a goal the body has held for
/// [`SETTLE_US`] is moved by something else; a hand is also told by
/// `body/hand`. `asked` keeps the last reading; the first reading has
/// nothing to compare and gets no grace. What the body does not say
/// (velocity, goals) is not waited for.
fn head_still(joints: &lamp_msgs::JointState, asked: &mut Option<Asked>, now_us: u64) -> bool {
    let given = |list: &[f64]| list.len() == joints.name.len();
    let mut goals = [0.0; 3];
    for (at, name) in joints.name.iter().enumerate() {
        if let Some(which) = HEAD.iter().position(|head| head == name)
            && given(&joints.commanded)
        {
            goals[which] = joints.commanded[at];
        }
    }
    let moving = match *asked {
        Some(before) if before.goals == goals => before.moving,
        // A move under way goes on from where it began; a new one begins
        // at the goal the body held.
        Some(before) => Some((
            before
                .moving
                .filter(|&(_, at)| now_us.saturating_sub(at) < SETTLE_US)
                .map_or(before.goals, |(from, _)| from),
            now_us,
        )),
        None => None,
    };
    *asked = Some(Asked { goals, moving });
    let from = moving
        .filter(|&(_, at)| now_us.saturating_sub(at) < SETTLE_US)
        .map(|(from, _)| from);
    joints.name.iter().enumerate().all(|(at, name)| {
        let Some(which) = HEAD.iter().position(|head| head == name) else {
            return true;
        };
        let velocity = if given(&joints.velocity) {
            joints.velocity[at]
        } else {
            0.0
        };
        let turning = velocity.abs() > STILL_RADIANS_A_SECOND;
        if !(given(&joints.commanded) && given(&joints.position)) {
            return !turning;
        }
        let (goal, position) = (joints.commanded[at], joints.position[at]);
        let off = (goal - position).abs() > ARRIVED_RADIANS;
        if !off && !turning {
            return true;
        }
        from.is_some_and(|from| {
            let from = from[which];
            let low = from.min(goal) - ARRIVED_RADIANS;
            let high = from.max(goal) + ARRIVED_RADIANS;
            // Arriving at the goal, or turning toward it.
            let toward = !turning || !off || velocity * (goal - position) > 0.0;
            (low..=high).contains(&position) && toward
        })
    })
}

/// Words of a line, lower case, without the marks around them.
fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            // A curly apostrophe reads as a straight one, so "don’t mind"
            // is the phrase "don't mind" (Third's P3 on #4529).
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
                .replace('\u{2019}', "'")
        })
        .filter(|word| !word.is_empty())
        .collect()
}

/// What `text` says, by the walk's rules: in English, by the words above
/// ([`words_of`]); in the owner's language, by its own ([`in_language`]).
fn reading(language: Option<crate::language::Language>, text: &str) -> in_language::Reading {
    reading_with(language, text, &[])
}

/// [`reading`], with `more` yes phrases for its yes: the read-back's
/// ([`READ_BACK_YES_PHRASES`]), in English. `yes_or_no`, the consents'
/// reading, never takes them.
fn reading_with(
    language: Option<crate::language::Language>,
    text: &str,
    more: &[&[&str]],
) -> in_language::Reading {
    if let Some(language) = language {
        return in_language::read(language, text);
    }
    let words = words_of(text);
    let greeting = greets(&words);
    // Asking to hear it again is no answer, with or without its "?" ("Sorry,
    // can you repeat that", "What did you say", "I didn't catch that.":
    // Reviewer-two's and Reviewer-three's P3s on #4346).
    let again = words.first().is_some_and(|word| word == "what")
        || words.iter().any(|word| {
            matches!(
                word.as_str(),
                "repeat" | "pardon" | "again" | "catch" | "explain"
            )
        });
    // "Please" alone is no yes to the hello: in a line it is a request
    // ("Please tell me more."); "Please do." is one (Reviewer-three's P2 and
    // P3 on #4480).
    let yes = if greeting {
        hello_yes(&words)
    } else {
        agrees(
            &words
                .iter()
                .filter(|word| *word != "please")
                .cloned()
                .collect::<Vec<_>>(),
            more,
        ) || said_together(&words, "please", "do")
    };
    // Once asked, the hello takes its yes or no from a short answer ("That's
    // fine.", "Okay.", "No thanks."), or from a longer one that opens with a
    // firm yes or no ("Yes, any time from seven.", "Sure, until I tell you to
    // stop."); a longer line led by "okay" or "please" is the model's to lead
    // until they answer (Reviewer-three's P2 on #4480).
    let short = words.len() <= SHORT_ANSWER_WORDS;
    let firm = words.first().is_some_and(|word| {
        matches!(
            word.as_str(),
            "yes" | "yeah" | "yep" | "yup" | "sure" | "no" | "nope" | "nah"
        )
    }) || yes_phrase_at(&words, 0, more).is_some();
    // In the read-back (`more` given), any "…n't" (with or without its
    // apostrophe), "not" or "nah" is a no, wherever a yes word sits: "That
    // isn't right.", "Yeah, that isn't it." confirmed a wrong name (the
    // Reviewer-lead's P2s on #5768). "Yes, you didn't miss a letter." then
    // asks again, a cheap error; "I didn't catch that." still does.
    let negated = !more.is_empty() && !again && {
        let (rest, _) = without_yes_phrases(&words, more);
        rest.iter()
            .any(|word| word.ends_with("n't") || READ_BACK_NO.contains(word))
    };
    in_language::Reading {
        agrees: agrees(&words, more) && !negated,
        refuses: refuses(&words) || negated,
        names_someone: names_someone(text, &words),
        hello_yes: hello_yes(&words),
        about_hello: words
            .iter()
            .any(|word| matches!(word.as_str(), "hello" | "hellos" | "hi" | "greet"))
            && (hello_yes(&words) || refuses(&words)),
        greets: greeting,
        again,
        asks: text.contains('?'),
        empty: words.is_empty(),
        names_hours: names_hours(&words),
        quiet_hours: quiet_hours(&words),
        yes_or_no: yes_or_no(text),
        puts_off: false,
        answers_hello: (short || firm) && (yes || refuses(&words)),
        // "Sorry, can you repeat that please" took its "please" as the
        // hello's yes (Fourth, #4469's read); a line that puts it off
        // ([`puts_off_the_hello`]) is the walk's to wait for (Reviewer-three's
        // P2s on #4480).
        holds_hello: again || text.contains('?') || puts_off_the_hello(&words),
    }
}

/// A short line's yes or no; anything else is neither.
fn yes_or_no(text: &str) -> Option<bool> {
    let words = words_of(text);
    if words.is_empty() || words.len() > 4 {
        return None;
    }
    let (rest, phrase) = without_yes_phrases(&words, &[]);
    let has = |set: &[&str]| rest.iter().any(|word| set.contains(word));
    // A "…n't" left once the yes phrases are out ("don't mind" is one) is a
    // no: "Right, I don't." and "Yeah, I won't." were a yes, and a consent
    // with them (Fourth's P3 on #4469).
    if has(&["no", "nope", "nah", "not", "wrong"]) || rest.iter().any(|word| word.ends_with("n't"))
    {
        Some(false)
    } else if phrase
        || has(&[
            "yes", "yeah", "yep", "yup", "right", "correct", "exactly", "sure",
        ])
    {
        Some(true)
    } else {
        None
    }
}

/// A line that could be only a name: one or two words, after an "I'm",
/// and no question, yes, no, greeting or thanks. English words only.
fn name_in(text: &str) -> Option<String> {
    let words = name_words(text)?;
    if let Some(name) = spelled_in(&words) {
        return Some(name);
    }
    (1..=2).contains(&words.len()).then(|| words.join(" "))
}

/// The no words a spelled name may follow and still be read: "No, J O E.",
/// "Nope, W A L T E R." and "Nah, W A L T E R." read the same (Jarvis's P3
/// on #6446). Each is also [`is_a_no`], so none is ever the name itself.
const NO_LEADS: [&str; 3] = ["no", "nope", "nah"];

/// A line that spells a name ([`spelled_in`]), as the word it spells, read
/// as [`name_in`] reads a line: "W a l t e r." is "Walter". A name said
/// without its letters is none. English words only.
fn spelled_name_in(text: &str) -> Option<String> {
    // "No, J O E." is four words, so read as a plain no before any lead is
    // taken off: a leading "no", "nope" or "nah" ([`NO_LEADS`]) is dropped
    // and the rest read (a reviewer's P3 on #5695). "No." and "No, thanks." stay no name.
    let mut rest = text;
    let mut words = loop {
        if let Some(words) = name_words(rest) {
            break words;
        }
        let trimmed = rest.trim_start();
        let end = trimmed.find(char::is_whitespace)?;
        let first = trimmed[..end]
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if text.contains('?') || !NO_LEADS.contains(&first.as_str()) {
            return None;
        }
        rest = &trimmed[end..];
    };
    // "My name is Walter, W-A-L-T-E-R." and "It's spelled W A L T E R." (the
    // first builder's and the Reviewer-lead's P3s on #5695). "Sorry, it's
    // W A L T E R." and "No, it's W A L T E R." too (a reviewer's P3 on #5695):
    // each lead-in is taken off in turn.
    let leads = [
        &["sorry"][..],
        &["no"],
        &["nope"],
        &["nah"],
        &["it's"],
        &["its"],
        &["it", "is"],
        &["my", "name", "is"],
        &["spelled"],
        &["that's", "spelled"],
    ];
    while let Some(lead) = leads.iter().find(|lead| {
        words.len() > lead.len()
            && words
                .iter()
                .zip(lead.iter())
                .all(|(word, lead)| word.to_lowercase().replace('\u{2019}', "'") == *lead)
    }) {
        words.drain(..lead.len());
    }
    spelled_in(&words)
}

/// What the model is told beside the person's line at setup, with the
/// nudge off, while "who you are" is open, when that line spells their
/// name: the read-back to say, the name as a word, so the lamp never says
/// it back as its letters (#5580 row 2, a real lamp with product settings:
/// "W a l t e r." was read back "spelled out: W-A-L-T-E-R"). For that turn
/// only, beside its words; the step's own note ([`WHO_NOTE`]), given once
/// at the ask, says it too. `open` is read only for a line that spells a name (one
/// read of the small onboarding file). With the nudge on, the walk asks the
/// name back itself ([`Onboarding::heard_line`]); in another language no
/// name is read from the line, as there.
pub(crate) fn spelled_name_note(
    text: &str,
    nudge: bool,
    language: Option<crate::language::Language>,
    open: impl FnOnce() -> bool,
) -> Option<String> {
    if nudge || language.is_some() {
        return None;
    }
    let name = spelled_name_in(text)?;
    open().then(|| {
        format!(
            "(They spelled \"{name}\". Say it back as the name, only this: \"{name}, did I get that right?\" Never say its letters.)"
        )
    })
}

/// [`spelled_name_note`] as the voice's own settings have it: the walk's
/// file (`LAMP_ONBOARDING`, `LAMP_ONBOARDING_FILE`), its nudge (`LAMP_ONBOARDING_NUDGE`) and
/// the owner's language, for the second route's per-line notes.
pub(crate) fn spelled_name_note_now(text: &str) -> Option<String> {
    spelled_name_note(
        text,
        std::env::var(NUDGE_ENVIRONMENT).as_deref() == Ok("on"),
        crate::language::at_start(),
        || file_from_environment().is_some_and(|file| who_you_are_asked(&file, installed_order())),
    )
}

/// A name spelled, alone or after the name said ("J-A-N-E.", "Jane, J A
/// N E."), as the word it spells: nobody calls a person by the spelling of
/// their name (lamp-3e83, #5564).
fn spelled_in(words: &[&str]) -> Option<String> {
    if let Some(name) = letters_spelled(&words.join(" ")) {
        return Some(name);
    }
    // A name said and then spelled: the letters win, as the person's own
    // spelling of it ("Jane, J A Y N E." is Jayne: speech-to-text wrote the
    // word it knows; the first builder's P3 on #5695).
    // Letters that spell the word said keep the word's own form ("José, J O
    // S E." is José).
    // The name said first is a word, never one letter: 21 letters spelled
    // are not "A" and then 20 letters.
    let (first, rest) = words.split_first()?;
    if first.chars().filter(|c| !combining(*c)).count() < 2 || is_a_no(first) {
        return None;
    }
    let spelled = letters_spelled(&rest.join(" "))?;
    if crate::known_faces::folded_words(&spelled) == crate::known_faces::folded_words(first) {
        let first = first.trim_start_matches(combining);
        return marks_capped(first).then(|| first.to_owned());
    }
    Some(spelled)
}

/// Whether `word` says no ("not", "no", "nope", "nah", or one ending in
/// "n't"): never the name said before letters, so "No, it's not W A L T E
/// R." refuses the name it spells rather than keeping it (the
/// Reviewer-lead's P2 on #6446).
fn is_a_no(word: &str) -> bool {
    let word = word
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '\u{2019}')
        .to_lowercase()
        .replace('\u{2019}', "'");
    NO_LEADS.contains(&word.as_str()) || word == "not" || word.ends_with("n't")
}

/// The most letters a spelled name is read as: past it the line is no name
/// (a reviewer's P2 on #5695: 54 letters were dictated as one word).
const MOST_SPELLED_LETTERS: usize = 20;

/// Whether `c` is a combining accent, kept with its letter.
fn combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// The most combining marks one letter keeps: past it the line is no name
/// (a reviewer's P3 on #5695: "W" and 18 marks were quoted with all 18).
const MOST_MARKS_PER_LETTER: usize = 2;

/// Whether no letter of `word` carries more than [`MOST_MARKS_PER_LETTER`].
fn marks_capped(word: &str) -> bool {
    let mut marks = 0;
    word.chars().all(|c| {
        marks = if combining(c) { marks + 1 } else { 0 };
        marks <= MOST_MARKS_PER_LETTER
    })
}

/// Letters spelled one by one ([`crate::known_faces::letters_as_word`]
/// decides whether they are), as the word they make with the letters as
/// spoken: accents kept ("Z o ë" is Zoë), the first capitalised, the rest
/// lower case. None for a digit among them ("1 2 3 4 5") or more than
/// [`MOST_SPELLED_LETTERS`] (a reviewer's P2 and P3s on #5695).
fn letters_spelled(text: &str) -> Option<String> {
    crate::known_faces::letters_as_word(text)?;
    let mut word = String::new();
    let mut doubled = false;
    for token in text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || combining(c)))
        .map(|token| token.trim_matches('\''))
        .filter(|token| !token.is_empty())
    {
        let token = token.to_lowercase();
        if token == "double" {
            doubled = true;
            continue;
        }
        if !token
            .chars()
            .filter(|c| !combining(*c))
            .all(char::is_alphabetic)
        {
            return None;
        }
        if doubled && token == "u" {
            word.push('w');
        } else {
            word.push_str(&token);
            if doubled {
                word.push_str(&token);
            }
        }
        doubled = false;
    }
    // A mark before any letter has none to sit on: it is dropped, so
    // "\u{301} W A L T E R" is "Walter" (a reviewer's P3 on #5695).
    let word = word.trim_start_matches(combining);
    if word.chars().filter(|c| !combining(*c)).count() > MOST_SPELLED_LETTERS || !marks_capped(word)
    {
        return None;
    }
    let mut chars = word.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// A line's words as [`name_in`] reads them, without a leading "I'm" or
/// "it's": none for a question, a yes or no, a greeting or thanks.
fn name_words(text: &str) -> Option<Vec<&str>> {
    let greets = ["hello", "hi", "hey", "okay", "ok", "thanks", "thank"];
    if text.contains('?')
        || yes_or_no(text).is_some()
        || words_of(text)
            .iter()
            .any(|word| greets.contains(&word.as_str()))
    {
        return None;
    }
    let mut words: Vec<&str> = text
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !(c.is_alphanumeric() || combining(c))))
        .filter(|word| !word.is_empty())
        .collect();
    if words
        .first()
        .is_some_and(|word| ["i'm", "im", "it's", "its"].contains(&word.to_lowercase().as_str()))
    {
        words.remove(0);
    }
    let asks = ["what", "why", "how", "who", "where", "when", "which"];
    if words
        .first()
        .is_some_and(|word| asks.contains(&word.to_lowercase().as_str()))
    {
        return None;
    }
    Some(words)
}

/// Whether eyes that give close receipts are on the bus now: their
/// `eyes/camera_closed` publisher shows itself alive (#1802).
fn eyes_give_receipts(eyes: Option<&lamp_bus::Bus>) -> bool {
    eyes.and_then(|bus| bus.publishers(lamp_msgs::CameraClosed::TOPIC).ok())
        .is_some_and(|sources| sources.iter().any(|source| source.name == EYES_SOURCE))
}

/// The eyes' receipt for this close: theirs, for this close's token, the
/// device released, and said within [`CAMERA_RECEIPT_MS`] of the ask. A
/// receipt for another close, an older one or a late one proves nothing.
fn camera_receipt(
    eyes: Option<&lamp_bus::Bus>,
    close: privacy::CameraClose,
) -> Result<(), &'static str> {
    let message = eyes
        .ok_or("no_bus")?
        .latest(lamp_msgs::CameraClosed::TOPIC)
        .ok()
        .flatten()
        .ok_or("no_receipt")?;
    if message.header.source != EYES_SOURCE {
        return Err("not_the_eyes");
    }
    let receipt = message
        .parse::<lamp_msgs::CameraClosed>()
        .map_err(|_| "unreadable")?;
    if receipt.close != close.token {
        return Err("another_close");
    }
    if !receipt.released {
        return Err("not_released");
    }
    let at = message.header.at_unix_ms;
    if at < close.asked_unix_ms || at - close.asked_unix_ms > CAMERA_RECEIPT_MS {
        return Err("late");
    }
    Ok(())
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The largest face in a look, as a framing.
fn nearest(faces: &lamp_msgs::Faces) -> Option<Framing> {
    faces
        .faces
        .iter()
        .filter(|face| face.check().is_ok())
        .max_by(|one, other| {
            ((one.xmax - one.xmin) * (one.ymax - one.ymin))
                .total_cmp(&((other.xmax - other.xmin) * (other.ymax - other.ymin)))
        })
        .map(|face| Framing {
            size: face.ymax - face.ymin,
            x: face.xmin + face.xmax - 1.0,
            y: face.ymin + face.ymax - 1.0,
        })
}

/// The two functions the model is told of when the walk is switched on.
/// They name no step and no number of steps (#5499): the walk follows the
/// installed skill's `order`, the runner gives the model only the line of
/// the step it leads now, and takes a report only for that step. On
/// lamp-29e7 (29 Oct, #3702) a step the model was told of was asked in its
/// own words; on lamp-52e6 (6 Nov, 13:12 and 13:26) told of the walk's
/// steps, it asked two steps out of the walk and said "Step one is done ...
/// Now the second step". A step whose words call `setup_step` name
/// themselves; any other is the step led now, with `step` left out.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: STEP.into(),
            description: "Call this during your first meeting with someone, when what you were \
                          asked to lead has ended: done, skipped because they asked to skip it, \
                          or failed. If they want to skip the rest, call it skipped. Then go on \
                          talking as you were asked. Give step only as your words name it; \
                          otherwise leave it out. What the lamp checks itself, such as seeing or \
                          feeling them, ends by itself: you can only skip it. The runner says \
                          each line itself and counts every try: never name, number, announce, \
                          explain or ask a step yourself, never say what is done or what comes \
                          next, and never count calls or say how many are left."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "step": {"type": "string"},
                    "outcome": {"type": "string", "enum": ["done", "skipped", "failed"]},
                    "name": {"type": "string", "description": "Their name as they confirmed it, when you asked it and they said yes to it."}
                },
                "required": ["outcome"]
            })),
            silent: false,
        },
        Tool {
            name: REDO.into(),
            description: "Call this when someone asks you to redo a part of your first meeting, or \
                          the whole of it. Give `all` only when they asked to go through the whole \
                          setup again. If you are not sure which, ask them first. Then say in a few \
                          words that you will do it again."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "step": {"type": "string"}
                },
                "required": ["step"]
            })),
            silent: false,
        },
    ]
}

pub fn is_tool(name: &str) -> bool {
    matches!(name, STEP | REDO)
}

/// What `setup_step` tells the model when it reports "preferences": there
/// is nothing more to ask, and the walk says the last line.
const PREFERENCES_ANSWER: &str = "That was the last question. Answer in at most five words, \
     never with a question: there are no more questions, and I say the last line myself.";

/// The provider worker's side: put what the model reported in the mailbox
/// for the runner, and say what to tell the model. Each call's step,
/// outcome and answer go in the journal: on lamp-29e7 on 27 Oct three
/// setup_step calls left "the onboarding answered" and nothing more, so
/// what held "who you are" for 5 minutes could not be read (#3883).
pub fn run(file: &Path, call: &ToolCall) -> (Value, bool) {
    run_in(file, call, installed_order())
}

/// The installed skill's `order`, read once per worker as it starts
/// ([`crate::tools::take`]) and kept, never re-read on each redo (the
/// Reviewer-lead's P3 on #5521): Voice reads its skill once per start too.
/// ponytail: a worker started after a skill-only install reads the new file
/// while the runner keeps the order it loaded; pass the runner's order to the
/// worker if that drift matters.
pub(crate) fn installed_order() -> Option<&'static [Step]> {
    static ORDER: std::sync::OnceLock<Option<Vec<Step>>> = std::sync::OnceLock::new();
    ORDER
        .get_or_init(|| {
            skill::read_installed(Path::new(crate::skill_words::INSTALLED))
                .ok()
                // The walk Lamp leads by voice (#8871): the runner's order.
                .map(|definition| {
                    let order = if walk_v2::on() {
                        walk_v2::with_steps(&definition.order)
                    } else {
                        definition.order
                    };
                    // Led from the app: no "how you sound".
                    app_leads::walk_order(&order, app_leads::on())
                })
        })
        .as_deref()
}

/// [`run`], with the walk's `order` given (`None`: unread, the runner refuses
/// a step out of it on its own).
fn run_in(file: &Path, call: &ToolCall, order: Option<&[Step]>) -> (Value, bool) {
    let (told, answered) = answer(file, call, order);
    let said = |key: &str| call.args.get(key).and_then(Value::as_str).unwrap_or("none");
    eprintln!(
        "lamp-voice: onboarding: {} step {} outcome {}: {}",
        call.name,
        said("step"),
        said("outcome"),
        told.get("error")
            .and_then(Value::as_str)
            .map_or_else(|| "noted".to_owned(), |error| format!("refused ({error})"))
    );
    (told, answered)
}

/// One step's `redo_setup`: privacy only with `all`, and a step out of the
/// walk's order refused (#5499), so the lamp never says it will redo and then
/// says nothing (the Reviewer-lead's P3 on #5521). The order is the one read
/// as this worker started ([`installed_order`]).
/// `Ok` is the runner's mailbox line; `Err` what the model is told instead.
fn redo_one(step: Step, order: Option<&[Step]>) -> Result<Value, Value> {
    if step == Step::Privacy {
        return Err(
            json!({"error":"Privacy can't be redone on its own. Ask whether they want to go through the whole setup again."}),
        );
    }
    if order.is_some_and(|order| !order.contains(&step)) {
        return Err(
            json!({"error":"That part is not in my setup now, so nothing was redone. Tell them so, and offer to go through the whole setup again."}),
        );
    }
    Ok(json!({"redo_step": step.name()}))
}

/// No step `redo_setup` knows: the step ids in the order named, so a one-step
/// redo needs no guess (El's P3 on #5521).
fn refuse_redo(order: Option<&[Step]>) -> (Value, bool) {
    let mut error = "Nothing was redone. Ask them which step to redo, or whether to go through the whole setup again, then call this again with it.".to_owned();
    if let Some(order) = order {
        let ids: Vec<&str> = order.iter().map(|step| step.name()).collect();
        error.push_str(&format!(" The steps are: {}.", ids.join(", ")));
    }
    (json!({ "error": error }), true)
}

/// What the model is told of a redo by voice while the app leads the walk
/// (`LAMP_ONBOARDING_APP_LEADS`): the app decides, the lamp says so.
pub(crate) const APP_REDO_NOTE: &str = "Setup is redone only from the app: nothing was redone here. The lamp tells them where in the app itself, so say nothing about it.";

fn answer(file: &Path, call: &ToolCall, order: Option<&[Step]>) -> (Value, bool) {
    // The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`): a redo is
    // asked of it, never done here, whoever leads and walk or none.
    if call.name == REDO && app_leads::on() && !walk_v2::on() {
        let said = call.args.get("step").and_then(Value::as_str);
        let what = match said {
            Some(REDO_ALL) => Some(REDO_ALL.to_owned()),
            Some(said) => Some(
                Step::spoken(said)
                    .map_or_else(|| REDO_ALL.to_owned(), |step| step.name().to_owned()),
            ),
            // Unclear which: the whole setup, for the app to offer.
            None => Some(REDO_ALL.to_owned()),
        };
        if let Some(what) = what {
            let _ = post(file, &json!({ "redo_asked": what }));
        }
        return (json!({"ok": true, "note": APP_REDO_NOTE}), true);
    }
    if call.name == REDO && walk_v2::on() {
        // A model proposal cannot stand in for the person's fresh answer to
        // the local start-over confirmation. In particular, repetition is
        // never permission to reset the whole walk.
        return (
            json!({"error":"Nothing was redone. Ask whether they want to start setup over; the walk waits for their direct confirmation."}),
            true,
        );
    }
    let line = match call.name.as_str() {
        // One step, or the whole walk only when it was asked for by name:
        // on lamp-06c1 on 28 Oct "redo the touch step" reached a redo with no
        // step, which reopened every step (#3754).
        REDO => match call.args.get("step").and_then(Value::as_str) {
            Some(REDO_ALL) => json!({"redo": true}),
            // The walk Lamp leads by voice (#8871, lamp-9adf at 16443:
            // "redo the whole setup, from the start" refused twice): words
            // for the whole walk are the whole walk.
            Some(said) => match Step::spoken(said) {
                Some(step) => match redo_one(step, order) {
                    Ok(line) => line,
                    Err(error) => return (error, true),
                },
                None => return refuse_redo(order),
            },
            // With the walk Lamp leads by voice, never refused twice in a
            // row: the second ask with no step is the whole walk.
            None => return refuse_redo(order),
        },
        STEP => {
            let step = call.args.get("step").and_then(Value::as_str);
            let outcome = call.args.get("outcome").and_then(Value::as_str);
            // Every walk step is needed (#8871 phase 2, the owner): with
            // the walk Lamp leads by voice, a skip is never taken, and the
            // model says so warmly and asks once more.
            if walk_v2::on()
                && outcome.and_then(Outcome::named) == Some(Outcome::Skipped)
                && step
                    .filter(|step| !step.is_empty())
                    .map(Step::named)
                    .is_none_or(|step| step.is_some_and(|step| walk_v2::WALK.contains(&step)))
            {
                return (json!({"error": walk_v2::SKIP_REFUSED}), true);
            }
            // No step named: the step the runner leads now, which only it
            // knows (#5499). It takes it only for that step, as it may end.
            // Their name as confirmed, for the face photos (`LAMP_FACE_ANGLES`).
            let name = call
                .args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty() && name.len() <= 64);
            // With the face photos as a step, "who you are" is done only
            // with the name confirmed, for the photos to keep the face under.
            if step == Some(Step::WhoYouAre.name())
                && outcome == Some("done")
                && name.is_none()
                && face_photos_on()
            {
                return (
                    json!({"error": "Give name too: their name as they confirmed it, then call this again."}),
                    true,
                );
            }
            if step.is_none_or(str::is_empty) && outcome.and_then(Outcome::named).is_some() {
                let mut line = json!({ "outcome": outcome });
                if let Some(name) = name {
                    line["name"] = json!(name);
                }
                if post(file, &line).is_err() {
                    return (
                        json!({"error": "I could not note that just now. Go on all the same."}),
                        false,
                    );
                }
                return (
                    json!({"ok": true, "note": "I say what comes next myself. Say nothing about it, and nothing more until I do."}),
                    true,
                );
            }
            match (step.and_then(Step::named), outcome.and_then(Outcome::named)) {
                (Some(step), Some(Outcome::Skipped)) if step.says_its_skip() => {
                    if post(file, &json!({"step": step.name(), "outcome": outcome})).is_err() {
                        return (
                            json!({"error": "I could not note that just now. Go on all the same."}),
                            false,
                        );
                    }
                    return (
                        json!({"ok": true, "note": "I say that it is skipped myself. Say nothing about it, and nothing more until I do."}),
                        true,
                    );
                }
                // "Preferences"' hello is the walk's last question, and its
                // done line follows: on lamp-52e6 on 30 Oct (8811, #3769) the
                // model's answer to it went on to a question of its own.
                (Some(Step::Preferences), Some(told)) if Step::Preferences.reportable(told) => {
                    if post(file, &json!({"step": "preferences", "outcome": outcome})).is_err() {
                        return (
                            json!({"error": "I could not note that just now. Go on all the same."}),
                            false,
                        );
                    }
                    return (json!({"ok": true, "note": PREFERENCES_ANSWER}), true);
                }
                (Some(step), Some(told)) if step.reportable(told) => {
                    let mut line = json!({"step": step.name(), "outcome": outcome});
                    if let Some(name) = name.filter(|_| step == Step::WhoYouAre) {
                        line["name"] = json!(name);
                    }
                    line
                }
                (Some(Step::Privacy), Some(_)) => {
                    return (
                        json!({"error":"Privacy is completed only by the physical switch closing the microphones and reopening. You can only skip it if they ask."}),
                        true,
                    );
                }
                (Some(Step::HowYouSound), Some(_)) => {
                    return (
                        json!({"error":"How they call you is learned only from their calls heard from their seat. You can only skip it if they ask."}),
                        true,
                    );
                }
                (Some(Step::GivingWay), Some(_)) => {
                    return (
                        json!({"error":"Giving way is done only when the body feels a hand move its head and let go. You can only skip it if they ask."}),
                        true,
                    );
                }
                (Some(Step::WhereYouSit), Some(_)) => {
                    return (
                        json!({"error": "Where they sit is done when you can see them well. You can only skip it, if they ask."}),
                        true,
                    );
                }
                (Some(Step::Touch), Some(_)) => {
                    return (
                        json!({"error": "The touch is done when you feel it on your head. You can only skip it, if they ask."}),
                        true,
                    );
                }
                _ => {
                    return (
                        json!({"error": "That is not a step and an outcome I know."}),
                        true,
                    );
                }
            }
        }
        _ => return (crate::tools::unavailable(), false),
    };
    match post(file, &line) {
        Ok(()) => (json!({"ok": true}), true),
        Err(_) => (
            json!({"error": "I could not note that just now. Go on all the same."}),
            false,
        ),
    }
}

/// The face photos in "where you sit" ended (`face_angles::run`, pending
/// mode): the step done, the sitting seen before them; `kept` whether any
/// photo waits for the name.
/// The face photos stopped by the camera (`why`): "where you sit" ends
/// failed, never a silent success (the owner, 9 Dec).
pub fn photos_failed(file: &Path, why: &str) {
    let line = json!({"step": Step::WhereYouSit.name(), "outcome": "failed",
        "by": face_angles::BY_PHOTOS, "why": why});
    if let Err(error) = post(file, &line) {
        eprintln!("lamp-voice: onboarding: the face photos' fault not noted: {error}");
    }
}

pub fn photos_ended(file: &Path, kept: bool) {
    let line = json!({"step": Step::WhereYouSit.name(), "outcome": "done",
        "by": face_angles::BY_PHOTOS, "kept": kept});
    if let Err(error) = post(file, &line) {
        eprintln!("lamp-voice: onboarding: the face photos' end not noted: {error}");
    }
}

/// The walk's own reading of a line, for its fixed "who you are" answers
/// ([`who_words`]): a yes and a no, in the owner's language or English.
pub(crate) fn yes_and_no(language: Option<crate::language::Language>, text: &str) -> (bool, bool) {
    let read = reading(language, text);
    (
        read.agrees || crate::known_faces::plain_agreement(text),
        read.refuses,
    )
}

/// "Who you are" ended `later` by the walk's own answers: no name came in
/// [`who_words::MOST_TRIES`] lines ([`who_words`]).
pub fn name_not_given(file: &Path) {
    let line = json!({"step": Step::WhoYouAre.name(), "outcome": "later", "by": "read_back"});
    if let Err(error) = post(file, &line) {
        eprintln!("lamp-voice: onboarding: no name given, not noted: {error}");
    }
}

/// The name "who you are" confirmed by the person's plain yes to it said
/// back (the second route's `yes_save` with `LAMP_FACE_ANGLES`): the step
/// done with it, the photos keeping the face under it next.
pub fn name_confirmed(file: &Path, name: &str) {
    let line = json!({"step": Step::WhoYouAre.name(), "outcome": "done", "by": "read_back",
        "name": name});
    if let Err(error) = post(file, &line) {
        eprintln!("lamp-voice: onboarding: a name confirmed, not noted: {error}");
    }
}

/// A face `remember_my_face` saved (#3740): "who you are" is done, as the
/// model's own `setup_step` would say. The runner takes it only while it
/// leads that step, so a face saved at any other time changes nothing. On
/// a tester's 7071 lamp on 27 Oct the chat saved the face twice and the
/// step was never recorded.
pub fn face_saved(file: &Path, name: Option<&str>) {
    let line = json!({"step": Step::WhoYouAre.name(), "outcome": "done",
        "by": crate::known_faces::REMEMBER, "name": name});
    if let Err(error) = post(file, &line) {
        eprintln!("lamp-voice: onboarding: a face saved, not noted for \"who you are\": {error}");
    }
}

/// The owner the onboarding file at `file` keeps ([`Progress::owner`]), as
/// the walk last committed it; none without the file or the field.
pub fn owner_of(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    serde_json::from_slice::<Progress>(&bytes).ok()?.owner
}

/// Whether a face saved now is saved at onboarding: the onboarding file at
/// `file` is there and its walk has not yet ended "who you are", which has
/// no outcome at all, so this save ends it. Read before [`face_saved`]
/// posts: the runner commits the step some seconds later. Any outcome,
/// `done`, `skipped`, `failed`, `later` or `not_available`, means the walk
/// is past it, and the file stays after the walk: a face saved then, by
/// anyone, is not (the Reviewer-lead's P3 on #4530). No file, or one that
/// can't be read, is not either: nothing is kept on a guess.
pub fn who_you_are_open(file: &Path) -> bool {
    let Ok(bytes) = std::fs::read(file) else {
        return false;
    };
    let Ok(progress) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    progress["steps"].is_object() && progress["steps"].get(Step::WhoYouAre.name()).is_none()
}

/// Whether the walk leads "who you are" now, as its file at `file` shows:
/// the first step of `order` with no outcome, as the runner picks it
/// ([`Onboarding::next_step`]). Narrower than [`who_you_are_open`], which is
/// true through "where you sit" too (a reviewer's P3 on #5695). An order not
/// read, no file or an unreadable one: no.
pub(crate) fn who_you_are_asked(file: &Path, order: Option<&[Step]>) -> bool {
    let Some(order) = order else {
        return false;
    };
    let Ok(bytes) = std::fs::read(file) else {
        return false;
    };
    let Ok(progress) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let Some(steps) = progress["steps"].as_object() else {
        return false;
    };
    order.iter().find(|step| !steps.contains_key(step.name())) == Some(&Step::WhoYouAre)
}

/// A setup face save refused for the read-back (`known_faces::SAY_IT_BACK`),
/// which the voice holds for the yes to it (#5415): "who you are" stays
/// open for it up to [`FACE_SAVE_HELD_US`], so the yes still saves at
/// setup. The runner takes it only while it leads that step.
pub fn face_save_held(file: &Path) {
    if let Err(error) = post(file, &json!({"face_save_held": true})) {
        eprintln!("lamp-voice: onboarding: a face save held, not noted: {error}");
    }
}

/// The setup face save held for the read-back's yes ([`face_save_held`])
/// let go before its yes (a correction, another name, the hold run out):
/// "who you are" is no longer kept open for it.
pub fn face_save_let_go(file: &Path) {
    if let Err(error) = post(file, &json!({"face_save_held": false})) {
        eprintln!("lamp-voice: onboarding: a held face save let go, not noted: {error}");
    }
}

/// The onboarding file the voice's own settings name, when the walk is
/// switched on (as `tools` passes it to its runner).
pub(crate) fn file_from_environment() -> Option<PathBuf> {
    switched_on(
        std::env::var(ENVIRONMENT).ok().as_deref(),
        std::env::var(FILE_ENVIRONMENT).ok().as_deref(),
    )
}

/// A face `forget_my_face` forgot: a face saved before "who you are" was
/// asked no longer ends it (#3640).
pub fn face_forgotten(file: &Path) {
    if let Err(error) = post(file, &json!({"face_forgotten": true})) {
        eprintln!("lamp-voice: onboarding: a face forgotten, not noted: {error}");
    }
}

/// The owner `owner` the eyes no longer know (`known_faces::refresh_owner`):
/// as [`face_forgotten`], but let go when the walk keeps another owner by
/// then, as after [`owner_renamed`] posted before it and not yet committed
/// when the refresh read the file.
pub fn owner_gone(file: &Path, owner: &str) {
    if let Err(error) = post(file, &json!({"face_forgotten": true, "owner": owner})) {
        eprintln!("lamp-voice: onboarding: a face forgotten, not noted: {error}");
    }
}

/// The owner's face renamed by the person, from name `from` to name `to`
/// (`known_faces::OwnerRename`): the walk moves the owner to `to` only
/// while it is still `from`, so the lamp keeps knowing them (a tester's
/// lamp on 3 Nov: a face saved at setup under a misheard name, renamed,
/// then dropped as forgotten). The rest of the file is kept as it is.
pub fn owner_renamed(file: &Path, from: &str, to: &str) {
    if walk_v2::on() {
        return;
    }
    if let Err(error) = post(file, &json!({"owner_renamed": {"from": from, "to": to}})) {
        eprintln!("lamp-voice: onboarding: the owner's face renamed, not noted: {error}");
    }
}

/// The owner's face, kept by the eyes under the name `name`, linked to the
/// name typed at setup by the owner's own words (`owner_link::taken`,
/// #7501): the walk keeps `name` as the owner only while it keeps none, so
/// it is set once and never over one. The rest of the file is kept as it is.
pub fn owner_linked(file: &Path, name: &str) {
    if walk_v2::on() {
        return;
    }
    if let Err(error) = post(file, &json!({"owner_linked": name})) {
        eprintln!("lamp-voice: onboarding: the owner's face linked, not noted: {error}");
    }
}

/// Whether two names are the same owner, as the eyes match a name (any
/// case, `known_faces::among`).
fn same_owner(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// One line for the runner, appended to the mailbox, at most 16 KiB in all.
fn post(file: &Path, line: &Value) -> io::Result<()> {
    let v2 = walk_v2::on();
    let _guard = v2.then(|| reconcile::mailbox_guard(file)).transpose()?;
    if v2
        && let Some(value) = line.get("required_face_forgotten")
        && !serde_json::from_value::<forget::Effect>(value.clone())
            .is_ok_and(|effect| effect.producer_current(file))
    {
        return Ok(());
    }
    post_locked(file, line, v2)
}

/// Caller owns the v2 mailbox lock and has performed its final ticket check.
fn post_locked(file: &Path, line: &Value, v2: bool) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .mode(if v2 { 0o600 } else { 0o666 })
        .append(true)
        .create(true)
        .open(mailbox_of(file))
        .and_then(|mut mailbox| {
            let line = format!("{line}\n");
            if mailbox.metadata()?.len().saturating_add(line.len() as u64) > 16 * 1024 {
                return Err(io::Error::other("onboarding mailbox is full"));
            }
            mailbox.write_all(line.as_bytes())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;
    const NEAR_MIDDLE: Framing = Framing {
        size: 0.2,
        x: 0.05,
        y: -0.1,
    };

    /// lamp-voice's `Outcome`, `Kept` and `Progress` as they were before
    /// `later` (origin/lamp-voice ab8713b73b), field for field: the reader a
    /// lamp put back by the updater (#2810) has.
    mod before_later {
        use super::super::{BootId, Framing};
        use serde::Deserialize;
        use std::collections::BTreeMap;

        #[derive(Debug, PartialEq, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Outcome {
            Done,
            Skipped,
            Failed,
            NotAvailable,
        }

        #[derive(Debug, Deserialize)]
        pub struct Kept {
            pub outcome: Outcome,
            pub at_unix_s: u64,
            #[serde(default)]
            pub framing: Option<Framing>,
            #[serde(default)]
            pub offered_at_unix_s: Option<u64>,
        }

        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        pub struct Progress {
            pub steps: BTreeMap<String, Kept>,
            #[serde(default)]
            pub privacy_done_attempt: Option<BootId>,
            #[serde(default)]
            pub privacy_invitation_tries: u8,
            #[serde(default)]
            pub privacy_discard_pending: bool,
            #[serde(default)]
            pub near_call_prompts: u8,
            #[serde(default)]
            pub near_call_tries: Vec<lamp_near_call::Try>,
            #[serde(default)]
            pub sentence_prompts: u8,
            #[serde(default)]
            pub giving_way_tries: u8,
        }
    }

    fn kept(outcome: Outcome, offered_at_unix_s: Option<u64>, later_offers: u8) -> Kept {
        Kept {
            outcome,
            at_unix_s: 1_700,
            framing: None,
            offered_at_unix_s,
            later_offers,
            ended_at_unix_ms: None,
        }
    }

    /// The reviewer's P2 (the update path): a file this build writes with
    /// `later` steps is read by a build from before `later`, each as the
    /// outcome that build gave it (privacy `skipped`, the rest `failed`), so
    /// a lamp put back goes on with onboarding; and it reads back here as
    /// it was, `later`, count and date with it.
    #[test]
    fn a_file_with_later_steps_is_read_by_a_build_from_before_later() {
        let mut progress = Progress::default();
        for step in [
            Step::WhoYouAre,
            Step::HowYouSound,
            Step::Touch,
            Step::GivingWay,
            Step::Preferences,
        ] {
            progress
                .steps
                .insert(step.name().into(), kept(Outcome::Later, None, 0));
        }
        progress
            .steps
            .insert("privacy".into(), kept(Outcome::Later, Some(1_800), 1));
        progress.steps.insert(
            "where_you_sit".into(),
            Kept {
                framing: Some(NEAR_MIDDLE),
                ..kept(Outcome::Done, None, 0)
            },
        );
        progress.steps.insert(
            "room_sounds".into(),
            kept(Outcome::NotAvailable, Some(1_900), 0),
        );
        progress.tried = vec!["face_expressions".into()];
        let written = serde_json::to_vec(&progress).unwrap();
        let text = String::from_utf8(written.clone()).unwrap();
        assert!(
            !text.contains("\"later\"") || text.contains("\"later\":true"),
            "{text}"
        );
        assert!(!text.contains("\"outcome\":\"later\""), "{text}");
        let old: before_later::Progress = serde_json::from_slice(&written).unwrap();
        use before_later::Outcome as Old;
        let outcome = |name: &str| &old.steps[name].outcome;
        for name in [
            "who_you_are",
            "how_you_sound",
            "touch",
            "giving_way",
            "preferences",
        ] {
            assert_eq!(outcome(name), &Old::Failed, "{name}");
        }
        assert_eq!(outcome("privacy"), &Old::Skipped);
        assert_eq!(outcome("where_you_sit"), &Old::Done);
        assert_eq!(old.steps["where_you_sit"].framing, Some(NEAR_MIDDLE));
        assert_eq!(outcome("room_sounds"), &Old::NotAvailable);
        assert_eq!(old.steps["room_sounds"].offered_at_unix_s, Some(1_900));
        assert_eq!(old.steps["privacy"].at_unix_s, 1_700);
        // Read back here, it is as it was written.
        let back: Progress = serde_json::from_slice(&written).unwrap();
        assert_eq!(back, progress);
        assert!(back.check().is_ok());
    }

    /// A file a build from before `later` wrote still loads here, each
    /// outcome as it was, none read as `later`, and with no count.
    #[test]
    fn a_file_from_before_later_still_loads() {
        let today = r#"{"steps":{
            "who_you_are":{"outcome":"done","at_unix_s":10},
            "touch":{"outcome":"failed","at_unix_s":11},
            "privacy":{"outcome":"skipped","at_unix_s":12},
            "room_sounds":{"outcome":"not_available","at_unix_s":13,"offered_at_unix_s":14},
            "where_you_sit":{"outcome":"done","at_unix_s":15,"framing":{"size":0.2,"x":0.05,"y":-0.1}}
            },"privacy_invitation_tries":2,"privacy_discard_pending":false}"#;
        let read: Progress = serde_json::from_str(today).unwrap();
        assert!(read.check().is_ok());
        let outcome = |name: &str| read.steps[name].outcome;
        assert_eq!(outcome("who_you_are"), Outcome::Done);
        assert_eq!(outcome("touch"), Outcome::Failed);
        assert_eq!(outcome("privacy"), Outcome::Skipped);
        assert_eq!(outcome("room_sounds"), Outcome::NotAvailable);
        assert_eq!(read.steps["room_sounds"].offered_at_unix_s, Some(14));
        assert_eq!(read.steps["where_you_sit"].framing, Some(NEAR_MIDDLE));
        assert!(read.steps.values().all(|kept| kept.later_offers == 0));
        assert!(read.tried.is_empty());
        // `later: true` beside an outcome a `later` step is never written as
        // is that outcome still.
        let odd = r#"{"steps":{"where_you_sit":{"outcome":"done","at_unix_s":1,"later":true}}}"#;
        let read: Progress = serde_json::from_str(odd).unwrap();
        assert_eq!(read.steps["where_you_sit"].outcome, Outcome::Done);
    }

    /// A file as the 7071 image (`aa9ec9e27a`, 26 Oct) keeps it, the build
    /// the first customer lamps left on: every field it writes, each try's
    /// score a bare number, and no `owner`, `later` or `tried`. Their first
    /// update jumps straight to this build, so it loads, and a walk it
    /// finished stays finished (#3689).
    #[test]
    fn a_file_the_7071_image_kept_loads_and_its_walk_stays_finished() {
        let on_disk = r#"{"steps":{
            "where_you_sit":{"outcome":"done","at_unix_s":1761450000,"framing":{"size":0.2,"x":0.05,"y":-0.1}},
            "who_you_are":{"outcome":"done","at_unix_s":1761450010},
            "how_you_sound":{"outcome":"done","at_unix_s":1761450020},
            "touch":{"outcome":"failed","at_unix_s":1761450030},
            "privacy":{"outcome":"done","at_unix_s":1761450040},
            "giving_way":{"outcome":"done","at_unix_s":1761450050},
            "room_sounds":{"outcome":"not_available","at_unix_s":1761450060,"offered_at_unix_s":1761450070},
            "face_expressions":{"outcome":"skipped","at_unix_s":1761450080},
            "preferences":{"outcome":"done","at_unix_s":1761450090}
            },
            "privacy_done_attempt":[7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7],
            "privacy_invitation_tries":1,"privacy_discard_pending":false,
            "near_call_prompts":3,
            "near_call_tries":[{"rise_db":22.4,"score":0.98},{"rise_db":25.0,"score":0.97},{"rise_db":23.1,"score":1.0}],
            "sentence_prompts":1,"giving_way_tries":1}"#;
        let read: Progress = serde_json::from_str(on_disk).unwrap();
        assert!(read.check().is_ok());
        assert_eq!(read.steps.len(), Step::IDS.len());
        assert_eq!(read.privacy_done_attempt, BootId::new([7; 16]).ok());
        assert!(
            read.near_call_tries
                .iter()
                .all(|done| done.heard_surely() && done.heard_by == lamp_near_call::HeardBy::Name)
        );
        assert_eq!(read.owner, None);
        assert!(read.steps.values().all(|kept| kept.later_offers == 0));
        assert!(read.tried.is_empty());
        // The updated voice's first start: nothing asked, nothing moved, and
        // every step's outcome as the old voice left it.
        let file = file("from-7071");
        std::fs::write(&file, on_disk).unwrap();
        let mut room = Room {
            walk: Onboarding::at(file),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        assert_eq!(room.wait(30 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.walk.take_gesture(), None);
        assert_eq!(room.walk.kept().steps, read.steps);
    }

    fn file(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "onboarding-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory.join("onboarding.json")
    }

    fn report(walk: &Onboarding, step: &str, outcome: &str) {
        let call = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": step, "outcome": outcome}),
        };
        let (answer, ok) = run(&walk.file, &call);
        assert!(ok && answer["ok"] == json!(true), "{answer}");
    }

    /// A room at rest: the lamp's own notes are the only thing said, and
    /// each is taken as said the moment it is begun.
    /// A walk with the step words off: these tests pin the steps' own
    /// lines (#4080).
    fn uncounted(mut walk: Onboarding) -> Onboarding {
        walk.counted = false;
        walk
    }

    struct Room {
        walk: Onboarding,
        at: u64,
        said: u64,
        still: bool,
        body_on_bus: bool,
    }

    impl Room {
        fn new(name: &str) -> Self {
            let mut walk = Onboarding::at(file(name));
            // These tests pin the steps' own lines; the counter (#4080) has
            // its own.
            walk.counted = false;
            Self {
                walk,
                at: 0,
                said: 0,
                still: true,
                body_on_bus: false,
            }
        }

        /// Ticks every quarter second for `for_us`, returning the notes begun.
        /// A room with [`NUDGE_ENVIRONMENT`] on.
        fn nudged(name: &str) -> Self {
            let mut room = Self::new(name);
            room.walk.nudge = true;
            room
        }

        fn wait(&mut self, for_us: u64, face: Option<Framing>) -> Vec<String> {
            self.wait_played(for_us, face, Delivery::Whole)
        }

        /// As [`Self::wait`], each note's turn played as `delivery` says.
        fn wait_played(
            &mut self,
            for_us: u64,
            face: Option<Framing>,
            delivery: Delivery,
        ) -> Vec<String> {
            let mut notes = Vec::new();
            let until = self.at + for_us;
            while self.at < until {
                self.walk.drain_storage_for_test(self.at);
                if let Some(note) =
                    self.walk
                        .tick(self.at, self.at - self.said, true, false, face, self.still)
                {
                    let (boot, turn) = (BootId::new([3; 16]).unwrap(), self.at + 1);
                    if self.walk.bind_opener(boot, turn) {
                        self.walk.invitation_finished(boot, turn, delivery, self.at);
                    }
                    notes.push(note);
                    self.said = self.at;
                }
                self.walk.drain_storage_for_test(self.at);
                self.at += S / 4;
            }
            notes
        }

        /// As [`Self::wait`], the face jumping between `a` and `b` every
        /// half second.
        fn jumping(&mut self, for_us: u64, a: Framing, b: Framing) -> Vec<String> {
            let until = self.at + for_us;
            let mut notes = Vec::new();
            while self.at < until {
                let face = if (self.at / (S / 2)).is_multiple_of(2) {
                    a
                } else {
                    b
                };
                notes.extend(self.wait(S / 2, Some(face)));
            }
            notes
        }

        fn outcome(&self, step: Step) -> Option<Outcome> {
            self.walk
                .kept()
                .steps
                .get(step.name())
                .map(|kept| kept.outcome)
        }
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn installed_order_words_and_nudge_drive_the_existing_runner() {
        let shipped = include_str!("../../../skills/onboarding/skill.toml");
        let changed = shipped
            .replacen(
                "order = [\"where_you_sit\", \"who_you_are\"",
                "order = [\"who_you_are\", \"where_you_sit\", \"privacy\"",
                1,
            )
            .replacen(
                "Ask them, in a few words, what you should call them.",
                "Ask for their preferred name.",
                1,
            )
            .replace("after_answers = 1", "after_answers = 3")
            .replace(
                "Otherwise call setup_step with step",
                "Otherwise promptly call setup_step with step",
            );
        let definition = Arc::new(skill::parse(&changed).unwrap());
        let mut room = Room::nudged("installed-order");
        room.walk.definition = definition.clone();
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            [definition.note(Step::WhoYouAre, false)]
        );
        room.walk.heard_line("one");
        room.walk.heard_line("two");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        room.walk.heard_line("three");
        assert_eq!(
            room.wait(S, Some(NEAR_MIDDLE)),
            [definition.nudge(Step::WhoYouAre).unwrap().0]
        );
        // A file's order cannot give model reports physical authority.
        assert!(!Step::Privacy.reportable(Outcome::Done));
        assert!(!Step::GivingWay.reportable(Outcome::Done));
        room.walk.set_privacy_context(
            privacy::Epoch {
                device_boot: "test-boot".into(),
                clock_id: "test-clock".into(),
            },
            true,
            None,
            Some("beside the base"),
        );
        assert_eq!(room.walk.next_step(), Some(Step::Privacy));
    }

    #[test]
    fn installed_reoffer_words_and_interval_drive_the_existing_runner() {
        let mut room = Room::new("installed-reoffer");
        let mut definition = (*skill::fixture()).clone();
        definition.reoffer_after_s = 10;
        definition
            .steps
            .get_mut(&Step::Preferences)
            .unwrap()
            .reoffer = "(Offer the preferences once more.)".into();
        room.walk.definition = Arc::new(definition.checked().unwrap());
        let now = unix_ms() / 1_000;
        for step in room.walk.definition.order.iter().copied() {
            room.walk.desired.steps.insert(
                step.name().into(),
                Kept {
                    outcome: if step == Step::Preferences {
                        Outcome::NotAvailable
                    } else {
                        Outcome::Skipped
                    },
                    at_unix_s: now,
                    framing: None,
                    offered_at_unix_s: Some(now),
                    later_offers: 0,
                    ended_at_unix_ms: None,
                },
            );
        }
        assert_eq!(room.walk.next_step(), None);
        room.walk
            .desired
            .steps
            .get_mut(Step::Preferences.name())
            .unwrap()
            .offered_at_unix_s = Some(now - 11);
        assert_eq!(room.walk.next_step(), Some(Step::Preferences));
        room.walk.save();
        room.walk.drain_storage_for_test(0);
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            ["(Offer the preferences once more.)"]
        );
    }

    /// A day-later re-offer of a `not_available` "where you sit" opens with
    /// its lead-in, as touch's re-offer does (jarvis's P3 on #4095); within
    /// a walk its asks stay the short line. A file without the line, as an
    /// older updater writes, says the short line there too.
    #[test]
    fn a_later_visit_offers_where_you_sit_again_with_its_lead_in() {
        for (name, lead_in, said) in [
            ("sit-visit", true, SIT_VISIT_OFFER),
            ("sit-visit-old", false, SIT_OFFER),
        ] {
            let mut room = Room::new(name);
            let mut definition = (*skill::fixture()).clone();
            if !lead_in {
                definition
                    .steps
                    .get_mut(&Step::WhereYouSit)
                    .unwrap()
                    .later_reoffer = None;
            }
            room.walk.definition = Arc::new(definition.checked().unwrap());
            let now = unix_ms() / 1_000;
            for step in room.walk.definition.order.iter().copied() {
                let sit = step == Step::WhereYouSit;
                room.walk.desired.steps.insert(
                    step.name().into(),
                    Kept {
                        outcome: if sit {
                            Outcome::NotAvailable
                        } else {
                            Outcome::Skipped
                        },
                        at_unix_s: now,
                        framing: None,
                        offered_at_unix_s: Some(if sit { now - 86_400 } else { now }),
                        later_offers: 0,
                        ended_at_unix_ms: None,
                    },
                );
            }
            assert_eq!(room.walk.next_step(), Some(Step::WhereYouSit), "{name}");
            room.walk.save();
            room.walk.drain_storage_for_test(0);
            assert_eq!(room.wait(4 * S, Some(SIDE)), [said], "{name}");
        }
    }

    const LEFT: Framing = Framing {
        size: 0.2,
        x: -0.7,
        y: -0.1,
    };
    const SIDE: Framing = Framing {
        size: 0.2,
        x: 0.7,
        y: -0.1,
    };

    #[test]
    fn the_switch_is_on_only_with_on_and_an_absolute_file() {
        assert_eq!(switched_on(None, Some("/a")), None);
        assert_eq!(switched_on(Some("off"), Some("/a")), None);
        assert_eq!(switched_on(Some("on"), None), None);
        assert_eq!(switched_on(Some("on"), Some("a")), None);
        assert_eq!(switched_on(Some("on"), Some("/")), None);
        assert_eq!(
            switched_on(Some("on"), Some("/a")),
            Some(PathBuf::from("/a"))
        );
    }

    #[test]
    fn the_steps_are_walked_in_order_and_kept() {
        let mut room = Room::new("order");
        // Nobody there: nothing begins.
        assert_eq!(room.wait(10 * S, None), NONE);
        // Someone far off: asked to sit, then asked to come closer.
        let far = Framing {
            size: 0.08,
            x: 0.0,
            y: 0.0,
        };
        assert_eq!(room.wait(9 * S, Some(far)), [SIT_NOTE, SIT_CLOSER]);
        // Steady for three seconds after the guide: done, said, kept.
        assert_eq!(room.wait(3 * S + S / 2, Some(NEAR_MIDDLE)), [SIT_DONE]);
        let sat = &room.walk.kept().steps["where_you_sit"];
        assert_eq!(sat.outcome, Outcome::Done);
        assert_eq!(sat.framing, Some(NEAR_MIDDLE));
        // Who you are ends when the model says so; the placeholders are
        // passed over unspoken; then the preferences.
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        for step in [
            Step::HowYouSound,
            Step::Touch,
            Step::Privacy,
            Step::GivingWay,
        ] {
            assert_eq!(room.outcome(step), Some(Outcome::NotAvailable));
        }
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(120 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
        // Kept across a restart: nothing is asked again.
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        assert_eq!(again.walk.kept(), room.walk.kept());
        assert_eq!(again.wait(30 * S, Some(NEAR_MIDDLE)), NONE);
    }

    /// #3747 (the lead on #1711): the walk is under way from its start to
    /// its end, waiting for its first ask and the gaps between steps too,
    /// not only while a step is led; over once every step has ended; under
    /// way again when it is redone.
    #[test]
    fn the_walk_is_under_way_from_its_start_to_its_end_gaps_and_all() {
        let mut room = Room::new("under-way");
        // Nobody there yet: nothing asked, and the walk is waiting to begin.
        assert_eq!(room.wait(2 * S, None), NONE);
        assert!(!room.walk.leading());
        assert_eq!(room.walk.under_way(), Some(true));
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(room.walk.leading());
        assert_eq!(room.walk.under_way(), Some(true));
        // Where you sit is led by talk: no invitation is pending, but
        // `onboarding/pending` still says the walk is under way (#4367).
        let pending = room.walk.pending();
        assert!(pending.invitations.is_empty());
        assert!(pending.walk, "a step with no invitation is still the walk");
        report(&room.walk, "where_you_sit", "skipped");
        // Between two steps: the first ended (its skip said, #3769), the
        // next not yet asked.
        assert_eq!(room.wait(S, None), [WHERE_YOU_SIT_SKIPPED]);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Skipped));
        assert!(!room.walk.leading());
        assert_eq!(room.walk.under_way(), Some(true), "between steps");
        assert!(room.walk.pending().walk, "between steps");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [PREFERENCES_NOTE]);
        assert_eq!(room.walk.under_way(), Some(true));
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE);
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        assert_eq!(room.walk.under_way(), Some(false), "every step ended");
        assert!(!room.walk.pending().walk, "every step ended");
        // Kept across a restart: still over. Before a walk has read its
        // progress, it doesn't say.
        let again = Onboarding::at(room.walk.file.clone());
        assert_eq!(again.under_way(), Some(false));
        let unread = Onboarding::with_storage(room.walk.file.clone(), again.storage.clone());
        assert_eq!(unread.under_way(), None);
        assert!(
            unread.pending().walk,
            "unread progress waits, the cautious way"
        );
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&room.walk.file, &redo).1);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert_eq!(room.walk.under_way(), Some(true), "redone");
        assert!(room.walk.pending().walk, "redone");
    }

    #[test]
    fn a_step_is_skipped_and_the_walk_redone() {
        let mut room = Room::new("skip");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        assert_eq!(
            room.wait(4 * S, Some(SIDE)),
            [WHERE_YOU_SIT_SKIPPED, WHO_NOTE]
        );
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Skipped));
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE);
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        // "Lamp, let's redo the setup."
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&room.walk.file, &redo).1);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(room.walk.kept().steps.is_empty());
        // A report the runner does not know is refused.
        let wrong = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "dance", "outcome": "done"}),
        };
        assert!(run(&room.walk.file, &wrong).0.get("error").is_some());
    }

    #[test]
    fn a_redo_of_one_step_reopens_only_that_step() {
        let mut room = Room::new("redo-one");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        assert_eq!(
            room.wait(4 * S, Some(SIDE)),
            [WHERE_YOU_SIT_SKIPPED, WHO_NOTE]
        );
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE);
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        // "Lamp, can we redo the who-you-are step?"
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "who_you_are"}),
        };
        assert!(run(&room.walk.file, &redo).1);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), None, "reopened");
        assert_eq!(
            room.outcome(Step::WhereYouSit),
            Some(Outcome::Skipped),
            "the other steps keep what they ended with"
        );
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Skipped));
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len() - 1);
    }

    #[test]
    fn a_redo_naming_no_step_or_privacy_alone_reopens_nothing() {
        let mut room = Room::new("redo-none");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        assert_eq!(
            room.wait(4 * S, Some(SIDE)),
            [WHERE_YOU_SIT_SKIPPED, WHO_NOTE]
        );
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE);
        let before = room.walk.kept().clone();
        // lamp-06c1, 28 Oct: "redo the touch step" reached a redo with no
        // step, and every step but privacy was reopened.
        for args in [
            json!({}),
            json!({"step": "dance step"}),
            json!({"step": "privacy"}),
        ] {
            let redo = ToolCall {
                id: "c".into(),
                name: REDO.into(),
                args,
            };
            let (told, answered) = run(&room.walk.file, &redo);
            assert!(answered);
            assert!(told.get("error").is_some(), "{told}");
        }
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE);
        assert_eq!(*room.walk.kept(), before, "nothing reopened");
    }

    /// The four steps of the walk, as `skill.toml`'s `order` has them.
    const WALK: [Step; 4] = [
        Step::WhereYouSit,
        Step::WhoYouAre,
        Step::Touch,
        Step::HowYouSound,
    ];

    /// What one `redo_setup` with `step` told the model, and what it put in
    /// the runner's mailbox.
    fn redo_named(name: &str, step: &str) -> (Value, String) {
        let walk = file(name);
        let call = ToolCall {
            id: "r".into(),
            name: REDO.into(),
            args: json!({ "step": step }),
        };
        let (told, answered) = run_in(&walk, &call, Some(&WALK));
        assert!(answered, "{step}");
        (
            told,
            std::fs::read_to_string(mailbox_of(&walk)).unwrap_or_default(),
        )
    }

    fn assert_redoes(name: &str, said: &[&str], id: &str) {
        for step in said {
            let (told, mailbox) = redo_named(name, step);
            assert_eq!(told, json!({"ok": true}), "{step}: {told}");
            assert_eq!(
                mailbox.trim(),
                json!({ "redo_step": id }).to_string(),
                "{step}"
            );
        }
    }

    /// lamp-06c1, 18 Nov ~12:20-12:55 (stable 14072/14100): the model gave
    /// `redo_setup` "where", "sitting" and "where you sit", each refused, and
    /// only `where_you_sit` redid the step; the owner said it again and again.
    #[test]
    fn a_redo_takes_where_you_sit_by_its_spoken_names() {
        assert_redoes(
            "redo-sit-names",
            &[
                "where",
                "sitting",
                "where you sit",
                "Where You Sit",
                " the where-you-sit step ",
                "sit",
                "seat",
                "where i sit",
            ],
            "where_you_sit",
        );
    }

    /// The same lamp, the same hour: "who you are" four times, each refused.
    #[test]
    fn a_redo_takes_who_you_are_by_its_spoken_names() {
        assert_redoes(
            "redo-who-names",
            &[
                "who you are",
                "the who you are step",
                "who",
                "name",
                "my name",
                "who i am",
            ],
            "who_you_are",
        );
    }

    #[test]
    fn a_redo_takes_touch_by_its_spoken_names() {
        assert_redoes(
            "redo-touch-names",
            &["pet", "head", "Touch", "the touch step"],
            "touch",
        );
    }

    #[test]
    fn a_redo_takes_how_you_sound_by_its_spoken_names() {
        assert_redoes(
            "redo-sound-names",
            &[
                "voice",
                "sound",
                "how i sound",
                "how you sound",
                "how-you-sound",
            ],
            "how_you_sound",
        );
    }

    /// A whole redo stays explicit: only `all` exactly, as before.
    #[test]
    fn a_whole_redo_still_needs_all_exactly() {
        let (told, mailbox) = redo_named("redo-all-exact", "all");
        assert_eq!(told, json!({"ok": true}), "{told}");
        assert_eq!(mailbox.trim(), json!({"redo": true}).to_string());
        for step in [
            "All",
            " all ",
            "the all step",
            "everything",
            "the whole setup",
        ] {
            let (told, mailbox) = redo_named("redo-all-loose", step);
            assert!(told["error"].is_string(), "{step}: {told}");
            assert!(mailbox.is_empty(), "{step}: {mailbox}");
        }
    }

    /// A name that is no step's still reopens nothing and is told the ids.
    #[test]
    fn a_redo_of_an_unknown_name_is_still_refused() {
        for step in ["dance", "the lights step", "", "where you are"] {
            let (told, mailbox) = redo_named("redo-unknown-name", step);
            assert!(
                told["error"].as_str().is_some_and(|error| error
                    .starts_with("Nothing was redone.")
                    && error.ends_with(
                        "The steps are: where_you_sit, who_you_are, touch, how_you_sound."
                    )),
                "{step}: {told}"
            );
            assert!(mailbox.is_empty(), "{step}: {mailbox}");
        }
    }

    /// Ticks every quarter second for `for_us` with what the body says on
    /// each, judged as the coordinator judges it.
    fn felt(
        room: &mut Room,
        for_us: u64,
        joints: impl Fn() -> Heard<lamp_msgs::JointState>,
        hand: impl Fn() -> Heard<lamp_msgs::Hand>,
    ) {
        let until = room.at + for_us;
        while room.at < until {
            room.walk.drain_storage_for_test(room.at);
            let still = room.walk.judge(joints(), hand(), room.body_on_bus, room.at);
            if room
                .walk
                .tick(
                    room.at,
                    room.at - room.said,
                    true,
                    false,
                    Some(NEAR_MIDDLE),
                    still,
                )
                .is_some()
            {
                room.said = room.at;
            }
            room.walk.drain_storage_for_test(room.at);
            room.at += S / 4;
        }
    }

    fn body(velocity: f64) -> lamp_msgs::JointState {
        lamp_msgs::JointState {
            name: HEAD.map(String::from).to_vec(),
            position: vec![0.1, 0.2, 0.3],
            velocity: vec![velocity, 0.0, 0.0],
            effort: vec![],
            commanded: vec![0.1, 0.2, 0.3],
        }
    }

    const RELEASED: lamp_msgs::Hand = lamp_msgs::Hand {
        pushed: false,
        since_us: 0,
    };

    #[test]
    fn where_you_sit_holds_only_on_fresh_evidence_from_the_body() {
        // The head last seen moving, then silence: never done.
        let mut room = Room::new("moving-silent");
        felt(
            &mut room,
            S,
            || Heard::Fresh(body(1.0)),
            || Heard::Fresh(RELEASED),
        );
        felt(
            &mut room,
            20 * S,
            || Heard::Never,
            || Heard::Fresh(RELEASED),
        );
        felt(
            &mut room,
            20 * S,
            || Heard::Stale,
            || Heard::Fresh(RELEASED),
        );
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A hand last felt on the lamp, then silence: never done.
        let mut room = Room::new("pushed-silent");
        let pushed = || {
            Heard::Fresh(lamp_msgs::Hand {
                pushed: true,
                since_us: 5,
            })
        };
        felt(&mut room, S, || Heard::Fresh(body(0.0)), pushed);
        felt(
            &mut room,
            20 * S,
            || Heard::Fresh(body(0.0)),
            || Heard::Never,
        );
        felt(
            &mut room,
            20 * S,
            || Heard::Fresh(body(0.0)),
            || Heard::Stale,
        );
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // Fresh, still and released throughout: done.
        felt(
            &mut room,
            4 * S,
            || Heard::Fresh(body(0.0)),
            || Heard::Fresh(RELEASED),
        );
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
        // A body that has never said either: no gate.
        let mut bare = Room::new("no-body");
        felt(&mut bare, 8 * S, || Heard::Never, || Heard::Never);
        assert_eq!(bare.outcome(Step::WhereYouSit), Some(Outcome::Done));
        // A topic present on the bus but stale is a body that has spoken.
        let mut stale = Room::new("stale-first");
        felt(&mut stale, 20 * S, || Heard::Stale, || Heard::Never);
        assert_eq!(stale.outcome(Step::WhereYouSit), None);
    }

    /// A walk to its end with every step skipped but the first.
    fn walked(name: &str) -> Room {
        let mut room = Room::new(name);
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.walk.take_gesture(), None);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.walk.take_gesture(), None);
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.walk.take_gesture(), None);
        room
    }

    #[test]
    fn completed_setup_steps_do_not_move_the_body() {
        let mut room = walked("gesture");
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        assert_eq!(room.walk.take_gesture(), None);
    }

    #[test]
    fn a_step_that_was_not_available_is_offered_once_a_day_when_it_is() {
        // Every placeholder now has its own measure; preferences stands in
        // for a step a first voice lacked and a later one has.
        let without = |step: Step| step != Step::Preferences && Step::available(step);
        let mut room = Room::new("offer");
        room.walk.available = without;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::NotAvailable));
        // The same voice: nothing more is offered.
        let mut same = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        same.walk.available = without;
        assert_eq!(same.wait(30 * S, Some(NEAR_MIDDLE)), NONE);
        // A later voice that has it: offered, after the walk.
        let mut later = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        assert_eq!(later.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert!(later.walk.leading());
        // Led to its end like any step, while it is being led.
        assert_eq!(later.wait(20 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(later.walk.leading());
        // They leave before it ends: not offered again today.
        later.wait(31 * S, None);
        assert!(!later.walk.leading());
        assert_eq!(later.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(
            later.outcome(Step::Preferences),
            Some(Outcome::NotAvailable)
        );
        // A day later it is offered again, and done it is kept.
        later
            .walk
            .desired
            .steps
            .get_mut("preferences")
            .unwrap()
            .offered_at_unix_s = Some(unix_ms() / 1_000 - OFFER_EVERY_S);
        assert_eq!(later.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        report(&later.walk, "preferences", "done");
        assert_eq!(
            later.wait(60 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        assert_eq!(later.outcome(Step::Preferences), Some(Outcome::Done));
        assert_eq!(later.walk.take_gesture(), None);
    }

    #[test]
    fn any_sign_of_a_body_keeps_the_gate_closed_for_good() {
        // Stale first, then missing: still a body.
        let mut room = Room::new("stale-missing");
        felt(&mut room, S, || Heard::Stale, || Heard::Never);
        felt(&mut room, 20 * S, || Heard::Never, || Heard::Never);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A read that fails is a body not saying so, never no body.
        assert!(matches!(
            heard(Err(std::io::Error::other("read")), 0),
            Heard::Stale
        ));
        assert!(matches!(heard(Ok(None), 0), Heard::Never));
        let mut room = Room::new("error-missing");
        felt(
            &mut room,
            S,
            || Heard::Never,
            || heard(Err(std::io::Error::other("read")), 0).parsed(),
        );
        felt(&mut room, 20 * S, || Heard::Never, || Heard::Never);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // Joints heard and a hand never readable: the hand is not exempt.
        let mut room = Room::new("no-hand");
        felt(
            &mut room,
            20 * S,
            || Heard::Fresh(body(0.0)),
            || Heard::Never,
        );
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A body topic declared on the bus and neither read: not exempt.
        let mut room = Room::new("declared");
        room.body_on_bus = true;
        felt(&mut room, S, || Heard::Never, || Heard::Never);
        room.body_on_bus = false;
        felt(&mut room, 20 * S, || Heard::Never, || Heard::Never);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // The same with fresh, still and released throughout: done.
        felt(
            &mut room,
            4 * S,
            || Heard::Fresh(body(0.0)),
            || Heard::Fresh(RELEASED),
        );
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
    }

    #[test]
    fn where_you_sit_holds_only_while_the_head_is_still() {
        // A head that keeps moving never completes the framing.
        let mut room = Room::new("moving");
        room.still = false;
        let notes = room.wait(30 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes.first().map(String::as_str), Some(SIT_NOTE));
        assert!(!notes.iter().any(|note| note == SIT_DONE));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // Still now: three seconds complete it.
        room.still = true;
        assert_eq!(room.wait(3 * S + S / 2, Some(NEAR_MIDDLE)), [SIT_DONE]);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
        // Motion mid-hold starts the three seconds again.
        let mut room = Room::new("mid-hold");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.still = false;
        room.wait(S / 4, Some(NEAR_MIDDLE));
        room.still = true;
        room.wait(2 * S + S / 2, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
    }

    #[test]
    fn with_the_nudge_a_steady_face_after_the_guide_is_a_seat_while_the_gaze_moves_the_head() {
        // Row 10 try 4 on lamp-52e6: the face in 39 of 40 looks, the head
        // never still for 3 s.
        let drifted = Framing {
            size: 0.22,
            x: 0.75,
            y: -0.05,
        };
        let mut room = Room::nudged("gazed");
        let mut notes = Vec::new();
        // The head moving every other second, the face drifting a little.
        for second in 0..16 {
            room.still = second % 2 == 1;
            let face = if second % 2 == 0 { SIDE } else { drifted };
            notes.extend(room.wait(S, Some(face)));
            if room.outcome(Step::WhereYouSit).is_some() {
                break;
            }
        }
        assert_eq!(notes, [SIT_NOTE, SIT_TURN, SIT_DONE]);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
        assert!(room.at <= 15 * S);
        // Off: the same room is never done.
        let mut off = Room::new("gazed-off");
        for second in 0..30 {
            off.still = second % 2 == 1;
            off.wait(S, Some(if second % 2 == 0 { SIDE } else { drifted }));
        }
        assert_eq!(off.outcome(Step::WhereYouSit), None);
        // A face jumping around is not one, and fails at 60 s.
        let mut room = Room::nudged("jumping");
        room.still = false;
        assert_eq!(room.jumping(30 * S, SIDE, LEFT), [SIT_NOTE, SIT_TURN]);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        assert_eq!(room.jumping(35 * S, SIDE, LEFT), [SIT_FAILED]);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Failed));
    }

    #[test]
    fn with_the_nudge_the_walk_waits_for_a_near_face_that_stays() {
        // Row 10 try 5 on lamp-52e6: someone walking by far behind the empty
        // seat started the walk; seated, the face was 0.14 to 0.18.
        let passing = Framing {
            size: 0.06,
            x: 0.3,
            y: -0.2,
        };
        let mut room = Room::nudged("passing");
        assert_eq!(room.wait(30 * S, Some(passing)), NONE);
        // Near, but gone again within two seconds: still nothing.
        assert_eq!(room.wait(S + S / 2, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.wait(S, Some(passing)), NONE);
        // Near and staying two seconds: the walk begins.
        assert_eq!(room.wait(S + S * 3 / 4, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.wait(S / 2, Some(NEAR_MIDDLE)), [SIT_NOTE]);
        // Off: the passing face starts it, as before.
        let mut off = Room::new("passing-off");
        assert_eq!(off.wait(4 * S, Some(passing)), [SIT_NOTE]);
    }

    #[test]
    fn with_the_nudge_a_hand_on_the_lamp_still_keeps_the_seat_open() {
        let pushed = || {
            Heard::Fresh(lamp_msgs::Hand {
                pushed: true,
                since_us: 5,
            })
        };
        let mut room = Room::nudged("hand");
        felt(&mut room, 30 * S, || Heard::Fresh(body(1.0)), pushed);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // Let go, the head still moving: the steady face is the seat.
        felt(
            &mut room,
            4 * S,
            || Heard::Fresh(body(1.0)),
            || Heard::Fresh(RELEASED),
        );
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
    }

    /// A room led to "who you are", with the nudge on or off.
    fn at_who(name: &str, nudge: bool) -> Room {
        let mut room = Room::new(name);
        room.walk.nudge = nudge;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room
    }

    fn nudge_records(room: &mut Room) -> Vec<Value> {
        let records = room.walk.take_records();
        assert!(!serde_json::to_string(&records).unwrap().contains("Tovi"));
        records
            .into_iter()
            .filter(|line| line["kind"] == "onboarding_nudge")
            .collect()
    }

    #[test]
    fn a_step_the_model_ends_is_nudged_once_after_it_is_answered() {
        // Row 10 try 4 on lamp-52e6: the name heard, no setup_step called.
        let mut room = at_who("nudged", true);
        room.walk.heard_line("My name is Tovi Ama.");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        // A second line: no second note, and no name to ask back.
        room.walk.heard_line("Okay.");
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        let counted = nudge_records(&mut room);
        assert_eq!(counted.len(), 1);
        assert_eq!(counted[0]["answers"], 2);
        assert_eq!(counted[0]["nudged"], true);
        assert_eq!(counted[0]["reported"], true);
        // The preferences: nudged only after both answers.
        room.walk.heard_line("After ten at night.");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), NONE);
        room.walk.heard_line("Yes, please.");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NUDGE]);
        // A line with no words: none.
        let mut room = at_who("wordless", true);
        room.walk.heard_line("...");
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        // Reported before the quiet moment: none.
        let mut room = at_who("reported", true);
        room.walk.heard_line("Tovi.");
        report(&room.walk, "who_you_are", "done");
        // The model's own words after its call.
        room.said = room.at;
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        // Off: none.
        let mut room = at_who("off", false);
        room.walk.heard_line("Tovi.");
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(nudge_records(&mut room).is_empty());
    }

    #[test]
    fn a_name_said_alone_is_asked_back_and_kept_on_a_yes() {
        let asked = "(If you said their name back or asked whether you may remember their face and they have not answered yet, wait for their answer. Otherwise ask them, in a few words: \"Did I get that right, Tovi?\" Nothing more.)";
        let mut room = at_who("yes", true);
        room.walk.lamp_said(room.at);
        room.walk.heard_line("I'm Tovi.");
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        // Not while an answer on the face may still be coming.
        assert_eq!(room.wait(6 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [asked]);
        room.walk.heard_line("Yes, that's right.");
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let counted = nudge_records(&mut room);
        assert_eq!(counted[0]["name_asked_back"], true);
        assert_eq!(counted[0]["name_confirmed"], true);
        assert_eq!(counted[0]["reported"], false);
        // No: asked once more, then never asked back again.
        let mut room = at_who("no", true);
        room.walk.lamp_said(room.at);
        room.walk.heard_line("Tovi");
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), [asked]);
        room.walk.heard_line("No.");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_AGAIN]);
        room.walk.heard_line("Tovina");
        assert_eq!(room.wait(15 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        // A question is not a name.
        let mut room = at_who("question", true);
        room.walk.lamp_said(room.at);
        room.walk.heard_line("Why do you ask?");
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        assert_eq!(room.wait(15 * S, Some(NEAR_MIDDLE)), NONE);
        // Nor a line heard before the lamp asked its question.
        let mut room = at_who("early", true);
        room.walk.heard_line("Tovi");
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        assert_eq!(room.wait(15 * S, Some(NEAR_MIDDLE)), NONE);
        for line in ["What?", "Sure.", "Hello", "Okay", "Thanks", "Hi there"] {
            assert_eq!(name_in(line), None, "{line}");
        }
        assert_eq!(name_in("Tovi Ama"), Some("Tovi Ama".into()));
    }

    /// #5564 (lamp-3e83): a spelled name is asked back as the name it
    /// spells, never as its letters nor as the name and its letters, "Did
    /// I get that right, Jane?", not "…, J-A-N-E?". Initials stay as said.
    #[test]
    fn a_spelled_name_is_asked_back_as_the_name() {
        for line in [
            "J-A-N-E.",
            "J A N E.",
            "It's J, A, N, E.",
            "Jane, J-A-N-E.",
            "Jane. J A N E.",
        ] {
            assert_eq!(name_in(line), Some("Jane".into()), "{line}");
        }
        assert_eq!(name_in("José, J O S E."), Some("José".into()));
        // The letters win over a different word (the first builder's P3 on
        // #5695).
        assert_eq!(name_in("Jane, J A Y N E."), Some("Jayne".into()));
        assert_eq!(name_in("A J"), Some("A J".into()));
        assert_eq!(name_in("Jane"), Some("Jane".into()));
    }

    /// #5580 row 2 (a real lamp, product settings, the nudge off): after
    /// "Walter, did I get that right?", "That's not right." and "W a l t e
    /// r.", the model said "spelled out: W-A-L-T-E-R". With the nudge off and
    /// a face to keep, while "who you are" is open, a line that spells the
    /// name is told the read-back to say, the name as a word and no letters;
    /// a name said plainly, a line in another language, the nudge on or the
    /// step over are told nothing.
    #[test]
    fn with_the_nudge_off_a_spelled_name_is_told_its_read_back_as_the_name() {
        let mut room = Room::new("spelled-read-back");
        room.walk.face_kept = true;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        let file = room.walk.file.clone();
        let note = |room: &Room, line: &str| {
            spelled_name_note(line, room.walk.nudge, room.walk.language, || {
                who_you_are_asked(&file, Some(&room.walk.definition.order))
            })
        };
        room.walk.heard("My name is Walter.", room.at);
        assert_eq!(note(&room, "My name is Walter."), None);
        room.walk.lamp_said(room.at);
        room.walk.heard("That's not right.", room.at);
        room.walk.lamp_said(room.at);
        let told = note(&room, "W a l t e r.").expect("a spelled name is told its read-back");
        assert!(told.contains("\"Walter, did I get that right?\""), "{told}");
        assert!(!told.contains("W-A") && !told.contains("W A"), "{told}");
        for line in [
            "W A L T E R.",
            "W-A-L-T-E-R",
            "It's W, A, L, T, E, R.",
            "Walter, W A L T E R.",
            "My name is Walter, W-A-L-T-E-R.",
            "It's spelled W A L T E R.",
            "That's spelled W, A, L, T, E, R.",
        ] {
            assert_eq!(note(&room, line), Some(told.clone()), "{line}");
        }
        // The letters win over the word speech-to-text wrote.
        let jayne = note(&room, "Jane, J A Y N E.").expect("a spelling after a word");
        assert!(
            jayne.contains("\"Jayne, did I get that right?\""),
            "{jayne}"
        );
        // A name said plainly, initials, a question: no note.
        for line in [
            "Walter.",
            "It's Walter.",
            "A J",
            "Is it W A L T E R?",
            "No.",
        ] {
            assert_eq!(note(&room, line), None, "{line}");
        }
        // Another language: no name is read from the line, as in
        // `heard_line`; the nudge on asks the name back itself.
        room.walk.language = Some(crate::language::Language::Vietnamese);
        assert_eq!(note(&room, "W a l t e r."), None);
        room.walk.language = None;
        room.walk.nudge = true;
        assert_eq!(note(&room, "W a l t e r."), None);
        room.walk.nudge = false;
        // The step over: nothing is told. A plain line never reads the file.
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(note(&room, "W a l t e r."), None);
        assert_eq!(
            spelled_name_note("Walter.", false, None, || unreachable!("read")),
            None
        );
    }

    /// A reviewer's P2 on #5695: 54 letters spelled were dictated as one
    /// word. Past 20 letters a spelling is no name.
    #[test]
    fn a_spelled_name_past_twenty_letters_is_none() {
        let twenty = "A B C D E F G H I J K L M N O P Q R S T";
        assert_eq!(spelled_name_in(twenty), Some("Abcdefghijklmnopqrst".into()));
        assert_eq!(spelled_name_in(&format!("{twenty} U")), None);
        assert_eq!(spelled_name_in(&"W A L T E R ".repeat(9)), None);
    }

    /// A reviewer's P3 on #5695: digits are no letters ("1 2 3 4 5").
    #[test]
    fn digits_spell_no_name() {
        for line in ["1 2 3 4 5", "W A L T E R 2", "J 0 E"] {
            assert_eq!(spelled_name_in(line), None, "{line}");
        }
    }

    /// A reviewer's P3 on #5695: "Z o ë" was read back "Zoe". The letters
    /// are kept as spoken, accents too, the first capitalised; letters that
    /// spell the word said keep the word ("José, J O S E.").
    #[test]
    fn a_spelled_name_keeps_its_accents() {
        for (line, name) in [
            ("Z o ë", "Zoë"),
            ("N g u y ễ n", "Nguyễn"),
            ("Z o e\u{308}.", "Zoe\u{308}"),
            ("J O S É", "José"),
            ("José, J O S E.", "José"),
            ("w a l t e r", "Walter"),
            ("A n n", "Ann"),
            ("W A L T E E R.", "Walteer"),
        ] {
            assert_eq!(spelled_name_in(line).as_deref(), Some(name), "{line}");
        }
        for line in ["OK", "A J", "I T guy", "WALTER", "A l", "B o"] {
            assert_eq!(spelled_name_in(line), None, "{line}");
        }
    }

    /// A reviewer's P3 on #5695: "Sorry, it's W A L T E R." and "No, it's
    /// W A L T E R." were told nothing.
    #[test]
    fn a_spelling_after_sorry_or_no_is_read() {
        for line in [
            "Sorry, it's W A L T E R.",
            "No, it's W A L T E R.",
            "No, sorry, it\u{2019}s W A L T E R.",
            "Sorry, my name is W A L T E R.",
            "No, it is spelled W A L T E R.",
        ] {
            assert_eq!(spelled_name_in(line).as_deref(), Some("Walter"), "{line}");
        }
        assert_eq!(spelled_name_in("Sorry."), None);
        assert_eq!(spelled_name_in("No, it's Walter."), None);
        // A no that spells the refused name names nobody (the
        // Reviewer-lead's P2 on #6446).
        for line in [
            "No, it's not W A L T E R.",
            "Not W A L T E R.",
            "Nope, not W A L T E R.",
            "It isn't W A L T E R.",
            "It\u{2019}s not W A L T E R.",
            "Nah, not W A L T E R.",
        ] {
            assert_eq!(spelled_name_in(line), None, "{line}");
        }
    }

    /// A reviewer's P3 on #5695: "No, J O E." (four words, a plain no) and
    /// "Nope, it's W A L T E R." were told nothing.
    #[test]
    fn a_short_spelling_after_no_or_nope_is_read() {
        for (line, name) in [
            ("No, J O E.", "Joe"),
            ("No, A N N.", "Ann"),
            ("No, W A L T E R.", "Walter"),
            ("Nope, J O E.", "Joe"),
            ("Nope, it's W A L T E R.", "Walter"),
            ("Nope, it\u{2019}s A N N.", "Ann"),
            // "Nah" leads as "no" and "nope" do (Jarvis's P3 on #6446).
            ("Nah, J O E.", "Joe"),
            ("Nah, W A L T E R.", "Walter"),
            ("Nah, it's W A L T E R.", "Walter"),
        ] {
            assert_eq!(spelled_name_in(line).as_deref(), Some(name), "{line}");
        }
        for line in [
            "No.",
            "No, thanks.",
            "Nope.",
            "Nah.",
            "No, no.",
            "Nah, no thanks.",
            "No, J O E?",
            "No, A J.",
        ] {
            assert_eq!(spelled_name_in(line), None, "{line}");
        }
    }

    /// A reviewer's P3s on #5695: a letter keeps at most two combining
    /// marks, and a mark before any letter is dropped.
    #[test]
    fn a_spelled_name_caps_its_marks_and_drops_a_stray_one() {
        let marks = |n: usize| "\u{301}".repeat(n);
        assert_eq!(
            spelled_name_in(&format!("W{} A L T E R", marks(2))).as_deref(),
            Some(format!("W{}alter", marks(2)).as_str())
        );
        assert_eq!(spelled_name_in(&format!("W{} A L T E R", marks(3))), None);
        assert_eq!(spelled_name_in(&format!("W{} A L T E R", marks(18))), None);
        assert_eq!(
            spelled_name_in(&format!("Jo{}se, J O S E.", marks(18))),
            None
        );
        assert_eq!(
            spelled_name_in("\u{301} W A L T E R").as_deref(),
            Some("Walter")
        );
    }

    /// A reviewer's P3 on #5695: the note was given whenever "who you are"
    /// had no outcome, "where you sit" too. Only while it is the step led:
    /// the first of the order with no outcome.
    #[test]
    fn a_spelled_name_is_told_only_while_who_you_are_is_led() {
        let dir = std::env::temp_dir().join(format!("lamp-who-asked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("progress.json");
        let order = [Step::WhereYouSit, Step::Touch, Step::WhoYouAre];
        assert!(!who_you_are_asked(&file, Some(&order)), "no file");
        let done = json!({"outcome":"done","at_unix_s":1});
        for (steps, asked) in [
            (json!({}), false),
            (json!({"where_you_sit": done}), false),
            (json!({"where_you_sit": done, "touch": done}), true),
            (
                json!({"where_you_sit": done, "touch": done, "who_you_are": done}),
                false,
            ),
        ] {
            std::fs::write(&file, json!({"steps": steps}).to_string()).unwrap();
            assert_eq!(who_you_are_asked(&file, Some(&order)), asked, "{steps}");
            assert_eq!(
                spelled_name_note("W a l t e r.", false, None, || {
                    who_you_are_asked(&file, Some(&order))
                })
                .is_some(),
                asked,
                "{steps}"
            );
        }
        // No order read: nothing on a guess.
        assert!(!who_you_are_asked(&file, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_head_is_still_at_its_goal_or_while_the_body_moves_its_own_goals() {
        let joints = |off: f64, velocity: f64, goal: f64| lamp_msgs::JointState {
            name: ["base_yaw", "shoulder", "head_pitch", "head_roll"]
                .map(String::from)
                .to_vec(),
            position: vec![goal + off, 1.0, 0.2, 0.3],
            velocity: vec![velocity, 2.0, 0.0, 0.0],
            effort: vec![],
            commanded: vec![goal, 0.0, 0.2, 0.3],
        };
        let count = std::f64::consts::TAU / 4_096.0;
        let quarter = S / 4;
        let mut goals = None;
        let mut at = 0;
        let mut still = |joints: lamp_msgs::JointState| {
            at += quarter;
            head_still(&joints, &mut goals, at)
        };
        // At the goal, slow, a moving shoulder: still.
        assert!(still(joints(5.0 * count, 0.0, 0.1)));
        assert!(still(joints(0.0, 20.0 * count, 0.1)));
        // Seven counts off, or turning fast, on a goal the body held: moved
        // by something else.
        assert!(!still(joints(7.0 * count, 0.0, 0.1)));
        assert!(still(joints(0.0, 0.0, 0.1)));
        assert!(!still(joints(0.0, 30.0 * count, 0.1)));
        // The body's gaze ramping its goal, the servo trailing it fast:
        // the lamp looking, not moved (#4034).
        // It started at 0.1, so it is never behind that.
        for step in 1..=8 {
            let goal = 0.1 + f64::from(step) * 4.0 * count;
            let behind = (f64::from(step) * 4.0).min(12.0);
            assert!(still(joints(-behind * count, 40.0 * count, goal)), "{step}");
        }
        // Settling on the last goal within a second: still.
        let last = 0.1 + 32.0 * count;
        assert!(still(joints(-8.0 * count, 30.0 * count, last)));
        assert!(still(joints(-7.0 * count, 0.0, last)));
        assert!(still(joints(0.0, 0.0, last)));
        // A hand turning it while the body looks: past the goal, back
        // beyond where the look began, or turning away from the goal.
        let next = last + 4.0 * count;
        assert!(!still(joints(14.0 * count, 40.0 * count, next)));
        let look = last + 8.0 * count;
        assert!(!still(joints(-20.0 * count, -40.0 * count, look)));
        let again = last + 12.0 * count;
        assert!(!still(joints(-8.0 * count, -40.0 * count, again)));
        assert!(still(joints(
            -10.0 * count,
            40.0 * count,
            last + 16.0 * count
        )));
        let last = last + 16.0 * count;
        assert!(still(joints(0.0, 0.0, last)));
        assert!(still(joints(0.0, 0.0, last)));
        assert!(still(joints(0.0, 0.0, last)));
        assert!(still(joints(0.0, 0.0, last)));
        // A second after the body's last move, off the goal it holds: moved.
        assert!(!still(joints(9.0 * count, 0.0, last)));
        assert!(still(joints(0.0, 0.0, last)));
        // The first reading has nothing to compare: no grace.
        assert!(!head_still(&joints(9.0 * count, 0.0, last), &mut None, S));
        // A body that says only where its joints are: still.
        let mut bare = joints(0.0, 0.0, 0.2);
        bare.velocity.clear();
        bare.commanded.clear();
        assert!(head_still(&bare, &mut None, S));
    }

    #[test]
    fn where_you_sit_is_done_while_the_body_gaze_moves_the_head_but_not_under_a_hand() {
        // #4034, 8080 on lamp-52e6: a good face held, base_yaw's goal
        // ramping 1670 to 1807 in a minute as the lamp looked, and the step
        // failed at 60 s in 2 of 5 walks.
        let count = std::f64::consts::TAU / 4_096.0;
        // A small look every 1.5 s: half a second of ramp with the servo
        // behind and turning, then a second held on the new goal.
        let gazing = |at: u64| {
            let look = 3 * S / 2;
            let phase = at % look;
            let ramping = phase > 0 && phase <= S / 2;
            let ramped = (phase as f64 / (S / 2) as f64).min(1.0);
            let goal = 0.1 + ((at / look) as f64 + ramped) * 5.0 * count;
            let mut joints = body(if ramping { 40.0 * count } else { 0.0 });
            joints.commanded[0] = goal;
            // Up to ten counts behind, never behind where the look began.
            let began = 0.1 + (at / look) as f64 * 5.0 * count;
            joints.position[0] = if ramping {
                (goal - 10.0 * count).max(began)
            } else {
                goal
            };
            joints
        };
        // When a good face is taken, a quarter second at a time.
        let done_at = |name: &str, joints: &dyn Fn(u64) -> lamp_msgs::JointState| {
            let mut room = Room::new(name);
            while room.outcome(Step::WhereYouSit).is_none() && room.at < 20 * S {
                let at = room.at;
                felt(
                    &mut room,
                    S / 4,
                    || Heard::Fresh(joints(at)),
                    || Heard::Fresh(RELEASED),
                );
            }
            (room.outcome(Step::WhereYouSit), room.at)
        };
        let (held, held_at) = done_at("held", &|_| body(0.0));
        assert_eq!(held, Some(Outcome::Done));
        // Looking, it is done as soon as a lamp held still would be.
        assert_eq!(
            done_at("gaze-moves", &gazing),
            (Some(Outcome::Done), held_at)
        );
        // The same look with a hand on the lamp: never done.
        let mut room = Room::new("gaze-hand");
        let clock = std::cell::Cell::new(room.at);
        let joints = || Heard::Fresh(gazing(clock.replace(clock.get() + S / 4)));
        let pushed = || {
            Heard::Fresh(lamp_msgs::Hand {
                pushed: true,
                since_us: 5,
            })
        };
        felt(&mut room, 20 * S, joints, pushed);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A light hand turning the lamp past each look's goal, too light for
        // `body/hand`: never done.
        let mut room = Room::new("gaze-turned");
        let clock = std::cell::Cell::new(room.at);
        let joints = || {
            let mut joints = gazing(clock.replace(clock.get() + S / 4));
            joints.position[0] = joints.commanded[0] + 12.0 * count;
            Heard::Fresh(joints)
        };
        felt(&mut room, 20 * S, joints, || Heard::Fresh(RELEASED));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A head held on its goal and moved off it by something else, every
        // other second: never three seconds still.
        let mut room = Room::new("moved-off");
        let tick = std::cell::Cell::new(0u64);
        let joints = || {
            let at = tick.get();
            tick.set(at + 1);
            let mut joints = body(0.0);
            if (at / 4).is_multiple_of(2) {
                joints.position[0] += 9.0 * count;
            }
            Heard::Fresh(joints)
        };
        felt(&mut room, 20 * S, joints, || Heard::Fresh(RELEASED));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
    }

    #[test]
    fn where_you_sit_is_done_only_by_what_the_eyes_see() {
        let mut room = Room::new("forged");
        let done = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "where_you_sit", "outcome": "done"}),
        };
        let forged = "{\"step\":\"where_you_sit\",\"outcome\":\"done\"}\n";
        // Refused by the worker with words the model can say ...
        assert!(run(&room.walk.file, &done).0.get("error").is_some());
        // ... and, written into the mailbox all the same, by the runner:
        // with no face and no step being led ...
        std::fs::write(mailbox_of(&room.walk.file), forged).unwrap();
        assert_eq!(room.wait(10 * S, None), NONE);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // ... and while the step is being led.
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        std::fs::write(mailbox_of(&room.walk.file), forged).unwrap();
        room.wait(S, Some(SIDE));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        // A step that is not being led is not taken either.
        report(&room.walk, "preferences", "done");
        room.wait(S, Some(SIDE));
        assert_eq!(room.outcome(Step::Preferences), None);
        assert!(
            room.walk
                .take_records()
                .iter()
                .any(|line| line["kind"] == "onboarding_report_refused")
        );
        assert!(room.walk.leading());
    }

    #[test]
    fn a_seat_beside_the_lamp_is_taken_after_one_guide() {
        // Row 10 on lamp-52e6: sitting beside the lamp, the face low in the
        // picture.
        let beside = Framing {
            size: 0.2,
            x: 0.12,
            y: -0.63,
        };
        let mut room = Room::new("beside");
        assert_eq!(room.wait(12 * S, Some(beside)), [SIT_NOTE, SIT_TURN]);
        assert_eq!(room.wait(4 * S, Some(beside)), [SIT_DONE]);
        let sat = &room.walk.kept().steps["where_you_sit"];
        assert_eq!(sat.outcome, Outcome::Done);
        assert_eq!(sat.framing, Some(beside));
    }

    #[test]
    fn the_leads_seat_at_about_a_metre_passes_without_a_guide() {
        // Row 10 on lamp-52e6 (21 October): the lead's chair, a little high.
        let chair = Framing {
            size: 0.15,
            x: 0.05,
            y: -0.26,
        };
        let mut room = Room::new("chair");
        assert_eq!(room.wait(7 * S, Some(chair)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.walk.kept().steps["where_you_sit"].framing, Some(chair));
    }

    #[test]
    fn a_face_at_the_edge_is_looked_at_before_the_lamp_asks_to_be_turned() {
        let edge = Framing {
            size: 0.2,
            x: 0.95,
            y: 0.0,
        };
        let mut room = Room::new("edge");
        assert_eq!(room.wait(4 * S, Some(edge)), [SIT_NOTE]);
        // The lamp looks at the person: its body is told it listens.
        assert!(room.walk.looking());
        // Out of view, then back at the edge after the guide's quiet: the
        // lamp's own look comes first ...
        assert_eq!(room.wait(6 * S, None), NONE);
        assert_eq!(room.wait(4 * S, Some(edge)), NONE);
        assert!(room.walk.looking());
        // ... and only then is the person asked to turn it.
        assert_eq!(room.wait(2 * S, Some(edge)), [SIT_TURN]);
        assert!(room.walk.looking());
    }

    /// With the nudge on, a face saved ends "who you are" too, but its
    /// nudge record is no report of the model's, and the walk's record
    /// names the face save (the Reviewer-lead's P3s on #3746).
    #[test]
    fn a_face_saved_with_the_nudge_on_is_no_report_of_the_models() {
        let mut room = at_who("face-saved-nudge", true);
        room.walk.take_records();
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let records = room.walk.take_records();
        let nudges: Vec<&Value> = records
            .iter()
            .filter(|line| line["kind"] == "onboarding_nudge")
            .collect();
        assert!(!nudges.is_empty(), "{records:?}");
        assert!(
            nudges.iter().all(|line| line["reported"] == false),
            "{nudges:?}"
        );
        assert!(
            records.iter().any(
                |line| line["kind"] == "onboarding_face_saved" && line["step"] == "who_you_are"
            ),
            "{records:?}"
        );
    }

    /// lamp-29e7 (#4118, the Reviewer-lead's P2s on #4290): the name saved
    /// with the face that ends "who you are" is kept as the owner, led or
    /// saved before it was asked; a face saved once the step is done, a
    /// guest's, never changes it; a blank name sets nothing.
    #[test]
    fn the_face_that_ends_who_you_are_is_kept_as_the_owner_and_no_later_one() {
        let mut room = Room::new("owner-kept");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        face_saved(&room.walk.file, Some(" "));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.desired.owner, None, "a blank name sets nothing");
        room.walk.redo_step(Step::WhoYouAre, room.at);
        assert_eq!(
            room.wait(20 * S, Some(NEAR_MIDDLE))
                .first()
                .map(String::as_str),
            Some(WHO_NOTE)
        );
        face_saved(&room.walk.file, Some("Example Name"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.desired.owner.as_deref(), Some("Example Name"));
        // A guest's face, saved later: the owner stays.
        face_saved(&room.walk.file, Some("Robin"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.desired.owner.as_deref(), Some("Example Name"));
        // Committed to the file, where the second worker reads it.
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Example Name"));
        // A face forgotten, whoever's: the mark goes, from the file too, so a
        // later face saved under that name is never the owner.
        face_forgotten(&room.walk.file);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.desired.owner, None);
        assert_eq!(owner_of(&room.walk.file), None);
        // Saved before it was asked: kept for it, and the owner when it ends.
        let mut early = Room::new("owner-early");
        face_saved(&early.walk.file, Some("Example Name"));
        early.wait(7 * S, Some(NEAR_MIDDLE));
        early.wait(20 * S, Some(NEAR_MIDDLE));
        assert_eq!(early.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(early.walk.desired.owner.as_deref(), Some("Example Name"));
        // In Korean the owner is kept without a vocative 야 (a Korean
        // commenter's note on #4473): "민수야" is 민수, never "민수야 님".
        let mut korean = Room::new("owner-ko");
        korean.walk.language = Some(crate::language::Language::Korean);
        face_saved(&korean.walk.file, Some("민수야"));
        korean.wait(7 * S, Some(NEAR_MIDDLE));
        korean.wait(20 * S, Some(NEAR_MIDDLE));
        assert_eq!(korean.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(korean.walk.desired.owner.as_deref(), Some("민수"));
    }

    /// #7501: the owner's face linked to the typed name (`owner_linked`) is
    /// kept as the owner only while none is kept: set once, never over one,
    /// an empty or overlong name never; a forget drops it as any owner, and
    /// a redo clears it.
    #[test]
    fn the_owners_face_linked_is_kept_once_and_never_over_an_owner() {
        let mut room = Room::new("owner-linked");
        room.wait(7 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file), None);
        owner_linked(&room.walk.file, "  ");
        owner_linked(&room.walk.file, &"x".repeat(65));
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file), None);
        owner_linked(&room.walk.file, "Face Name");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Face Name"));
        // A second link: never over the one kept.
        owner_linked(&room.walk.file, "Other Face");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Face Name"));
        // The face forgotten: dropped as any owner.
        owner_gone(&room.walk.file, "face name");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file), None);
        // Linked again, then a redo: cleared.
        owner_linked(&room.walk.file, "Face Name");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Face Name"));
        room.walk.apply_mailbox("{\"redo\":true}\n", room.at);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.desired.owner, None);
        // Kept at setup: a link never moves it.
        let mut setup = Room::new("owner-linked-setup");
        setup.wait(7 * S, Some(NEAR_MIDDLE));
        setup.wait(20 * S, Some(NEAR_MIDDLE));
        face_saved(&setup.walk.file, Some("Setup Face"));
        setup.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&setup.walk.file).as_deref(), Some("Setup Face"));
        owner_linked(&setup.walk.file, "Face Name");
        setup.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&setup.walk.file).as_deref(), Some("Setup Face"));
    }

    /// A tester's lamp, 3 Nov: the owner's face renamed from a misheard name
    /// A to name B moves the owner to B, even with the refresh's drop of A
    /// read before the move was committed; a rename of anyone else's leaves
    /// the owner alone; a real forget still drops it.
    #[test]
    fn a_rename_of_the_owners_face_moves_the_owner_and_a_forget_still_drops_it() {
        let mut room = Room::new("owner-renamed");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        face_saved(&room.walk.file, Some("Name A"));
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Name A"));
        // Renamed, and a refresh that read A before the move: B is kept.
        owner_renamed(&room.walk.file, "Name A", "Name B");
        owner_gone(&room.walk.file, "Name A");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Name B"));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        // Someone else's face renamed: the owner stays.
        owner_renamed(&room.walk.file, "Robin", "Name C");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file).as_deref(), Some("Name B"));
        // B gone from the eyes for real (the app's face removal): dropped.
        owner_gone(&room.walk.file, "name b");
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&room.walk.file), None);
        // "Forget my face" drops a renamed owner as before.
        let mut forgot = Room::new("owner-renamed-forgot");
        forgot.wait(7 * S, Some(NEAR_MIDDLE));
        forgot.wait(20 * S, Some(NEAR_MIDDLE));
        face_saved(&forgot.walk.file, Some("Name A"));
        forgot.wait(S, Some(NEAR_MIDDLE));
        owner_renamed(&forgot.walk.file, "Name A", "Name B");
        forgot.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&forgot.walk.file).as_deref(), Some("Name B"));
        face_forgotten(&forgot.walk.file);
        forgot.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(owner_of(&forgot.walk.file), None);
    }

    /// The onboarding forgets report (30 Oct), fix C: a face saved while
    /// the walk has not yet ended "who you are" is saved at onboarding; once
    /// the step has any outcome (the walk past it, the file kept after it),
    /// or with no file or an unreadable one, it is not (the Reviewer-lead's
    /// P3 on #4530: a later save by anyone kept "Their name is X.").
    #[test]
    fn a_face_is_saved_at_onboarding_only_while_who_you_are_is_running() {
        let dir = std::env::temp_dir().join(format!("lamp-who-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("progress.json");
        assert!(!who_you_are_open(&file), "no file");
        std::fs::write(&file, "not json").unwrap();
        assert!(!who_you_are_open(&file), "unreadable");
        for (steps, open) in [
            (json!({}), true),
            (json!({"sitting":{"outcome":"done","at_unix_s":1}}), true),
            (
                json!({"where_you_sit":{"outcome":"failed","at_unix_s":1}}),
                true,
            ),
        ]
        .into_iter()
        .chain(
            ["done", "skipped", "failed", "later", "not_available"].map(|outcome| {
                (
                    json!({"who_you_are":{"outcome":outcome,"at_unix_s":1}}),
                    false,
                )
            }),
        )
        .chain([(
            // The whole walk over, the file kept after it.
            json!({
                "where_you_sit":{"outcome":"done","at_unix_s":1},
                "who_you_are":{"outcome":"done","at_unix_s":2},
                "how_you_sound":{"outcome":"done","at_unix_s":3},
                "touch":{"outcome":"later","at_unix_s":4},
            }),
            false,
        )]) {
            std::fs::write(&file, json!({"steps": steps}).to_string()).unwrap();
            assert_eq!(who_you_are_open(&file), open, "{steps}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A face `remember_my_face` saved while "who you are" is led ends it
    /// (#3740, a tester's 7071 lamp).
    #[test]
    fn a_face_saved_while_who_you_are_is_led_ends_it() {
        let mut room = Room::new("face-saved");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// A face saved before "who you are" is asked (a tester's 7071 lamp, 27
    /// Oct: the name told, and the face kept, while "where you sit" was
    /// asked) ends that step unasked when it comes up (#3640). Words alone
    /// never do: short answers to the sitting step ("Like this", "My desk",
    /// "I'm sitting"), and a name said there, leave it to be asked.
    #[test]
    fn a_face_saved_before_who_you_are_is_asked_ends_it_unasked_and_words_never_do() {
        let mut room = Room::new("face-saved-before");
        let mut said = room.wait(S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, None);
        said.extend(room.wait(6 * S, Some(NEAR_MIDDLE)));
        assert_eq!(said, [SIT_NOTE, SIT_DONE]);
        let said = room.wait(20 * S, Some(NEAR_MIDDLE));
        assert!(!said.iter().any(|note| note == WHO_NOTE), "{said:?}");
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_face_saved"
                    && line["step"] == "who_you_are"
                    && line["before_asked"] == true),
            "{records:?}"
        );

        let mut room = Room::new("words-before");
        let mut said = room.wait(S, Some(NEAR_MIDDLE));
        for line in [
            "Like this.",
            "My desk.",
            "I'm sitting.",
            "My name is Marie.",
        ] {
            room.walk.heard(line, room.at);
            room.walk.heard_line(line);
        }
        said.extend(room.wait(6 * S, Some(NEAR_MIDDLE)));
        assert_eq!(said, [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), None);
    }

    /// A face saved before "who you are" is asked no longer ends it once a
    /// face is forgotten, the walk is redone, or that step is (#3640): the
    /// flag is the walk's, never carried past them.
    #[test]
    fn a_face_saved_before_who_you_are_is_let_go_by_a_forget_or_a_redo() {
        // Forgotten before the step comes up: asked as before.
        let mut room = Room::new("face-saved-forgot");
        face_saved(&room.walk.file, None);
        face_forgotten(&room.walk.file);
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), None);

        // The whole walk redone before it comes up: asked in the new walk.
        let mut room = Room::new("face-saved-redo");
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": REDO_ALL}),
        };
        assert!(run(&room.walk.file, &redo).1);
        let said = room.wait(7 * S, Some(NEAR_MIDDLE));
        assert_eq!(said.last().map(String::as_str), Some(SIT_DONE), "{said:?}");
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), None);

        // Done by an early save, then that step redone: asked, not done by
        // the old save.
        let mut room = Room::new("face-saved-redo-step");
        face_saved(&room.walk.file, None);
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        room.wait(20 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "who_you_are"}),
        };
        assert!(run(&room.walk.file, &redo).1);
        let said = room.wait(20 * S, Some(NEAR_MIDDLE));
        assert!(said.iter().any(|note| note == WHO_NOTE), "{said:?}");
        assert_eq!(room.outcome(Step::WhoYouAre), None);
    }

    #[test]
    fn a_name_said_and_confirmed_ends_who_you_are_with_no_call() {
        let mut room = Room::new("heard-name");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.walk.heard("Yes. That's fine.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        // The model's call after it changes nothing.
        report(&room.walk, "who_you_are", "failed");
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        // Without the nudge, `heard` alone ended it, once, the name unkept.
        let records = room.walk.take_records();
        let of_who = |kind: &str| {
            records
                .iter()
                .filter(|line| line["kind"] == kind && line["step"] == "who_you_are")
                .filter(|line| kind != "onboarding_step" || line["outcome"].is_string())
                .count()
        };
        assert_eq!(of_who("onboarding_step"), 1, "{records:?}");
        assert_eq!(of_who("onboarding_heard"), 1, "{records:?}");
    }

    /// #3883: on lamp-29e7 "who you are" took 5 minutes. A name and a yes
    /// said as "no problem", "of course" or "go ahead" end it at once, and
    /// the "no" in "no problem" no longer clears the name heard.
    #[test]
    fn a_name_and_a_yes_phrase_end_who_you_are_in_one_exchange() {
        for yes in [
            "No problem.",
            "Of course!",
            "Sure, go ahead.",
            "I don't mind.",
        ] {
            let mut room = Room::new("yes-phrase");
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("I'm Marie.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), None);
            room.walk.heard(yes, room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{yes}");
        }
    }

    #[test]
    fn yes_phrases_are_a_yes_and_a_plain_no_stays_a_no() {
        let words = |text: &str| words_of(text);
        let back_agrees = |text: &str| agrees(&words_of(text), &READ_BACK_YES_PHRASES);
        for yes in [
            "No problem",
            "of course",
            "go ahead",
            "I don't mind",
            "I do not mind",
        ] {
            assert!(agrees(&words(yes), &[]), "{yes}");
            assert!(!refuses(&words(yes)), "{yes}");
            assert_eq!(yes_or_no(yes), Some(true), "{yes}");
        }
        for statement in [
            "I'll go ahead and sit down.",
            "There is no problem with the wifi.",
            "I don't mind the noise from the street.",
        ] {
            assert!(!agrees(&words(statement), &[]), "{statement}");
        }
        for no in [
            "No",
            "Of course not",
            "No, don't",
            "Please don't",
            // The read-back's yes phrases inside a no (#5677).
            "You got it wrong.",
            "That's wrong.",
            "No, you didn't.",
            "That's incorrect.",
        ] {
            assert!(!agrees(&words(no), &[]), "{no}");
            assert!(!back_agrees(no), "{no}");
            assert!(refuses(&words(no)), "{no}");
        }
        // Neither a yes nor a no: the read-back stays open. "you got it" and
        // "you did" are a yes only as the whole answer (Jarvis's P2 on #5677).
        for unclear in [
            "You didn't.",
            "That isn't it.",
            "I didn't catch that.",
            "You got it backwards.",
            "You got it mixed up.",
            "You did it backwards.",
        ] {
            assert!(!agrees(&words(unclear), &[]), "{unclear}");
            assert!(!back_agrees(unclear), "{unclear}");
            assert!(!refuses(&words(unclear)), "{unclear}");
        }
        for yes in [
            "You got it.",
            "You got it!",
            "Yes you got it",
            "You got it right.",
            "That's it.",
            "You did.",
            "Yep, you did.",
            "That's me.",
            "Yup.",
            "Exactly.",
        ] {
            assert!(back_agrees(yes), "{yes}");
            assert!(!refuses(&words(yes)), "{yes}");
        }
        // The read-back's phrases are its yes alone: no consent nor any
        // other step's yes (the first builder's P2 on #5677).
        for back in [
            "You got it.",
            "That's it, forget it.",
            "You did.",
            "That's me.",
        ] {
            assert!(!agrees(&words(back), &[]), "{back}");
            assert_eq!(yes_or_no(back), None, "{back}");
        }
        assert_eq!(yes_or_no("of course not"), Some(false));
        // Fourth's P3 on #4469: a short line with a yes word and a "…n't"
        // is a no, and "don't mind" is still a yes.
        for no in [
            "Right, I don't.",
            "Yeah, I won't.",
            "Sure, don't.",
            "Yes, please don't.",
        ] {
            assert_eq!(yes_or_no(no), Some(false), "{no}");
        }
        assert_eq!(yes_or_no("Yes, I don't mind"), Some(true));
        // Third's P3 on #4529: "wouldn't mind" is a yes phrase, and a curly
        // apostrophe reads as a straight one.
        for yes in [
            "Yes, I wouldn't mind",
            "I would not mind",
            "Yes, I don\u{2019}t mind",
        ] {
            assert_eq!(yes_or_no(yes), Some(true), "{yes}");
        }
        assert_eq!(yes_or_no("Right, I don\u{2019}t."), Some(false));
        // Seventh's P3 on #4529, pinned as the safe way: an eager yes with a
        // "…n't" is a no, and no consent is kept on it.
        assert_eq!(yes_or_no("Yes, I can't wait."), Some(false));
    }

    /// With a face to keep (the eyes' who socket), a name and a yes leave
    /// "who you are" open: the yes is the face question's, and the face
    /// saved ends it (lamp-29e7, 28 Oct: ended on the yes, no face kept).
    #[test]
    fn with_a_face_to_keep_a_name_and_a_yes_wait_for_the_face() {
        // The ways a person says yes to the face (the lead's merge condition
        // on #1711): never done before the face is kept, the model's save
        // coming a few seconds on.
        for yes in ["Yes.", "No problem.", "Of course!", "Sure, go ahead."] {
            let mut room = Room::new("face-kept");
            room.walk.face_kept = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("You can call me, Marie.", room.at);
            room.walk.heard(yes, room.at);
            room.wait(5 * S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), None, "{yes}");
            face_saved(&room.walk.file, None);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{yes}");
        }
    }

    /// #5931, lamp-52e6 10 Nov 12:15: "Yes. That's my name." after the
    /// read-back, and the model said "your name settled" and never asked
    /// for the face. The walk asks it itself, once, as a fixed note the
    /// model says (so it is in the chat history); silence after it still
    /// ends the step with the name only.
    #[test]
    fn a_name_and_a_yes_with_no_face_question_get_the_walks_face_question() {
        let mut room = Room::new("face-asked-by-walk");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("My name is Walter.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Walter, did I get that right?");
        room.walk.heard("Yes. That's my name.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Yes, that's your name settled, then.");
        // The room's clock counts quiet from the walk's last note, so the
        // question comes on the next tick.
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::FACE_ASK]);
        assert!(
            room.walk
                .take_records()
                .iter()
                .any(|line| line["kind"] == "onboarding_face_asked")
        );
        // Once: the wait runs from the question, and nothing is asked again.
        assert_eq!(
            room.wait(FACE_SAVE_WAIT_US - 2 * S, Some(NEAR_MIDDLE)),
            NONE
        );
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        let notes = room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes.first().map(String::as_str), Some(skill::NAME_ONLY));
        assert!(
            !notes.iter().any(|note| note == skill::FACE_ASK),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// `LAMP_FACE_NO_ASK` (the product owner's no-asks rule, 18 Nov): "who
    /// you are" is asked with the walk's own note, which keeps the face once
    /// the name is heard and asks nothing about it. A face saved ends it
    /// done with the owner kept; a name and a yes with no face saved never
    /// get the walk's face question, end with the name only on a line that
    /// promises nothing about the face ([`skill::NAME_ONLY_NO_ASK`]), and
    /// the face is never asked for again. A redo of "who you are" is asked the same.
    #[test]
    fn with_no_ask_who_you_are_keeps_the_face_with_nothing_asked() {
        assert!(!skill::WHO_YOU_ARE_NO_ASK.contains("May I remember"));
        let start = |name: &str| {
            let mut room = Room::new(name);
            room.walk.face_kept = true;
            room.walk.face_no_ask = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(
                room.wait(20 * S, Some(NEAR_MIDDLE)),
                [skill::WHO_YOU_ARE_NO_ASK]
            );
            room
        };

        // The name heard and the face saved at once: done, the owner kept.
        let mut room = start("no-ask-kept");
        room.walk.heard("My name is Walter.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Walter"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.desired.owner.as_deref(), Some("Walter"));
        // Asked again: the same note, nothing asked.
        post(&room.walk.file, &json!({"redo_step": "who_you_are"})).unwrap();
        let notes = room.wait(30 * S, Some(NEAR_MIDDLE));
        assert!(
            notes.iter().any(|note| note == skill::WHO_YOU_ARE_NO_ASK),
            "{notes:?}"
        );

        // A name and a yes, no face saved (two faces in view): the walk
        // never asks for the face, and ends with the name only.
        let mut room = start("no-ask-not-kept");
        room.walk.heard("My name is Walter.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Walter, did I get that right?");
        room.walk.heard("Yes. That's my name.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Okay.");
        let notes = room.wait(2 * NAME_WAIT_US, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::FACE_ASK),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|note| note == skill::NAME_ONLY_NO_ASK),
            "{notes:?}"
        );
        assert!(
            !notes
                .iter()
                .any(|note| note.contains("once I've seen your face")),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert!(room.walk.kept().owner.is_none());
        assert!(!room.walk.kept().face_again, "never asked for again");
    }

    /// A walk over with the name only and nothing asked
    /// (`LAMP_FACE_NO_ASK`), `LAMP_FACE_LEARN_LATER` on and the eyes
    /// knowing nobody, one face in view, the walk's last words a minute
    /// gone.
    fn learning_later(name: &str) -> Room {
        let mut room = Room::new(name);
        room.walk.face_kept = true;
        room.walk.face_no_ask = true;
        room.walk.learn_later = true;
        room.walk.learn_known = Some(Arc::new(std::sync::Mutex::new(Some(0))));
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(
            room.wait(20 * S, Some(NEAR_MIDDLE)),
            [skill::WHO_YOU_ARE_NO_ASK]
        );
        room.walk.heard("My name is Walter.", room.at);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            [skill::NAME_ONLY_NO_ASK, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        room.walk.faces_in_view = Some(1);
        assert_eq!(room.wait(61 * S, Some(NEAR_MIDDLE)), NONE);
        room
    }

    /// A new conversation's first line, a face read `speaking` as it is
    /// said, the lamp's answer a second on; the notes of the next 4 s.
    fn greeted(room: &mut Room, line: &str, speaking: bool) -> Vec<String> {
        room.walk
            .moment
            .saw(room.at, room.walk.faces_in_view, speaking);
        room.walk.heard(line, room.at);
        room.at += S;
        room.walk.lamp_said(room.at);
        room.wait(4 * S, Some(NEAR_MIDDLE))
    }

    /// `LAMP_FACE_LEARN_LATER` (#7876): with the eyes knowing nobody, one
    /// face in view seen saying a greeting, the lamp asks "What should I
    /// call you?" once, as its own line, after its answer to the greeting;
    /// not again in that conversation, nor again that day. The answer gives
    /// the ask back; the save and its line are the speaker-bound route's
    /// (`remember_speaker`'s tests).
    #[test]
    fn with_nobody_known_one_face_greeting_is_asked_its_name_once() {
        let mut room = learning_later("learn-later-asked");
        assert_eq!(greeted(&mut room, "Hi lamp.", true), [learn_later::ASK]);
        assert_eq!(room.walk.kept().learn_later.unanswered, 1);
        assert!(room.walk.kept().learn_later.asked_at_unix_s.is_some());
        // Not twice in the conversation.
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        // A line alone decides nothing; the model's `remember_my_face` on
        // it is the answer, told by the mailbox, and gives the ask back.
        room.walk.heard("Walter.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.kept().learn_later.unanswered, 1);
        post(&room.walk.file, &json!({"learn_later": "answered"})).unwrap();
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.kept().learn_later.unanswered, 0);
        assert!(!room.walk.kept().learn_later.stopped);
        // Asked today: a new conversation that day is not asked.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        assert_eq!(greeted(&mut room, "Hello.", true), NONE);
        // A day on, asked again (the eyes still know nobody).
        room.wait(61 * S, Some(NEAR_MIDDLE));
        room.walk.desired.learn_later.asked_at_unix_s =
            Some(unix_ms() / 1_000 - learn_later::DAY_S);
        assert_eq!(greeted(&mut room, "Hello.", true), [learn_later::ASK]);
        // Someone known now: never.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        room.walk.desired.learn_later = learn_later::Kept::default();
        room.walk.learn_known = Some(Arc::new(std::sync::Mutex::new(Some(1))));
        assert_eq!(greeted(&mut room, "Hello.", true), NONE);
        // The eyes not answering yet: no.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        room.walk.learn_known = Some(Arc::new(std::sync::Mutex::new(None)));
        assert_eq!(greeted(&mut room, "Hello.", true), NONE);
    }

    /// Never with a second face in view, at the ask or since the
    /// conversation began; never with no face seen saying the greeting;
    /// never on a first line that is a task, nor mid-conversation.
    #[test]
    fn learn_later_is_never_asked_with_two_faces_unseen_or_mid_task() {
        let mut room = learning_later("learn-later-never");
        // Two faces at the ask.
        room.walk.faces_in_view = Some(2);
        assert_eq!(greeted(&mut room, "Hi lamp.", true), NONE);
        // A second face since the greeting, one again at the ask.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        room.walk.faces_in_view = Some(1);
        room.walk.heard("Hi lamp.", room.at);
        room.walk.moment.saw(room.at, Some(2), true);
        room.at += S;
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        // No face seen saying it (a TV, a voice off camera).
        room.wait(61 * S, Some(NEAR_MIDDLE));
        assert_eq!(greeted(&mut room, "Hi lamp.", false), NONE);
        // A task, not a greeting.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            greeted(&mut room, "Hi, set a timer for ten minutes.", true),
            NONE
        );
        // Mid-conversation: a greeting as its second line.
        room.walk.heard("Hello.", room.at);
        room.at += S;
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.walk.kept().learn_later, learn_later::Kept::default());
        // Then a plain greeting with one face: asked.
        room.wait(61 * S, Some(NEAR_MIDDLE));
        assert_eq!(greeted(&mut room, "Hi lamp.", true), [learn_later::ASK]);
    }

    /// Three asks left unanswered, on three days: never again. The model's
    /// decline of it (told by the mailbox), or "forget my face" at any time,
    /// stops it for good, kept in the file. No word of the line decides a
    /// decline: "I don't mind, call me Sam" stops nothing.
    #[test]
    fn learn_later_stops_after_three_unanswered_days_or_a_no() {
        let mut room = learning_later("learn-later-unanswered");
        for day in 0..3 {
            room.walk.desired.learn_later.asked_at_unix_s =
                (day > 0).then(|| unix_ms() / 1_000 - learn_later::DAY_S);
            assert_eq!(
                greeted(&mut room, "Hi lamp.", true),
                [learn_later::ASK],
                "day {day}"
            );
            room.wait(61 * S, Some(NEAR_MIDDLE));
        }
        assert_eq!(room.walk.kept().learn_later.unanswered, 3);
        room.walk.desired.learn_later.asked_at_unix_s =
            Some(unix_ms() / 1_000 - 30 * learn_later::DAY_S);
        assert_eq!(greeted(&mut room, "Hi lamp.", true), NONE);

        let mut room = learning_later("learn-later-dont-mind");
        assert_eq!(greeted(&mut room, "Hi lamp.", true), [learn_later::ASK]);
        room.walk.heard("I don't mind, call me Sam.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert!(!room.walk.kept().learn_later.stopped);

        for (name, answer, declined) in [
            ("learn-later-declined", "No, thanks.", true),
            ("learn-later-forget", "Forget my face.", false),
        ] {
            let mut room = learning_later(name);
            assert_eq!(greeted(&mut room, "Hi lamp.", true), [learn_later::ASK]);
            room.walk.heard(answer, room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            if declined {
                // The words alone stop nothing: the model's judgment does.
                assert!(!room.walk.kept().learn_later.stopped, "{answer}");
                post(&room.walk.file, &json!({"learn_later": "declined"})).unwrap();
                room.wait(S, Some(NEAR_MIDDLE));
            }
            assert!(room.walk.kept().learn_later.stopped, "{answer}");
            let file = std::fs::read_to_string(&room.walk.file)
                .unwrap()
                .replace([' ', '\n'], "");
            assert!(
                file.contains("\"learn_later\":{") && file.contains("\"stopped\":true"),
                "{answer}: kept in the file: {file}"
            );
            room.wait(61 * S, Some(NEAR_MIDDLE));
            room.walk.desired.learn_later.asked_at_unix_s =
                Some(unix_ms() / 1_000 - 2 * learn_later::DAY_S);
            assert_eq!(greeted(&mut room, "Hi lamp.", true), NONE, "{answer}");
        }
    }

    /// Any of the three switches off (`learn_later::switched`): never asked.
    #[test]
    fn learn_later_off_is_never_asked() {
        let mut room = learning_later("learn-later-off");
        room.walk.learn_later = false;
        assert_eq!(greeted(&mut room, "Hi lamp.", true), NONE);
        assert_eq!(room.walk.kept().learn_later, learn_later::Kept::default());
        for (learn, no_ask, speaker) in [
            (None, true, Some("on")),
            (Some("on"), false, Some("on")),
            (Some("on"), true, None),
        ] {
            assert!(!learn_later::switched(learn, no_ask, speaker));
        }
    }

    /// What a line is, for `lamp/did` (`LAMP_DID_VOICE`): the update's two
    /// lines are the update line, any other line of the walk is the walk's,
    /// and a line that is not begun leaves no moment.
    #[test]
    fn a_line_is_told_as_an_update_line_or_a_walk_line_and_only_when_begun() {
        use crate::did_voice::Moment;
        let mut room = Room::new("moment-of");
        assert_eq!(room.walk.moment_of(FIRST_UPDATE_LINE), Moment::UpdateLine);
        assert_eq!(
            room.walk.moment_of(FIRST_UPDATE_DONE_LINE),
            Moment::UpdateLine
        );
        assert!(matches!(
            room.walk.moment_of(FIRST_UPDATE_WAIT_LINE),
            Moment::Onboarding(_)
        ));
        // Nothing begun: no moment is kept.
        let quiet = 0;
        assert_eq!(
            room.walk
                .tick_line(room.at, quiet, false, false, Some(NEAR_MIDDLE), true),
            None
        );
        assert_eq!(room.walk.line_moment(), None);
    }

    /// Every fixed line the walk begins ("Say only this: ...") is its own
    /// line, said as written with no chat (#5999: the model reworded or
    /// refused the walk's lines, and scene A's face question was not said
    /// word for word). An "Ask exactly this" note, which tells the model
    /// how to take the answer, stays the model's.
    #[test]
    fn the_walks_fixed_lines_go_out_as_its_own_lines() {
        // As the coordinator begins them: `tick_line`, a quarter second apart.
        fn lines(room: &mut Room, for_us: u64) -> Vec<String> {
            let mut lines = Vec::new();
            let until = room.at + for_us;
            while room.at < until {
                room.walk.drain_storage_for_test(room.at);
                let quiet = room.at - room.said;
                if let Some(line) =
                    room.walk
                        .tick_line(room.at, quiet, true, false, Some(NEAR_MIDDLE), true)
                {
                    let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
                    if room.walk.bind_opener(boot, turn) {
                        room.walk
                            .invitation_finished(boot, turn, Delivery::Whole, room.at);
                    }
                    lines.push(line);
                    room.said = room.at;
                }
                room.at += S / 4;
            }
            lines
        }
        let own = |lines: &[String]| -> Vec<Option<String>> {
            lines
                .iter()
                .map(|line| own_words(line).map(str::to_owned))
                .collect()
        };
        let mut room = Room::new("fixed-lines-own");
        room.walk.face_kept = true;
        assert_eq!(
            own(&lines(&mut room, 7 * S)),
            [
                Some("Sit where you usually sit, and look at me.".to_owned()),
                Some("There you are. I can see you.".to_owned())
            ]
        );
        // "Ask exactly this": the model's, to take the name and read it back.
        assert_eq!(lines(&mut room, 20 * S), [WHO_NOTE]);
        room.walk.heard("My name is Walter.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Walter, did I get that right?");
        room.walk.heard("Yes. That's my name.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Yes, that's your name settled, then.");
        assert_eq!(
            own(&lines(&mut room, S)),
            [Some(
                "May I remember your face, so I know you next time?".to_owned()
            )]
        );
    }

    /// A Vietnamese owner hears the walk's own lines in Vietnamese: a fixed
    /// line is marked the walk's own only once said in the owner's language
    /// (`in_language`). One with no line in that language stays a note for
    /// the model to say in it, never an own line in English (the
    /// Reviewer-lead's P3 on #5777: exact text is not translated).
    #[test]
    fn a_vietnamese_owner_hears_the_walks_own_lines_in_vietnamese() {
        let mut room = Room::new("fixed-lines-own-vi");
        room.walk.language = Some(crate::language::Language::Vietnamese);
        room.walk.face_kept = true;
        let walk = |room: &mut Room, for_us: u64| {
            let mut lines = Vec::new();
            let until = room.at + for_us;
            while room.at < until {
                room.walk.drain_storage_for_test(room.at);
                let quiet = room.at - room.said;
                if let Some(line) =
                    room.walk
                        .tick_line(room.at, quiet, true, false, Some(NEAR_MIDDLE), true)
                {
                    let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
                    if room.walk.bind_opener(boot, turn) {
                        room.walk
                            .invitation_finished(boot, turn, Delivery::Whole, room.at);
                    }
                    lines.push(line);
                    room.said = room.at;
                }
                room.at += S / 4;
            }
            lines
        };
        let mut lines = walk(&mut room, 27 * S);
        room.walk.heard("Mình tên là Walter.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Walter, đúng không?");
        room.walk.heard("Vâng.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("Được rồi, Walter.");
        lines.extend(walk(&mut room, S));
        let face_ask = in_language::said(
            skill::FACE_ASK.to_owned(),
            Some(crate::language::Language::Vietnamese),
        );
        assert_eq!(
            lines.last().and_then(|line| own_words(line)),
            fixed_words(&face_ask)
        );
        // No face kept: the name-only line, which has no Vietnamese line.
        lines.extend(walk(&mut room, FACE_SAVE_WAIT_US + S));
        let name_only = lines
            .iter()
            .find(|line| line.contains("I'll remember your name"))
            .expect("the name-only line");
        assert_eq!(own_words(name_only), None, "{name_only}");
        // Every own line is said in Vietnamese, none in English.
        for line in &lines {
            if let Some(words) = own_words(line) {
                assert!(!words.is_ascii(), "{words}");
            }
        }
    }

    /// The walk's face question and its yes end the step once the face is
    /// saved, as the model's question did; and the model's own question,
    /// said first, is never asked again by the walk.
    #[test]
    fn the_face_question_is_asked_once_by_whoever_asks_first() {
        let mut room = Room::new("face-asked-then-saved");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("My name is Walter.", room.at);
        room.walk.heard("Yes.", room.at);
        assert_eq!(
            room.wait(START_QUIET_US + S, Some(NEAR_MIDDLE)),
            [skill::FACE_ASK]
        );
        room.walk.heard("Yes.", room.at);
        face_saved(&room.walk.file, Some("Walter"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // The model asked it, in pieces as the words come: never again.
        let mut room = Room::new("face-asked-by-model");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("My name is Walter.", room.at);
        room.walk.heard("Yes.", room.at);
        room.walk.lamp_said(room.at);
        room.walk.lamp_words("May I remember your face,");
        room.walk
            .lamp_words("May I remember your face, so I know you next time?");
        let notes = room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert!(
            !notes.iter().any(|note| note == skill::FACE_ASK),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// The walk's face question, in every language it speaks, is one the
    /// worker's setup save reads as the face question
    /// (`known_faces::asks_for_the_face`), so its yes runs the save with no
    /// model call (#5684).
    #[test]
    fn the_walks_face_question_is_the_one_the_worker_takes_a_yes_to() {
        let english = fixed_words(skill::FACE_ASK).expect("a fixed line");
        assert!(crate::known_faces::asks_for_the_face(english));
        let vietnamese = in_language::said(
            skill::FACE_ASK.to_owned(),
            Some(crate::language::Language::Vietnamese),
        );
        assert_ne!(vietnamese, skill::FACE_ASK);
        assert!(crate::known_faces::asks_for_the_face(
            fixed_words(&vietnamese).expect("a fixed line")
        ));
    }

    /// The Reviewer-lead's P2s on #3992: with a face to keep, a face no of
    /// any length keeps the name and ends it done after `FACE_SAVE_WAIT_US`
    /// plus quiet, never asking the name again; a yes with no face saved
    /// ends it done after `FACE_SAVE_WAIT_US`, not at the give-up.
    #[test]
    fn with_a_face_to_keep_a_no_or_no_save_still_ends_it_with_the_name() {
        for no in ["No, please don't.", "No thanks, I'd rather not."] {
            let mut room = Room::new("face-no");
            room.walk.face_kept = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("You can call me, Marie.", room.at);
            room.walk.heard("Yes.", room.at);
            room.wait(4 * S, Some(NEAR_MIDDLE));
            room.walk.heard(no, room.at);
            room.wait(FACE_SAVE_WAIT_US - S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), None, "{no}");
            assert!(
                room.walk.led.as_ref().is_some_and(|led| led.heard.name),
                "{no}"
            );
            room.wait(START_QUIET_US + 2 * S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{no}");
            let records = room.walk.take_records();
            assert!(
                !records
                    .iter()
                    .any(|line| line["kind"] == "onboarding_stopped"),
                "{no}: {records:?}"
            );
        }

        let mut room = Room::new("face-unsaved");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.heard("Sure.", room.at);
        room.wait(FACE_SAVE_WAIT_US - S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// #5931 (lamp-52e6, 10 Nov 07:44): after a reset the lamp sat folded,
    /// saw no face, and the walk waited for "Hey Lamp". Now it rises from
    /// its first tick, and with nobody in view by 20 s it invites once.
    #[test]
    fn a_walk_with_nobody_in_view_rises_and_invites_once() {
        let mut room = Room::new("invite");
        let start = room.at;
        assert!(room.wait(19 * S, None).is_empty());
        assert!(room.walk.rising(room.at));
        let invite = own_line(INVITE.to_owned());
        assert_eq!(room.wait(5 * S, None), std::slice::from_ref(&invite));
        // Its own line: the second route says these words, asking no chat.
        assert_eq!(
            own_words(&invite),
            Some("Hi! I'm your lamp. Come sit in front of me, and we'll get to know each other.")
        );
        assert_eq!(
            room.walk
                .records
                .iter()
                .filter(|record| record["kind"] == "onboarding_invite")
                .count(),
            1
        );
        // Never again this start; the head is held up to 80 s, then rests.
        assert!(room.wait(50 * S, None).is_empty());
        assert!(room.walk.rising(room.at));
        room.wait(start + RISE_US - room.at, None);
        assert!(!room.walk.rising(room.at));
        assert!(room.wait(60 * S, None).is_empty());
        // A face later opens the walk as before, with its intro.
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE))[0], SIT_NOTE);
        assert!(!room.walk.rising(room.at));
    }

    /// #5931: a face in view before 20 s opens the walk as before, with no
    /// invite, and the rise ends with the ask.
    #[test]
    fn a_face_before_the_invite_opens_the_walk_without_it() {
        let mut room = Room::new("no-invite");
        assert!(room.wait(10 * S, None).is_empty());
        assert!(room.walk.rising(room.at));
        assert_eq!(
            room.wait(8 * S, Some(NEAR_MIDDLE))[..2],
            [SIT_NOTE, SIT_DONE]
        );
        assert!(!room.walk.rising(room.at));
        assert!(
            !room
                .walk
                .records
                .iter()
                .any(|record| record["kind"] == "onboarding_invite")
        );
    }

    /// #4080: the step words follow the offered order: a step with no
    /// hardware is left out of the count, the intro says how many, and the
    /// last offered step is "Last step"; said in the owner's language too.
    #[test]
    fn the_step_words_count_only_the_offered_steps() {
        let mut room = Room::new("counted");
        room.walk.definition =
            Arc::new(skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap());
        room.walk.counted = true;
        room.walk.set_near_available(true);
        // No Controls on this walk's bus: touch is not offered.
        assert_eq!(room.walk.step_count(Step::WhereYouSit), Some((1, 3)));
        assert_eq!(room.walk.step_count(Step::WhoYouAre), Some((2, 3)));
        assert_eq!(room.walk.step_count(Step::Touch), None);
        assert_eq!(room.walk.step_count(Step::HowYouSound), Some((3, 3)));
        let opener = "(Say only this, nothing before or after it: \"Hi! I'm your lamp. Let's get to know each other. Three quick steps, just a few minutes. Step one: sit where you usually sit, and look at me.\")";
        assert_eq!(room.wait(4 * S, Some(SIDE)), [opener]);
        let said = in_language::said(
            opener.to_owned(),
            Some(crate::language::Language::Vietnamese),
        );
        assert!(
            said.contains("Có ba bước nhanh, chỉ vài phút thôi. Bước một: bạn ngồi"),
            "{said}"
        );
        report(&room.walk, "where_you_sit", "skipped");
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes[0], WHERE_YOU_SIT_SKIPPED);
        assert!(
            notes[1].contains("Ask exactly this: \"Step two: what should I call you?\""),
            "{notes:?}"
        );
        // With touch offered too, how you sound is still the last.
        let last = in_language::with_counter(
            NEAR_FIRST,
            in_language::Counter::Step {
                at: 4,
                of: 4,
                intro: false,
            },
        );
        assert!(
            last.contains("\"Last step: when you want me, start with 'Hey Lamp'."),
            "{last}"
        );
        let third = in_language::with_counter(
            TOUCH_NOTE,
            in_language::Counter::Step {
                at: 3,
                of: 4,
                intro: false,
            },
        );
        assert!(
            third.contains("\"Step three: pet the top of my head.\""),
            "{third}"
        );
    }

    /// #4080: a redo of one step says just that step, with no step word,
    /// and the walk's end says the name it knows.
    #[test]
    fn a_redo_of_one_step_says_it_without_a_step_word() {
        let mut room = Room::new("counted-redo");
        room.walk.definition = two_steps();
        room.walk.counted = true;
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.walk.drain_storage_for_test(room.at);
        room.walk.owed = None;
        room.walk.owed_after = None;
        room.walk.closing = None;
        room.walk.redo_step(Step::WhoYouAre, room.at);
        assert_eq!(room.walk.step_count(Step::WhoYouAre), None);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.desired.owner = Some("Mia".into());
        report(&room.walk, "who_you_are", "done");
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            notes.last().map(String::as_str),
            Some(
                "(Say only this, nothing before or after it: \"All done, Mia! You can add more skills in the Autonomous app. Now, ask me anything.\")"
            ),
            "{notes:?}"
        );
    }

    /// The reviewers' P1 on #5809: the owner's face forgotten after "who
    /// you are" ended and before the closing is said: the closing names
    /// nobody, never the forgotten name.
    #[test]
    fn a_face_forgotten_before_the_closing_leaves_its_name_out() {
        let mut room = Room::new("closing-forgotten");
        room.walk.definition = two_steps();
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk.desired.owner = Some("Mia".into());
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.walk.owed = None;
        room.walk.owed_after = None;
        face_forgotten(&room.walk.file);
        // Read while the lamp may not speak, so the closing waits.
        for _ in 0..50 {
            room.at += READ_EVERY_US;
            room.walk.drain_storage_for_test(room.at);
            room.walk
                .tick(room.at, START_QUIET_US, false, false, None, true);
            if room.walk.desired.owner.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(room.walk.desired.owner, None);
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes, [skill::PREFERENCES_DONE], "{notes:?}");
    }

    /// Reviewer-three's HOLD on #5809: "All done, Mia!" handed out but
    /// never played, then the owner's face forgotten: the closing said
    /// again names nobody, never the forgotten name.
    #[test]
    fn an_unsaid_closing_said_again_after_a_face_forgotten_leaves_its_name_out() {
        let mut room = Room::new("closing-unsaid-forgotten");
        room.walk.definition = two_steps();
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk.desired.owner = Some("Mia".into());
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.walk.owed = None;
        room.walk.owed_after = None;
        let mut said = None;
        for _ in 0..16 {
            room.at += S / 4;
            room.walk.drain_storage_for_test(room.at);
            said = room.walk.tick(
                room.at,
                START_QUIET_US,
                true,
                false,
                Some(NEAR_MIDDLE),
                true,
            );
            if said.is_some() {
                break;
            }
        }
        let said = said.expect("the closing is handed out");
        assert!(said.contains("Mia"), "{said}");
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
        assert!(room.walk.bind_opener(boot, turn));
        room.walk
            .invitation_finished(boot, turn, Delivery::Unsaid, room.at);
        face_forgotten(&room.walk.file);
        for _ in 0..50 {
            room.at += READ_EVERY_US;
            room.walk.drain_storage_for_test(room.at);
            room.walk
                .tick(room.at, START_QUIET_US, false, false, None, true);
            if room.walk.desired.owner.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(room.walk.desired.owner, None);
        room.said = room.at;
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes, [skill::PREFERENCES_DONE], "{notes:?}");
    }

    /// The two-step walk ended, its closing handed out but not yet played:
    /// the walk's end is not dated yet (#6353).
    fn closing_handed_out(name: &str) -> (Room, BootId, u64) {
        let mut room = Room::new(name);
        room.walk.definition = two_steps();
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.walk.owed = None;
        room.walk.owed_after = None;
        let mut said = None;
        for _ in 0..16 {
            room.at += S / 4;
            room.walk.drain_storage_for_test(room.at);
            said = room.walk.tick(
                room.at,
                START_QUIET_US,
                true,
                false,
                Some(NEAR_MIDDLE),
                true,
            );
            if said.is_some() {
                break;
            }
        }
        assert!(
            said.expect("the closing is handed out")
                .starts_with("(Say only this")
        );
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
        assert!(room.walk.bind_opener(boot, turn));
        assert_eq!(room.walk.desired.done_at_unix_ms, None);
        (room, boot, turn)
    }

    /// #6353, Mobile's ask 1: the walk's end (`onboarding.done`) is dated
    /// only once its closing line has played, never as the last step ends;
    /// one never played is said again first.
    #[test]
    fn the_walks_end_is_dated_once_its_closing_has_played() {
        let (mut room, boot, turn) = closing_handed_out("done-after-closing");
        room.walk
            .invitation_finished(boot, turn, Delivery::Unsaid, room.at);
        assert_eq!(room.walk.desired.done_at_unix_ms, None);
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(room.walk.desired.done_at_unix_ms.is_some());
        assert!(!room.walk.desired.done_waits_closing);
    }

    /// #6353: a closing cut by someone speaking ends the walk at the cut.
    #[test]
    fn a_cut_closing_ends_the_walk_at_the_cut() {
        let (mut room, boot, turn) = closing_handed_out("done-at-cut");
        room.walk
            .invitation_finished(boot, turn, Delivery::Cut, room.at);
        assert!(room.walk.desired.done_at_unix_ms.is_some());
    }

    /// The shipped skill cut to #5499's two-step walk (the order before
    /// #4080), so its end and last line stay tested.
    fn two_steps() -> Arc<skill::Definition> {
        let mut definition =
            skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap();
        definition.order = vec![Step::WhereYouSit, Step::WhoYouAre];
        Arc::new(definition)
    }

    /// #5499: once the two-step walk ends, its progress holds all nine
    /// steps, the seven out of its order `not_available`, so any
    /// lamp-update sees it over; none of them is ever offered again.
    #[test]
    fn a_two_step_walk_ended_keeps_all_nine_and_offers_no_parked_step() {
        let mut room = Room::new("two-steps-parked");
        room.walk.definition = two_steps();
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        assert_eq!(room.wait(S, None), [WHERE_YOU_SIT_SKIPPED]);
        assert_eq!(room.walk.kept().steps.len(), 1, "not before the end");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [skill::PREFERENCES_DONE]);
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
        for name in Step::IDS.iter().skip(2) {
            assert_eq!(
                room.walk.kept().steps[*name].outcome,
                Outcome::NotAvailable,
                "{name}"
            );
        }
        // A day on, as the re-offers count it: nothing is offered.
        for kept in room.walk.desired.steps.values_mut() {
            kept.at_unix_s = 0;
            kept.offered_at_unix_s = Some(0);
        }
        assert_eq!(room.walk.next_step(), None);
        // Nor redone or reported by the model: a step out of the order is
        // refused, its outcome kept. With the skill installed, the model is
        // told so, never "ok" (the Reviewer-lead's P3 on #5521); unread, the
        // runner still refuses it.
        let redo = ToolCall {
            id: "r".into(),
            name: REDO.into(),
            args: json!({"step": "touch"}),
        };
        let order = room.walk.definition.order.clone();
        let (told, answered) = run_in(&room.walk.file, &redo, Some(&order));
        assert!(answered);
        assert!(told["error"].is_string(), "{told}");
        assert!(told.get("ok").is_none(), "{told}");
        assert!(run_in(&room.walk.file, &redo, None).1);
        let unnamed = ToolCall {
            args: json!({}),
            ..redo.clone()
        };
        let told = run_in(&room.walk.file, &unnamed, Some(&order)).0;
        assert!(
            told["error"]
                .as_str()
                .is_some_and(|error| error.ends_with("The steps are: where_you_sit, who_you_are.")),
            "{told}"
        );
        report(&room.walk, "touch", "skipped");
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::NotAvailable));
        assert_eq!(room.walk.kept().steps.len(), Step::IDS.len());
    }

    /// El's P3 on #5521: a lamp that ended both steps of the order on a
    /// build that kept only those two gets the seven parked at load, so
    /// lamp-update's wait for all nine sees the walk over without another
    /// step ending.
    #[test]
    fn a_two_step_walk_ended_before_parking_is_filled_at_load() {
        let mut room = Room::new("two-steps-parked-at-load");
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk
            .finish(Step::WhoYouAre, Outcome::Skipped, None, room.at);
        room.walk.drain_storage_for_test(room.at);
        assert_eq!(
            room.walk.kept().steps.len(),
            2,
            "the nine-step fixture parks nothing"
        );
        let mut again = Onboarding::at(room.walk.file.clone());
        again.definition = two_steps();
        // Loaded again under the two-step order, as a restart on this build.
        again.initialized = false;
        again.drain_storage_for_test(0);
        assert_eq!(again.kept().steps.len(), Step::IDS.len());
        for name in Step::IDS.iter().skip(2) {
            assert_eq!(
                again.kept().steps[*name].outcome,
                Outcome::NotAvailable,
                "{name}"
            );
        }
        assert_eq!(again.kept().steps["who_you_are"].outcome, Outcome::Skipped);
        // Written, so the next load reads all nine from the file.
        assert_eq!(
            Onboarding::at(room.walk.file.clone()).kept().steps.len(),
            Step::IDS.len()
        );
    }

    /// #5499: in the two-step walk, "who you are" ended with the name only
    /// still says the walk's last line, after its own.
    #[test]
    fn the_two_step_walk_ended_name_only_still_says_the_last_line() {
        let mut room = Room::new("two-steps-name-only");
        room.walk.definition = two_steps();
        room.walk.face_kept = true;
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
        room.walk
            .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
        room.walk.name_only(false, Vec::new());
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            [skill::NAME_ONLY, skill::PREFERENCES_DONE]
        );
    }

    /// The Reviewer-lead's P2 on #5521: the walk's last line is said once
    /// per walk. The face asked for once more leads "who you are" again;
    /// its end, a no or a face saved, says nothing more.
    #[test]
    fn the_two_step_walk_says_its_last_line_once_after_the_face_asked_again() {
        for saved in [false, true] {
            let mut room = Room::new("two-steps-last-line-once");
            room.walk.definition = two_steps();
            room.walk.face_kept = true;
            room.walk
                .finish(Step::WhereYouSit, Outcome::Done, None, room.at);
            room.walk
                .finish(Step::WhoYouAre, Outcome::Done, None, room.at);
            room.walk.name_only(false, Vec::new());
            assert_eq!(
                room.wait(4 * S, Some(NEAR_MIDDLE)),
                [skill::NAME_ONLY, skill::PREFERENCES_DONE]
            );
            back_date(&mut room, 1_801);
            assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
            if saved {
                face_saved(&room.walk.file, Some("Marie"));
            } else {
                room.walk.heard("No thanks.", room.at);
            }
            assert_eq!(
                room.wait(
                    FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                    Some(NEAR_MIDDLE)
                ),
                NONE,
                "saved: {saved}"
            );
            assert!(!room.walk.leading(), "saved: {saved}");
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        }
    }

    /// lamp-52e6 on 6 Nov 13:45 (stable 10467, a redo): the name heard, the
    /// face already known, so the model asked no face and none was saved;
    /// the walk waited on a save that never came. The face wait runs from
    /// the name: done, the name only, then the walk's last line.
    #[test]
    fn a_redo_with_a_face_already_known_ends_on_the_name_and_says_the_last_line() {
        let mut room = Room::new("redo-face-known");
        room.walk.definition = two_steps();
        room.walk.face_kept = true;
        room.wait(S, Some(NEAR_MIDDLE));
        let redo = ToolCall {
            id: "r".into(),
            name: REDO.into(),
            args: json!({"step": REDO_ALL}),
        };
        assert!(run(&room.walk.file, &redo).1);
        let said = room.wait(7 * S, Some(NEAR_MIDDLE));
        assert_eq!(said.last().map(String::as_str), Some(SIT_DONE), "{said:?}");
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.lamp_said(room.at);
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        assert_eq!(
            room.wait(NAME_WAIT_US + START_QUIET_US + 2 * S, Some(NEAR_MIDDLE)),
            [skill::NAME_ONLY, skill::PREFERENCES_DONE]
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// The Reviewer-lead's P2 on #3992: "No, it's Mary." after a name
    /// corrects the name; it is not the face's no.
    #[test]
    fn with_a_face_to_keep_a_no_with_a_name_corrects_it_and_waits() {
        let mut room = Room::new("face-no-name");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.heard("No, it's Mary.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        assert!(room.walk.led.as_ref().is_some_and(|led| led.heard.name));
        room.walk.heard("Yes.", room.at);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// The Reviewer-lead's P2 on #3992: with a face to keep, a no to
    /// "Marie, right?" doesn't end the step before the face is asked; the
    /// new name, its yes and the save end it, and only the save.
    #[test]
    fn with_a_face_to_keep_a_no_to_the_name_waits_for_a_new_name_and_the_face() {
        let mut room = Room::new("face-name-no");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.heard("No.", room.at);
        room.wait(3 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.walk.heard("Call me Mary.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk.heard("Yes.", room.at);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// The Reviewer-lead's P2 on #3992: the wait runs from the latest yes,
    /// so a face saved 12 s after the face's yes, 18 s after the name's,
    /// still ends the step, and nothing ends it before.
    #[test]
    fn with_a_face_to_keep_the_wait_runs_from_the_latest_yes() {
        let mut room = Room::new("face-two-yes");
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.heard("Yes.", room.at);
        room.wait(6 * S, Some(NEAR_MIDDLE));
        room.walk.heard("Sure.", room.at);
        room.wait(12 * S - S / 4, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        face_saved(&room.walk.file, None);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_face_saved"),
            "{records:?}"
        );
    }

    /// A room at "who you are" on a lamp that keeps faces, its name heard.
    fn named_with_a_face(name: &str) -> Room {
        let mut room = Room::new(name);
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room
    }

    /// #5139 fix 1 (a tester's lamp-0c4e, 3 Nov): a question with "okay" in
    /// it was the yes to "May I remember your face?", the wait ran out and
    /// no face was kept. Only a short, firm answer that asks nothing is the
    /// yes, as the hello's is; a real yes after the question still is.
    #[test]
    fn with_a_face_to_keep_a_question_is_no_yes_to_the_face() {
        for question in [
            "Okay, but what will you do with my face?",
            "Okay?",
            "Sure, but where is it kept?",
            "Okay, so I guess you could do that then",
        ] {
            let mut room = named_with_a_face("face-question");
            room.walk.heard(question, room.at);
            room.wait(
                FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                Some(NEAR_MIDDLE),
            );
            assert_eq!(room.outcome(Step::WhoYouAre), None, "{question}");
            assert!(
                room.walk
                    .led
                    .as_ref()
                    .is_some_and(|led| led.heard.face_answered_us.is_none()),
                "{question}"
            );
            room.walk.heard("Yes, go ahead.", room.at);
            room.wait(5 * S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), None, "{question}");
            face_saved(&room.walk.file, Some("Marie"));
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Done),
                "{question}"
            );
            assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
        }
        // Without a face to keep, a question is no yes to the name either.
        let mut room = Room::new("name-question");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("You can call me, Marie.", room.at);
        room.walk.heard("Okay, is that how you say it?", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.walk.heard("Yes.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// #5139 fix 2 (a tester's lamp-0c4e, 3 Nov): the face wait ran from
    /// the name's yes and closed the step while the lamp's own "Shall I?"
    /// was still waiting for its answer. It runs from the lamp's latest
    /// words too.
    #[test]
    fn with_a_face_to_keep_the_wait_runs_from_the_lamps_latest_words() {
        let mut room = named_with_a_face("face-lamp-last");
        // "Marie, right?" "Yes."
        room.walk.heard("Yes.", room.at);
        room.wait(10 * S, Some(NEAR_MIDDLE));
        // "May I remember your face, so I know you next time? Shall I?"
        room.walk.lamp_said(room.at);
        room.wait(FACE_SAVE_WAIT_US - S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.walk.heard("Yes.", room.at);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Marie"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
        assert!(!room.walk.kept().face_again);

        // Unanswered, it still ends with the name only, from the lamp's
        // last words, once quiet.
        let mut room = named_with_a_face("face-lamp-unanswered");
        room.walk.heard("Yes.", room.at);
        room.wait(10 * S, Some(NEAR_MIDDLE));
        room.walk.lamp_said(room.at);
        room.wait(FACE_SAVE_WAIT_US - S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// The Reviewer-lead's P1 on #5415, as Fifth's run A traced it (5 Nov):
    /// "Yes, please." to the face question, the save refused for the
    /// read-back and held, the lamp's read-back, and its yes 28 s on, past
    /// the face wait. The step stays open while the save is held, so that
    /// yes still saves at setup; held with no yes, it ends done with the
    /// name only once the hold is over.
    #[test]
    fn a_held_face_save_keeps_who_you_are_open_for_the_read_backs_yes() {
        let mut room = named_with_a_face("face-held");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_held(&room.walk.file);
        // "Your name is Marie. Have I got that right?"
        room.walk.lamp_said(room.at);
        room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(room.outcome(Step::WhoYouAre), None, "held: still open");
        room.walk.heard("Yes.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Marie"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
        assert!(!room.walk.kept().face_again);

        // Held and never answered: the hold bounds it, the name only.
        let mut room = named_with_a_face("face-held-unanswered");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_held(&room.walk.file);
        room.walk.lamp_said(room.at);
        room.wait(FACE_SAVE_HELD_US - 4 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.wait(FACE_SAVE_WAIT_US, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert!(room.walk.kept().owner.is_none());

        // Let go before its yes (a correction, the hold run out in the
        // voice): the face wait ends it again (the Reviewer-lead's P3).
        let mut room = named_with_a_face("face-held-let-go");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_held(&room.walk.file);
        room.walk.lamp_said(room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_let_go(&room.walk.file);
        room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // The model's own done while the save is held waits for it: the
        // yes still saves the face, and the owner is kept (the
        // Reviewer-lead's P3).
        let mut room = named_with_a_face("face-held-model-done");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_held(&room.walk.file);
        room.walk.lamp_said(room.at);
        post(
            &room.walk.file,
            &json!({"step": "who_you_are", "outcome": "done"}),
        )
        .unwrap();
        room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(room.outcome(Step::WhoYouAre), None, "the done waits");
        face_saved(&room.walk.file, Some("Marie"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
        // ...and with no yes, it ends done once the hold is over.
        let mut room = named_with_a_face("face-held-model-done-unanswered");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_save_held(&room.walk.file);
        post(
            &room.walk.file,
            &json!({"step": "who_you_are", "outcome": "done"}),
        )
        .unwrap();
        room.wait(FACE_SAVE_HELD_US - 4 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        room.wait(6 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // Without the hold, the same wait ends it before the yes (the
        // failure Fifth traced).
        let mut room = named_with_a_face("face-not-held");
        room.walk.heard("Yes, please.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk.lamp_said(room.at);
        room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
    }

    /// #5139 (b), Fifth's row 6 on 10441 (Queue #5385): hold at 08:02:29,
    /// let go at 08:02:39, the lamp's "Look toward me and say it again" ten
    /// seconds on, and the step closed 08:02:49 + 15 s, about 25 s after the
    /// let-go. It closes within [`LET_GO_CLOSE_US`] of the let-go, still
    /// only once the room is quiet; a yes to the retry gets its full wait.
    #[test]
    fn a_let_go_face_save_closes_who_you_are_within_20_s() {
        let fifths = |name: &str| {
            let mut room = named_with_a_face(name);
            room.walk.heard("Yes, please.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            face_save_held(&room.walk.file);
            room.walk.lamp_said(room.at);
            room.wait(10 * S, Some(NEAR_MIDDLE));
            // The hold let go as the lamp answers a correction.
            face_save_let_go(&room.walk.file);
            room.walk.lamp_said(room.at);
            room.said = room.at;
            let dropped = room.at;
            room.wait(10 * S, Some(NEAR_MIDDLE));
            // "Look toward me and say it again", about 3 s long.
            for _ in 0..3 {
                room.walk.lamp_said(room.at);
                room.said = room.at;
                room.wait(S, Some(NEAR_MIDDLE));
            }
            (room, dropped)
        };

        // Nobody answers: done, the name only, by the drop + 20 s.
        let (mut room, dropped) = fifths("face-let-go-fifth");
        room.wait(dropped + 20 * S - room.at - S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None, "the retry is real");
        room.wait(S + S / 4, Some(NEAR_MIDDLE));
        assert_eq!(
            room.outcome(Step::WhoYouAre),
            Some(Outcome::Done),
            "closed by the drop + 20 s"
        );
        assert!(room.walk.kept().owner.is_none());

        // Someone talking at the bound is not cut off: it closes once
        // the room has been quiet for the short bar.
        let (mut room, dropped) = fifths("face-let-go-talking");
        room.wait(dropped + 19 * S - room.at, Some(NEAR_MIDDLE));
        room.said = room.at;
        room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None, "mid-sentence");
        room.wait(START_QUIET_US, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // A yes to the retry is answered: the face wait runs from it, and
        // the save it brings is kept.
        let (mut room, dropped) = fifths("face-let-go-yes");
        room.walk.heard("Yes.", room.at);
        room.wait(dropped + 20 * S - room.at + 2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), None, "the yes waits");
        face_saved(&room.walk.file, Some("Marie"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
    }

    /// #5139 fix 3 (a tester's lamp-0c4e, 3 Nov): "who you are" done with
    /// the name only, by the wait, the give-up or the model's report, says
    /// that what the lamp remembers waits for a face; on a lamp that keeps
    /// none, nothing is said.
    #[test]
    fn a_name_only_end_says_memory_waits_for_a_face() {
        let mut room = named_with_a_face("name-only-wait");
        room.walk.heard("No thanks, I'd rather not.", room.at);
        let notes = room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        // Said at the step's end, before the next step is asked.
        assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE]);
        assert!(room.walk.kept().face_again);

        let mut room = named_with_a_face("name-only-report");
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::NAME_ONLY]);
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert!(room.walk.kept().face_again);

        let mut room = named_with_a_face("name-only-give-up");
        let notes = room.wait(STEP_GIVE_UP_US + S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(notes.first().map(String::as_str), Some(skill::NAME_ONLY));
        assert!(room.walk.kept().face_again);

        // A face saved says none of it.
        let mut room = named_with_a_face("name-only-saved");
        face_saved(&room.walk.file, Some("Marie"));
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), NONE);
        assert!(!room.walk.kept().face_again);

        // No face to keep: the name is all there is, and nothing is said.
        let mut room = Room::new("name-only-no-eyes");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert!(!room.walk.kept().face_again);
    }

    /// #5669: "who you are" on a lamp that keeps faces, the name told and
    /// the lamp's read-back of it said as the coordinator gives it: the line
    /// so far, again longer as it comes.
    fn read_back_asked(name: &str) -> Room {
        let mut room = Room::new(name);
        room.walk.face_kept = true;
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.heard("My name is Walter.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk.lamp_words("Walter, did I get ");
        room.walk.lamp_words("Walter, did I get that right?");
        room.walk.lamp_said(room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room
    }

    /// #5669, played on a lamp: a no to the read-back takes the name back.
    /// The step never ends done with it: no "Got your name", none of its
    /// ids kept for the face asked once more; it ends `later`, offered again
    /// after the walk.
    #[test]
    fn a_no_to_the_read_back_takes_the_name_back() {
        let mut room = read_back_asked("read-back-no");
        room.walk.heard("No. That's not right.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk
            .lamp_words("Sorry about that. What should I call you?");
        room.walk.lamp_said(room.at);
        let notes = room.wait(STEP_GIVE_UP_US + S, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::NAME_ONLY),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Later));
        assert!(!room.walk.kept().face_again);
        assert!(room.walk.kept().face_again_names.is_empty());
        assert!(
            notes.iter().any(|note| note == PREFERENCES_NOTE),
            "{notes:?}"
        );

        // A no that spells the refused name takes it back as a plain no
        // does (the Reviewer-lead's P2 on #6446: "not" was read as the name
        // said first, so the letters kept Walter).
        for (at, answer) in ["No, it's not W A L T E R.", "Nope, not W A L T E R."]
            .into_iter()
            .enumerate()
        {
            let mut room = read_back_asked(&format!("read-back-no-spelled-{at}"));
            room.walk.heard(answer, room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk
                .lamp_words("Sorry about that. What should I call you?");
            room.walk.lamp_said(room.at);
            let notes = room.wait(STEP_GIVE_UP_US + S, Some(NEAR_MIDDLE));
            assert!(
                !notes.iter().any(|note| note == skill::NAME_ONLY),
                "{answer}: {notes:?}"
            );
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Later),
                "{answer}"
            );
            assert!(room.walk.kept().face_again_names.is_empty(), "{answer}");
        }

        // A corrected name, read back and said yes to, is the one kept
        // ("Not perfect, it's Wally." and "That's Wally.": Jarvis's table
        // on #5677).
        for (at, (answer, name)) in [
            ("No, it's Mary.", "Mary"),
            ("Not perfect, it's Wally.", "Wally"),
            ("That's Wally.", "Wally"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = read_back_asked(&format!("read-back-corrected-{at}"));
            room.walk.heard(answer, room.at);
            room.walk
                .lamp_words(&format!("{name}, did I get that right?"));
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("Yes.", room.at);
            let notes = room.wait(
                FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                Some(NEAR_MIDDLE),
            );
            // No face question said by the model: the walk asks it (#5931).
            assert_eq!(
                notes,
                [skill::FACE_ASK, skill::NAME_ONLY, PREFERENCES_NOTE],
                "{answer}"
            );
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Done),
                "{answer}"
            );
            assert_eq!(
                room.walk.kept().face_again_names,
                [lamp_msgs::known::person_id(&name.to_lowercase())],
                "{answer}"
            );
        }
    }

    /// #5669, played on a lamp: the read-back never answered is no yes. By
    /// the wait, the give-up or the model's done, the step ends `later`,
    /// with nothing said about the name.
    #[test]
    fn a_read_back_never_answered_is_no_name_known() {
        let mut room = read_back_asked("read-back-silence");
        let notes = room.wait(STEP_GIVE_UP_US + S, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::NAME_ONLY),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Later));
        assert!(!room.walk.kept().face_again);
        assert!(room.walk.kept().face_again_names.is_empty());

        let mut room = read_back_asked("read-back-silence-report");
        report(&room.walk, "who_you_are", "done");
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::NAME_ONLY),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Later));
        assert!(!room.walk.kept().face_again);
    }

    /// #5669: a yes to the read-back keeps the walk as it was: the face
    /// saved ends it done and keeps the owner; no face saved ends it done
    /// with the name only, said so.
    #[test]
    fn a_yes_to_the_read_back_keeps_the_name() {
        let mut room = read_back_asked("read-back-yes-saved");
        room.walk.heard("Yes. That's my name.", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Walter"));
        let notes = room.wait(S, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::NAME_ONLY),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Walter"));
        assert!(!room.walk.kept().face_again);

        let mut room = read_back_asked("read-back-yes-unsaved");
        room.walk.heard("Yes. That's my name.", room.at);
        room.walk
            .lamp_words("May I remember your face, so I know you next time?");
        room.walk.lamp_said(room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk.heard("No thanks.", room.at);
        let notes = room.wait(
            FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
            Some(NEAR_MIDDLE),
        );
        assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(
            room.walk.kept().face_again_names,
            [lamp_msgs::known::person_id("walter")]
        );
    }

    /// #5669 (the first builder's P2 and the Reviewer-lead's P3 on #5677):
    /// the answers to a read-back are never a name, and "That's Mary." is a
    /// name told as "It's Mary." is.
    #[test]
    fn answers_to_the_read_back_are_no_name_and_thats_leads_one() {
        for line in [
            "That's it.",
            "That's me.",
            "That's my name.",
            "That's great.",
            "You did.",
            "You got it.",
            "Got it.",
            "That's wrong.",
            // Jarvis's P2s on #5677: "that's" leads a name only when a
            // capital follows, and the no words are no name.
            "That's awful.",
            "That's a shame.",
            "That's funny.",
            "That's a good question.",
            "That's so wrong.",
            "Uh-uh.",
            "Mm-mm.",
            "Nuh-uh.",
        ] {
            assert_eq!(name_told(line), None, "{line}");
        }
        assert_eq!(name_told("That's Mary."), Some("mary".into()));
        assert_eq!(name_told("It's Mary."), Some("mary".into()));
        assert_eq!(name_told("That's Walter."), Some("walter".into()));
        assert_eq!(name_told("That's Wally."), Some("wally".into()));
        assert_eq!(name_told("That's close, it's Wally."), Some("wally".into()));
        assert!(refuses(&words_of("That's so wrong.")));
        for no in ["Uh-uh.", "Mm-mm.", "Nuh-uh."] {
            assert!(refuses(&words_of(no)), "{no}");
            assert!(!agrees(&words_of(no), &[]), "{no}");
        }
    }

    /// #5669 (the first builder's P2 on #5677): the common answers to the
    /// read-back are a yes to it, never a new name: each keeps Walter's
    /// ids and ends done with the name only after the face's no.
    #[test]
    fn the_common_answers_to_the_read_back_confirm_the_name() {
        for (at, answer) in [
            "Yes.",
            "Yup.",
            "Exactly.",
            "Uh-huh.",
            "Perfect.",
            "That's it.",
            "You did.",
            "You got it.",
            "That's me.",
            "Mm-hmm.",
            // Jarvis's table on #5677.
            "That's right.",
            "That's correct.",
            "That's perfect.",
            "You got it!",
            "Yep, that's me.",
            "Exactly right.",
            "Yes, that's it.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = read_back_asked(&format!("common-{at}"));
            room.walk.heard(answer, room.at);
            room.walk
                .lamp_words("May I remember your face, so I know you next time?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("No thanks.", room.at);
            let notes = room.wait(
                FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                Some(NEAR_MIDDLE),
            );
            assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE], "{answer}");
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Done),
                "{answer}"
            );
            assert_eq!(
                room.walk.kept().face_again_names,
                [lamp_msgs::known::person_id("walter")],
                "{answer}"
            );
        }
    }

    /// #5669 (Reviewer's P2 on #5677): a name spelled after a no to the
    /// read-back, read back again and said yes to, is known: the face saved
    /// ends the step done with the owner; no face saved, done with the name
    /// only, as a first yes does.
    #[test]
    fn a_spelled_name_after_a_no_read_back_and_yes_keeps_the_name() {
        fn spelled_and_confirmed(name: &str) -> Room {
            let mut room = read_back_asked(name);
            room.walk.heard("No.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words("Sorry! Could you spell it for me?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("W A L T E R.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words("Walter, did I get it right?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("Yes.", room.at);
            room
        }

        let mut room = spelled_and_confirmed("spelled-yes-saved");
        room.wait(2 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Walter"));
        let notes = room.wait(S, Some(NEAR_MIDDLE));
        assert!(
            !notes.iter().any(|note| note == skill::NAME_ONLY),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Walter"));

        let mut room = spelled_and_confirmed("spelled-yes-unsaved");
        room.walk
            .lamp_words("May I remember your face, so I know you next time?");
        room.walk.lamp_said(room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        room.walk.heard("No thanks.", room.at);
        report(&room.walk, "who_you_are", "done");
        let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(
            room.walk.kept().face_again_names,
            [lamp_msgs::known::person_id("walter")]
        );
    }

    /// #5669 (Reviewer's P2 on #5677): only the read-back's own form, the
    /// name and then "did I get that right?", is the read-back. Another
    /// question holding the name, said no to, neither takes the name back
    /// nor leaves it unconfirmed: the step ends as a name never read back
    /// does, done with the name only.
    #[test]
    fn a_question_holding_the_name_is_not_the_read_back() {
        for (name, refused) in [("short-for-done", false), ("short-for-face-no", true)] {
            let mut room = Room::new(name);
            room.walk.face_kept = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("My name is Walter.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk
                .lamp_words("Walter, lovely! Is that short for anything?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("No.", room.at);
            let notes = if refused {
                room.walk
                    .lamp_words("May I remember your face, so I know you next time?");
                room.walk.lamp_said(room.at);
                room.wait(2 * S, Some(NEAR_MIDDLE));
                room.walk.heard("No thanks.", room.at);
                room.wait(
                    FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                    Some(NEAR_MIDDLE),
                )
            } else {
                room.wait(2 * S, Some(NEAR_MIDDLE));
                report(&room.walk, "who_you_are", "done");
                room.wait(4 * S, Some(NEAR_MIDDLE))
            };
            assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE], "{name}");
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{name}");
            assert_eq!(
                room.walk.kept().face_again_names,
                [lamp_msgs::known::person_id("walter")],
                "{name}"
            );
        }
    }

    /// #5669 (the Reviewer-lead's and Jarvis's P2s on #5677): the
    /// read-back is any question holding the person's name that asks if it
    /// is right, in whatever words; another question holding the name, or
    /// the face question, is not.
    #[test]
    fn the_read_back_is_any_question_asking_if_the_name_is_right() {
        for lamp in [
            "Walter, did I get that right?",
            "Oh, sure — Walter, did I get that right?",
            "Did I get that right, Walter?",
            "Walter? Did I get that right?",
            "Have I got that right, Walter?",
            "Is it Walter?",
            "Did I get Walter right?",
            "Walter, is that right?",
            "Walter, is that correct?",
            "Before I look: Walter. Is that the name you want me to know you by?",
            "Walter. Sorry, did I get it right this time?",
            "W-A-L-T-E-R, did I get that right?",
            "Walter, right?",
            "So it's Walter, correct?",
            "Is it Walter? Is that right?",
            "Did I hear that right, Walter?",
            "Am I saying it right, Walter?",
            "Did I hear you correctly, Walter?",
        ] {
            assert!(is_read_back("walter", lamp), "{lamp}");
        }
        for lamp in [
            "Walter, lovely! Is that short for anything?",
            "Walter, may I remember your face, so I know you next time?",
            "Did I get that right?",
            "Mary, did I get that right?",
            "Walter, is it okay if I take a look at you?",
            "Got it, Walter.",
            // Jarvis's P2 at 651c9dba: a cue word outside the asking.
            "All right, Walter! Is that short for anything?",
            "Right, Walter. Is that short for anything?",
            "Walter, may I take a look at you? Is that all right?",
            "Walter, are you sitting right in front of me?",
            "Walter. Is that the name of someone in your family?",
            "Walter. Is that your name or a nickname?",
            "Walter, what's the correct way to say it?",
            // The sentence split (the Reviewer-lead's P3 on #5677): the
            // first sentence's "got … right" is not the asking one's.
            "Got it, all right. Is that short for anything, Walter?",
            // Jarvis's P2 at d76f2960: "get"/"got" and a "right" further on.
            "Got it, Walter, are you sitting right in front of me?",
            "Got it, Walter, shall we get started right away?",
            "Got it, Walter, may I take a look at you, is that all right?",
            "Walter, let me get this right: do you want to sit there?",
            // Only the asking sentence is read (the Reviewer-lead's P3 on
            // #5677): its "got that right" is in the sentence before.
            "I got that right, Walter. Is that short for anything?",
            // Jarvis's P3s on #5677: a ':' ends a sentence, and "right
            // here", "right away", … is no "right".
            "Let me say it right away, Walter: is that short for anything?",
            "Walter, I got you right here, shall we start?",
        ] {
            assert!(!is_read_back("walter", lamp), "{lamp}");
        }
    }

    /// #5669 (Jarvis's P2s on #5677): after a no and a spelling, the yes to
    /// the read-back confirms the person's own name in any of the model's
    /// wordings, and the name kept is always the one they told, never a
    /// word of the lamp's ("Sorry") nor the letters read back.
    #[test]
    fn a_spelled_name_read_back_in_any_words_is_the_one_kept() {
        for (name, read_back) in [
            ("any-form-have-i", "Have I got that right, Walter?"),
            ("any-form-is-it", "Is it Walter?"),
            (
                "any-form-row-2",
                "Before I look: Walter. Is that the name you want me to know you by?",
            ),
            (
                "any-form-sorry",
                "Walter. Sorry, did I get it right this time?",
            ),
            ("any-form-letters", "W-A-L-T-E-R, did I get that right?"),
        ] {
            let mut room = read_back_asked(name);
            room.walk.heard("No. That's not right.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words("Sorry! Could you spell it for me?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("W a l t e r.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words(read_back);
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("Yes.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk
                .lamp_words("May I remember your face, so I know you next time?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("No thanks.", room.at);
            report(&room.walk, "who_you_are", "done");
            let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
            assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE], "{name}");
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{name}");
            assert_eq!(
                room.walk.kept().face_again_names,
                [lamp_msgs::known::person_id("walter")],
                "{name}"
            );
        }
    }

    /// #5580 with #5669 (Jarvis's P1 on #5695): the spelled-name note and
    /// the read-back read a spelled name with one reader
    /// ([`spelled_name_in`]), so they never disagree. His seven lines and
    /// the "Sorry, it's" / "No, it's" leads, each played as "My name is
    /// Water." → the read-back → "No." → "Could you spell it?" → the line →
    /// the note's own read-back → "Yes." → "No thanks.": the step ends done
    /// with the name the note dictated, and only its ids.
    #[test]
    fn the_note_and_the_read_back_read_one_spelled_name() {
        for (at, line, name) in [
            (0, "W a l t e r.", "Walter"),
            (1, "It's W, A, L, T, E, R.", "Walter"),
            (2, "It's spelled W A L T E R.", "Walter"),
            (3, "My name is Walter, W-A-L-T-E-R.", "Walter"),
            (4, "Walter, W A L T E R.", "Walter"),
            (5, "That's spelled W, A, L, T, E, R.", "Walter"),
            (6, "Jane, J A Y N E.", "Jayne"),
            (7, "Sorry, it's W A L T E R.", "Walter"),
            (8, "No, it's W A L T E R.", "Walter"),
        ] {
            let note = spelled_name_note(line, false, None, || true)
                .unwrap_or_else(|| panic!("no note: {line}"));
            let read_back = note
                .split_once("only this: \"")
                .and_then(|(_, rest)| rest.split_once("\" Never"))
                .map(|(read_back, _)| read_back.to_owned())
                .unwrap_or_else(|| panic!("{note}"));
            assert_eq!(
                read_back,
                format!("{name}, did I get that right?"),
                "{line}"
            );
            let mut room = Room::new(&format!("pair-{at}"));
            room.walk.face_kept = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("My name is Water.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words("Water, did I get that right?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("No.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words("Sorry! Could you spell it?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard(line, room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words(&read_back);
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("Yes.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk
                .lamp_words("May I remember your face, so I know you next time?");
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard("No thanks.", room.at);
            report(&room.walk, "who_you_are", "done");
            let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
            assert_eq!(notes, [skill::NAME_ONLY, PREFERENCES_NOTE], "{line}");
            assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done), "{line}");
            assert_eq!(
                room.walk.kept().face_again_names,
                [lamp_msgs::known::person_id(&name.to_lowercase())],
                "{line}"
            );
        }
    }

    /// #5669 (the Reviewer-lead's P2 on #5677): a no to the read-back in
    /// the skill's own `who_confirm` form, or with the ask as its own
    /// sentence, takes the name back as the first form does: the model's
    /// done then ends the step `later`, never done with the name.
    #[test]
    fn a_no_to_the_read_back_in_every_form_takes_the_name_back() {
        for (name, read_back, answer) in [
            (
                "read-back-after",
                "Did I get that right, Walter?",
                "No. That's not right.",
            ),
            (
                "read-back-own-sentence",
                "Walter? Did I get that right?",
                "No. That's not right.",
            ),
            // The read-back's yes phrases inside a no (the Reviewer-lead's
            // P2 on #5677).
            (
                "read-back-got-it-wrong",
                "Walter, did I get that right?",
                "You got it wrong.",
            ),
            (
                "read-back-did-it-wrong",
                "Walter, did I get that right?",
                "You did it wrong.",
            ),
        ]
        .into_iter()
        .chain(
            // Jarvis's table on #5677: no yes and no name, so never done
            // with Walter, nor with a word of the answer kept as a name.
            [
                "You didn't.",
                "That isn't it.",
                "That's not it.",
                "That's not me.",
                "Not exactly.",
                "You did not.",
                "Nope.",
                "Wrong.",
                "Incorrect.",
                "Uh-uh.",
                "Mm-mm.",
                "Nuh-uh.",
                "That's awful.",
                "That's a shame.",
                "You got it backwards.",
                "You got it mixed up.",
                // A "…n't" before a yes word is a no to the read-back (the
                // Reviewer-lead's P2 on #5768).
                "That isn't right.",
                "Isn't right.",
                "Wasn't correct.",
                "Didn't get it right.",
                "That doesn't sound right.",
                "That's not right.",
                // Wherever the yes word sits, and without the apostrophe
                // (the Reviewer-lead's P2 and P3s at e659c04e5b on #5768).
                "Yeah, that isn't it.",
                "Right, it isn't.",
                "Correct\u{2026} it isn't.",
                "Yes it isn't.",
                "Yes, no, that's wrong",
                "That isnt right.",
                "Nah, isn't.",
            ]
            .into_iter()
            .map(|answer| (answer, "Walter, did I get that right?", answer)),
        ) {
            let mut room = Room::new(name);
            room.walk.face_kept = true;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            room.walk.heard("My name is Walter.", room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.lamp_words(read_back);
            room.walk.lamp_said(room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            room.walk.heard(answer, room.at);
            room.wait(2 * S, Some(NEAR_MIDDLE));
            report(&room.walk, "who_you_are", "done");
            let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
            assert!(
                !notes.iter().any(|note| note == skill::NAME_ONLY),
                "{name}: {notes:?}"
            );
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Later),
                "{name}"
            );
            assert!(room.walk.kept().face_again_names.is_empty(), "{name}");
        }
    }

    /// A walk on a lamp that keeps faces, "who you are" done with the name
    /// only and the rest to its end, `later_after_s` on.
    fn walked_name_only(name: &str) -> Room {
        let mut room = named_with_a_face(name);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            [skill::NAME_ONLY, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        back_date(&mut room, 1_801);
        room
    }

    /// #5139 fix 3: after a name-only end the face is asked for once more,
    /// `later_after_s` after the walk, with one face there (Thirteen's P3 on
    /// #5328): a save under the name told at setup ends it and keeps the
    /// owner, and it is never asked again.
    #[test]
    fn the_face_is_asked_for_once_more_after_a_name_only_walk() {
        let mut room = named_with_a_face("face-again-early");
        report(&room.walk, "who_you_are", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        report(&room.walk, "preferences", "done");
        // Not before `later_after_s`, nor with nobody there.
        assert_eq!(
            room.wait(60 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        back_date(&mut room, 1_801);
        assert_eq!(room.wait(10 * S, None), NONE);
        // Two faces in view: whose face is no one's to say.
        room.walk.faces_in_view = Some(2);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(room.walk.kept().face_again);
        room.walk.faces_in_view = Some(1);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);

        let mut room = walked_name_only("face-again");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
        assert!(!room.walk.kept().face_again);
        assert!(room.walk.leading());
        room.walk.heard("Sure.", room.at);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        face_saved(&room.walk.file, Some("Marie"));
        room.wait(S, Some(NEAR_MIDDLE));
        assert!(!room.walk.leading());
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert_eq!(room.walk.kept().owner.as_deref(), Some("Marie"));
        assert!(room.walk.kept().face_again_names.is_empty());
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_face_saved"),
            "{records:?}"
        );
        back_date(&mut room, 2 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
    }

    /// Thirteen's P2 on #5328: the face asked for once more goes to whoever
    /// is in front half an hour on. Saved under another name than the one
    /// told at setup, it is an ordinary known face, never the owner; under
    /// that name, the whole or its first word, it is the owner. Only ids of
    /// the name are kept, never its words.
    #[test]
    fn the_face_asked_for_once_more_is_the_owner_only_under_the_name_told() {
        let mut room = named_with_a_face("face-again-names");
        report(&room.walk, "who_you_are", "done");
        room.wait(S, Some(NEAR_MIDDLE));
        let kept = room.walk.kept().face_again_names.clone();
        assert_eq!(kept, [lamp_msgs::known::person_id("marie")]);
        let file = std::fs::read_to_string(&room.walk.file).unwrap();
        assert!(!file.to_lowercase().contains("marie"), "{file}");

        for (saved, owner) in [
            ("Tom", None),
            ("Mary", None),
            ("Marie Curie", Some("Marie Curie")),
            ("marie", Some("marie")),
        ] {
            let mut room = walked_name_only("face-again-name");
            assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
            // A name said in the ask changes nothing of who may be the owner.
            room.walk.heard("I'm Tom.", room.at);
            face_saved(&room.walk.file, Some(saved));
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::WhoYouAre),
                Some(Outcome::Done),
                "{saved}"
            );
            assert_eq!(room.walk.kept().owner.as_deref(), owner, "{saved}");
            assert!(!room.walk.leading(), "{saved}");
        }

        // The name a line tells, as `heard` reads it at setup.
        assert_eq!(
            name_told("Call me Marie Curie please."),
            Some("marie curie".into())
        );
        assert_eq!(name_told("Marie."), Some("marie".into()));
        assert_eq!(name_told("Okay, what do you mean?"), None);
    }

    /// #5139 fix 3: the face asked for once more and refused, or left, ends
    /// with nothing more said, the step kept done, and is never asked again.
    #[test]
    fn the_face_asked_for_once_more_is_never_asked_a_third_time() {
        // A no: done after the wait, no line again.
        let mut room = walked_name_only("face-again-no");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
        room.walk.heard("No thanks.", room.at);
        assert_eq!(
            room.wait(
                FACE_SAVE_WAIT_US + START_QUIET_US + 2 * S,
                Some(NEAR_MIDDLE)
            ),
            NONE
        );
        assert!(!room.walk.leading());
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        assert!(!room.walk.kept().face_again);
        assert_eq!(room.walk.kept().owner, None);
        back_date(&mut room, 2 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);

        // The model's skip ends the ask and keeps the step done.
        let mut room = walked_name_only("face-again-skip");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
        report(&room.walk, "who_you_are", "skipped");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(!room.walk.leading());
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // Nobody there after the ask: dropped, and spent.
        let mut room = walked_name_only("face-again-gone");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [skill::FACE_AGAIN]);
        assert_eq!(room.wait(GONE_US + S, None), NONE);
        assert!(!room.walk.leading());
        back_date(&mut room, 2 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));

        // A redo of "who you are" asks the whole step, never the face alone.
        let mut room = named_with_a_face("face-again-redo");
        report(&room.walk, "who_you_are", "done");
        room.wait(S, Some(NEAR_MIDDLE));
        assert!(room.walk.kept().face_again);
        let call = ToolCall {
            id: "r".into(),
            name: REDO.into(),
            args: json!({"step": "who_you_are"}),
        };
        assert!(run(&room.walk.file, &call).1);
        room.wait(S, Some(NEAR_MIDDLE));
        assert!(!room.walk.kept().face_again);
    }

    /// The first builder on #2526: with the nudge on, both of the
    /// coordinator's readers hear each line, and "who you are" ends once,
    /// through `heard_line`'s asked-back name and yes, with the name kept;
    /// `heard` leaves it alone.
    #[test]
    fn with_the_nudge_a_heard_name_ends_who_you_are_once_and_is_kept() {
        let asked = "(If you said their name back or asked whether you may remember their face and they have not answered yet, wait for their answer. Otherwise ask them, in a few words: \"Did I get that right, Marie?\" Nothing more.)";
        let mut room = at_who("one-path", true);
        room.walk.lamp_said(room.at);
        let say = |room: &mut Room, line: &str| {
            room.walk.heard_line(line);
            room.walk.heard(line, room.at);
        };
        say(&mut room, "I'm Marie.");
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), [WHO_NUDGE]);
        assert_eq!(room.wait(6 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [asked]);
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        say(&mut room, "Yes.");
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Done));
        let records = room.walk.take_records();
        let of_who = |kind: &str| -> Vec<&Value> {
            records
                .iter()
                .filter(|line| line["kind"] == kind && line["step"] == "who_you_are")
                .filter(|line| kind != "onboarding_step" || line["outcome"].is_string())
                .collect()
        };
        assert_eq!(of_who("onboarding_step").len(), 1, "{records:?}");
        assert!(of_who("onboarding_heard").is_empty(), "{records:?}");
        assert_eq!(of_who("onboarding_nudge")[0]["name_confirmed"], true);
    }

    /// #4265: while the model service refuses and turns are held, the walk
    /// begins nothing and the step led isn't failed; once a minute it goes
    /// on, so its own re-offer is the try, unprompted; a step that would fail
    /// meanwhile is held as `later`, a re-offer's count given back.
    #[test]
    fn a_step_failed_while_the_model_service_refuses_is_held_as_later_and_the_walk_tries_again() {
        let mut room = Room::new("refusing");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        room.walk.set_model_refusing(true, true);
        // Held: nothing begun or asked again, and the step led not failed.
        assert!(room.wait(300 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        // The minute's try: still refusing, the walk asks again by itself.
        room.walk.set_model_refusing(true, false);
        assert_eq!(
            room.wait(20 * S, Some(NEAR_MIDDLE))
                .first()
                .map(String::as_str),
            Some(WHO_NOTE)
        );
        // One that ends while refusing is held, never failed or unavailable,
        // and a re-offer it cut is given back.
        for outcome in [Outcome::Failed, Outcome::NotAvailable] {
            room.walk.finish(Step::Touch, Outcome::Later, None, room.at);
            room.walk
                .desired
                .steps
                .get_mut("touch")
                .unwrap()
                .later_offers = 1;
            room.walk.finish(Step::Touch, outcome, None, room.at);
            let kept = &room.walk.desired.steps["touch"];
            assert_eq!(kept.outcome, Outcome::Later, "{outcome:?}");
            assert_eq!(kept.later_offers, 0, "{outcome:?}");
        }
        room.walk.finish(Step::Touch, Outcome::Done, None, room.at);
        assert_eq!(room.walk.desired.steps["touch"].outcome, Outcome::Done);
        // Not refusing: a failure is a failure.
        room.walk.set_model_refusing(false, false);
        room.walk
            .finish(Step::Touch, Outcome::Failed, None, room.at);
        assert_eq!(room.walk.desired.steps["touch"].outcome, Outcome::Failed);
    }

    /// A walk with the first-update switch on (#6284): its file beside the
    /// walk's, and lamp-update's `update/status` on a bus of the walk's own.
    fn first_update_room(name: &str) -> (Room, PathBuf, lamp_bus::Publisher) {
        use lamp_msgs::UpdateStatus;
        // Short, for the sockets' path limit.
        let root = PathBuf::from(format!("/tmp/lvfu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let says = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        let mut room = Room::new(name);
        let file = room.walk.file.with_file_name("first-update");
        room.walk.eyes = Some(bus);
        room.walk.first_update = Some(FirstUpdateHold::at(file.clone()));
        (room, file, says)
    }

    fn first_update_written(file: &Path, at_unix_ms: u64) {
        std::fs::write(file, format!("{{\"at_unix_ms\":{at_unix_ms}}}")).unwrap();
    }

    fn update_now(says: &mut lamp_bus::Publisher, at_us: u64, now: &str) {
        let status = lamp_msgs::UpdateStatus {
            running: None,
            now: now.into(),
            last: None,
            harness: None,
            engines: None,
            refused: None,
            round: None,
        };
        says.publish_json(at_us + 1, &status).unwrap();
    }

    fn first_update_states(walk: &Onboarding) -> Vec<String> {
        walk.records
            .iter()
            .filter(|record| record["kind"] == "onboarding_first_update")
            .map(|record| record["state"].as_str().unwrap().to_owned())
            .collect()
    }

    /// #6284, the switch off: a first update owed and fetched holds nothing.
    #[test]
    fn without_the_first_update_switch_the_walk_begins_as_before() {
        let (mut room, file, mut says) = first_update_room("fu-off");
        room.walk.first_update = None;
        first_update_written(&file, unix_ms());
        update_now(&mut says, room.at, "fetching");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert!(first_update_states(&room.walk).is_empty());
    }

    /// #6284: while the first update is owed and the build is already
    /// current, the walk waits without a word, and begins as before as soon
    /// as lamp-update removes the file.
    #[test]
    fn a_walk_waits_while_the_first_update_is_owed_and_begins_once_it_is_gone() {
        let (mut room, file, mut says) = first_update_room("fu-held");
        first_update_written(&file, unix_ms());
        update_now(&mut says, room.at, "checking");
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(!room.walk.rising(room.at));
        assert_eq!(room.outcome(Step::WhereYouSit), None);
        update_now(&mut says, room.at, "idle");
        std::fs::remove_file(&file).unwrap();
        // The room was quiet all along: the walk goes on as at once.
        assert_eq!(
            room.wait(7 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        assert_eq!(first_update_states(&room.walk), ["held", "let_go"]);
        assert!(room.walk.first_update.is_none());
    }

    /// #6284: a build with changes fetched, the lamp says its one line,
    /// once per file, as the walk's own line in the owner's language, and
    /// the walk still waits until the file is gone.
    #[test]
    fn the_first_update_line_is_said_once_when_a_build_is_fetched() {
        for language in [None, Some(crate::language::Language::Vietnamese)] {
            let (mut room, file, mut says) = first_update_room("fu-told");
            room.walk.language = language;
            first_update_written(&file, unix_ms());
            update_now(&mut says, room.at, "checking");
            assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
            update_now(&mut says, room.at, "fetching");
            let told = room.wait(5 * S, Some(NEAR_MIDDLE));
            let words = if language.is_some() {
                "Mình cập nhật phần mềm trước nhé, mất vài phút thôi."
            } else {
                "I'm updating my software first. This takes a few minutes."
            };
            assert_eq!(told.len(), 1, "{language:?}");
            assert_eq!(own_words(&told[0]), Some(words), "{language:?}");
            // Said again while fetching: never twice for the same file.
            update_now(&mut says, room.at, "fetching");
            assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
            update_now(&mut says, room.at, "watching");
            assert_eq!(room.wait(30 * S, Some(NEAR_MIDDLE)), NONE);
            std::fs::remove_file(&file).unwrap();
            assert!(room.wait(7 * S, Some(NEAR_MIDDLE)).len() >= 2);
            assert!(room.walk.kept().steps.contains_key("where_you_sit"));
            assert_eq!(
                first_update_states(&room.walk),
                ["held", "told", "let_go"],
                "{language:?}"
            );
        }
    }

    /// #6284, the owner's ask: once the first update has switched the lamp
    /// (its round's `last` says `switched`, begun since the file), the lamp
    /// says it is done, once, just before the walk begins; a round that
    /// ended any other way says nothing.
    #[test]
    fn the_first_update_done_line_is_said_before_the_walk_once_switched() {
        fn ended(says: &mut lamp_bus::Publisher, at_us: u64, outcome: &str, started: u64) {
            let status = lamp_msgs::UpdateStatus {
                running: None,
                now: "idle".into(),
                last: Some(lamp_msgs::UpdateResult {
                    outcome: outcome.into(),
                    sequence: Some(2),
                    at_unix_ms: started + 1_000,
                    reason: None,
                    started_at_unix_ms: Some(started),
                }),
                harness: None,
                engines: None,
                refused: None,
                round: None,
            };
            says.publish_json(at_us + 1, &status).unwrap();
        }
        for (language, v2) in [
            (None, false),
            (Some(crate::language::Language::Vietnamese), false),
            (None, true),
            (Some(crate::language::Language::Vietnamese), true),
        ] {
            let (mut room, file, mut says) = first_update_room("fu-done");
            room.walk.language = language;
            if v2 {
                room.walk.set_walk_v2();
            }
            let at = unix_ms();
            first_update_written(&file, at);
            update_now(&mut says, room.at, "watching");
            assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
            ended(&mut says, room.at, "switched", at + 500);
            std::fs::remove_file(&file).unwrap();
            let said = room.wait(7 * S, Some(NEAR_MIDDLE));
            let words = if v2 {
                if language.is_some() {
                    "Mình đã cập nhật phần mềm xong rồi."
                } else {
                    "My software update is finished."
                }
            } else if language.is_some() {
                "Mình đã cập nhật phần mềm xong rồi, giờ mình sẵn sàng rồi nhé."
            } else {
                "My software update is finished, and I'm ready now."
            };
            assert_eq!(own_words(&said[0]), Some(words), "{language:?}");
            assert!(room.walk.kept().steps.contains_key("where_you_sit") || said.len() >= 2);
            assert_eq!(
                first_update_states(&room.walk),
                ["held", "done_told", "let_go"],
                "{language:?}"
            );
        }
        // Up to date, refused, failed: no done line.
        let (mut room, file, mut says) = first_update_room("fu-not-done");
        let at = unix_ms();
        first_update_written(&file, at);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        ended(&mut says, room.at, "up-to-date", at + 500);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(
            room.wait(7 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        assert_eq!(first_update_states(&room.walk), ["held", "let_go"]);
    }

    /// #6284: on a lamp whose lamp-update can't remove setup's file (its
    /// 7071 unit), the walk begins once the round's end is on the bus,
    /// the file notwithstanding; lamp-update switching itself holds on.
    #[test]
    fn the_walk_begins_on_the_rounds_end_though_the_file_stays() {
        fn ended(says: &mut lamp_bus::Publisher, at_us: u64, outcome: &str, started: u64) {
            let status = lamp_msgs::UpdateStatus {
                running: None,
                now: "idle".into(),
                last: Some(lamp_msgs::UpdateResult {
                    outcome: outcome.into(),
                    sequence: Some(2),
                    at_unix_ms: started + 1_000,
                    reason: None,
                    started_at_unix_ms: Some(started),
                }),
                harness: None,
                engines: None,
                refused: None,
                round: None,
            };
            says.publish_json(at_us + 1, &status).unwrap();
        }
        let (mut room, file, mut says) = first_update_room("fu-kept");
        let at = unix_ms();
        first_update_written(&file, at);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        ended(&mut says, room.at, "self-switched", at + 500);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        ended(&mut says, room.at, "up-to-date", at + 20_000);
        assert_eq!(
            room.wait(7 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        assert!(file.exists());
    }

    /// #6284, the owner's ask on 12 Nov: while the first update holds the
    /// walk, a person who talks to the lamp is answered with the waiting
    /// line, and with nothing of it once the walk is let go.
    #[test]
    fn a_person_heard_while_the_first_update_holds_is_told_to_wait() {
        let (mut room, file, mut says) = first_update_room("fu-wait");
        assert_eq!(updating_words(), None);
        let at = unix_ms();
        first_update_written(&file, at);
        assert_eq!(room.wait(3 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(
            updating_words().as_deref(),
            Some("I'm still updating my software. Please wait a moment, I'll be ready soon.")
        );
        let status = lamp_msgs::UpdateStatus {
            running: None,
            now: "idle".into(),
            last: Some(lamp_msgs::UpdateResult {
                outcome: "up-to-date".into(),
                sequence: Some(2),
                at_unix_ms: at + 2_000,
                reason: None,
                started_at_unix_ms: Some(at + 1_000),
            }),
            harness: None,
            engines: None,
            refused: None,
            round: None,
        };
        says.publish_json(room.at + 1, &status).unwrap();
        assert_eq!(
            room.wait(7 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        assert_eq!(updating_words(), None);
    }

    /// #6284: a file past its 20 minutes (lamp-update failed to remove it)
    /// holds nothing, and neither does a fetch said before it was written.
    #[test]
    fn a_stale_first_update_file_holds_nothing() {
        let (mut room, file, mut says) = first_update_room("fu-stale");
        first_update_written(&file, unix_ms() - lamp_msgs::FIRST_UPDATE_WITHIN_MS - 1_000);
        update_now(&mut says, room.at, "fetching");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert!(first_update_states(&room.walk).is_empty());

        let (mut room, file, mut says) = first_update_room("fu-early");
        update_now(&mut says, room.at, "fetching");
        first_update_written(&file, unix_ms() + 2_000);
        assert_eq!(room.wait(30 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(first_update_states(&room.walk), ["held"]);
    }

    /// #6284: a walk already begun is never held, a file and a fetch
    /// notwithstanding.
    #[test]
    fn a_begun_walk_is_never_held_for_the_first_update() {
        let (mut room, file, mut says) = first_update_room("fu-begun");
        let hold = room.walk.first_update.take();
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        room.walk.first_update = hold;
        first_update_written(&file, unix_ms());
        update_now(&mut says, room.at, "fetching");
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert!(first_update_states(&room.walk).is_empty());
        assert!(room.walk.first_update.is_none());
    }

    // The first builder's P2 on #2526: none of these is a name, so a yes
    // after it, or the give-up, never ends the step as done.
    #[test]
    fn a_line_that_is_not_a_name_never_ends_who_you_are() {
        let mut room = Room::new("not-a-name");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        for line in [
            "I'm not sure",
            "I'm fine",
            "it's okay",
            "I'm here",
            "What?",
            "Sorry?",
            "Hmm",
            "Hey Lamp",
            "Coffee?",
            "I'm not telling",
        ] {
            room.walk.heard(line, room.at);
            room.walk.heard("Yes, that's fine.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhoYouAre), None, "{line}");
        }
        // A name taken back by a no is not known either.
        room.walk.heard("Call me Marie.", room.at);
        room.walk.heard("No.", room.at);
        // Its conversation over, asked twice more (#3754), then failed.
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Failed));
    }

    #[test]
    fn both_preferences_heard_end_the_step_with_no_call() {
        let mut room = Room::new("heard-preferences");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        // A misheard line answers nothing.
        room.walk.heard("Who's the flight doctor?", room.at);
        room.walk
            .heard("Please stay quiet after ten at night.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Preferences), None);
        // A greeting or an opener, as on lamp-52e6 on 27 Oct, answers
        // nothing (reviewer-three's lines on #3673).
        for greeting in [
            "Hello, Lamp.",
            "Hi there.",
            "Good morning, Lamp.",
            "Hey.",
            "Hi, how are you?",
            "Hello, my name is Sam.",
            "Hi Lamp, I'm back.",
            "Hello! What can you do?",
            "Hey, good to see you.",
            "Hi, I'm fine.",
        ] {
            room.walk.heard(greeting, room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::Preferences), None, "{greeting}");
        }
        room.walk.heard("That's fine.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
    }

    /// lamp-29e7's 8545 re-test (29 Oct): the quiet hours met a rule
    /// already kept, the model said "Already set" and asked nothing more,
    /// and the lamp was silent until the person spoke again. The walk asks
    /// the hello itself, and says the done line itself, each as soon as the
    /// lamp may speak, with nothing more said to it.
    #[test]
    fn preferences_ask_the_hello_and_close_by_the_walks_own_lines() {
        let mut room = Room::new("preferences-own-lines");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Quiet from 10PM, please.", room.at);
        // The model's "Already set" answer is its own turn; the hello is
        // asked once it is over, and only once.
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
        assert!(room.wait(10 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.outcome(Step::Preferences), None);
        // Answered: the done line follows at once, by the walk.
        room.walk.heard("Yes, that's fine.", room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
        assert!(room.wait(10 * S, Some(NEAR_MIDDLE)).is_empty());
    }

    /// #5316: with `LAMP_ONBOARDING_FIRST_TRIES` on, the walk ends on its
    /// done line that names a few things to try first, said once as the
    /// walk's own line; the switch off, the done line is as before.
    #[test]
    fn the_first_walk_ends_by_naming_a_few_things_to_try() {
        for (switch, done) in [
            (true, skill::PREFERENCES_DONE_TRIES),
            (false, skill::PREFERENCES_DONE),
        ] {
            let mut room = Room::new(&format!("first-tries-{switch}"));
            room.walk.first_tries = switch;
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard("Quiet from 10PM, please.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
            room.walk.heard("Yes, that's fine.", room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [done], "{switch}");
            assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
            assert_eq!(room.walk.desired.tries_said, switch);
            // Said once: nothing more follows it.
            assert!(room.wait(10 * S, Some(NEAR_MIDDLE)).is_empty());
            assert!(fixed_words(done).is_some());
        }
    }

    /// #5316: the things to try are never said twice to the same owner: a
    /// later "preferences" done says the plain done line, and a redo of the
    /// whole walk keeps that they were said (a reset wipes the file).
    #[test]
    fn the_things_to_try_are_said_once_per_setup() {
        let mut room = Room::new("first-tries-once");
        room.walk.first_tries = true;
        assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE_TRIES);
        assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE);
        let mut redone = room.walk.desired.redone();
        assert!(redone.tries_said);
        // The yeses' redo time and count aside (#5500, its own test below).
        redone.yes_redone_at_unix_s.clear();
        redone.yes_taken_back.clear();
        assert_eq!(
            redone,
            Progress {
                tries_said: true,
                ..Progress::default()
            }
        );
        // An older file without the field reads as not yet said.
        let old: Progress = serde_json::from_str(r#"{"steps":{}}"#).unwrap();
        assert!(!old.tries_said);
        // And a file that has it said keeps it across a save and a read.
        let kept: Progress =
            serde_json::from_str(&serde_json::to_string(&room.walk.desired).unwrap()).unwrap();
        assert!(kept.tries_said);
    }

    /// The reviewer on #5824: a walk whose last step (how_you_sound) is not
    /// available still owes its closing when that step ends, and dates the
    /// walk's end there too, so the app is still told `onboarding.done`.
    #[test]
    fn a_walk_whose_last_step_is_not_available_is_still_dated() {
        let mut room = Room::new("done-date-last-unavailable");
        let mut definition = (*room.walk.definition).clone();
        definition.order = vec![Step::WhereYouSit, Step::WhoYouAre, Step::HowYouSound];
        room.walk.definition = Arc::new(definition.checked().unwrap());
        room.walk.available = |step| step != Step::HowYouSound && Step::available(step);
        assert_eq!(
            room.wait(27 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        assert_eq!(room.walk.kept().done_at_unix_ms, None);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(
            room.wait(5 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        assert_eq!(room.outcome(Step::HowYouSound), Some(Outcome::NotAvailable));
        let at = room
            .walk
            .kept()
            .done_at_unix_ms
            .expect("the walk's end is dated");
        assert_eq!(room.walk.pending().done_at_unix_ms, Some(at));
    }

    /// A lamp set up before this build: every step done, no date. A redo
    /// of the whole walk, walked to its end, dates it, so the app is told.
    #[test]
    fn a_redo_on_a_lamp_set_up_before_the_date_dates_it() {
        let mut room = Room::new("done-date-older-lamp");
        walk_to_the_done_line(&mut room);
        let file = room.walk.file.clone();
        let mut progress: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        progress.as_object_mut().unwrap().remove("done_at_unix_ms");
        std::fs::write(&file, progress.to_string()).unwrap();
        let mut again = restarted(&room);
        assert_eq!(again.walk.kept().done_at_unix_ms, None);
        assert!(
            again
                .walk
                .kept()
                .steps
                .values()
                .all(|kept| kept.outcome != Outcome::Later)
        );
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        // `restarted` turns the Harness line on, signed out.
        walk_to(&mut again, skill::PREFERENCES_DONE_HARNESS);
        assert!(again.walk.kept().done_at_unix_ms.is_some());
        assert!(again.walk.pending().done_at_unix_ms.is_some());
    }

    /// The walk from its first step to "preferences"' done line, with
    /// someone sitting in the middle.
    fn walk_to_the_done_line(room: &mut Room) {
        walk_to(room, skill::PREFERENCES_DONE);
    }

    /// As [`walk_to_the_done_line`], the walk's last line being `done`.
    fn walk_to(room: &mut Room, done: &str) {
        assert_eq!(
            room.wait(27 * S, Some(NEAR_MIDDLE)),
            [SIT_NOTE, SIT_DONE, WHO_NOTE]
        );
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Quiet from 10PM, please.", room.at);
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
        room.walk.heard("Yes, that's fine.", room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [done]);
    }

    /// A walk with [`harness_line::ENVIRONMENT`] as `switch`, the tasks part
    /// saying `linked` (`None`: no tasks part).
    fn harness_room(name: &str, switch: bool, linked: Option<harness_line::Linked>) -> Room {
        let mut room = Room::new(name);
        room.walk.harness_line = switch;
        room.walk.harness_read = linked.map(|linked| Arc::new(std::sync::Mutex::new(linked)));
        room
    }

    /// The same file read by a voice started again, with the switch on and
    /// Harness signed out.
    fn restarted(room: &Room) -> Room {
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: room.at,
            said: room.said,
            still: true,
            body_on_bus: false,
        };
        again.walk.harness_line = true;
        again.walk.harness_read = Some(Arc::new(std::sync::Mutex::new(harness_line::Linked::No)));
        again
    }

    fn fixed(note: &str) -> String {
        fixed_words(note).unwrap().to_owned()
    }

    /// #5488: with the switch on and Harness not signed in, the walk's
    /// closing ends with the one sentence about Harness, inside the same
    /// quoted line (one turn); nothing follows it. A restart, and a redo of
    /// the whole walk to its end, never say it again: the plain done line.
    #[test]
    fn the_sentence_about_harness_ends_the_closing_once() {
        let mut room = harness_room("harness-line", true, Some(harness_line::Linked::No));
        walk_to(&mut room, skill::PREFERENCES_DONE_HARNESS);
        assert_eq!(
            fixed(skill::PREFERENCES_DONE_HARNESS),
            format!(
                "{} {}",
                fixed(skill::PREFERENCES_DONE),
                harness_line::SENTENCE
            )
        );
        assert_eq!(
            room.walk.kept().harness_line,
            Some(harness_line::Kept::Said)
        );
        assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
        // The voice restarts: the walk is over and the sentence was said.
        let mut again = restarted(&room);
        assert!(again.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
        // "Lamp, let's redo the setup": walked again to its end, plain.
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        walk_to_the_done_line(&mut again);
        assert!(again.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(
            again.walk.kept().harness_line,
            Some(harness_line::Kept::Said)
        );
        // An older file without the field reads as not yet decided.
        let old: Progress = serde_json::from_str(r#"{"steps":{}}"#).unwrap();
        assert_eq!(old.harness_line, None);
    }

    /// The app's "setup done" signal (`onboarding.done`): the walk's end
    /// dates it once, in what is committed, and the heartbeat carries it; a
    /// restart reads it back; a redo of the whole walk and of one step keep
    /// it; a walk not yet ended has none.
    #[test]
    fn the_walks_end_is_dated_once_and_kept() {
        let mut room = Room::new("done-date");
        assert_eq!(room.walk.kept().done_at_unix_ms, None);
        assert_eq!(room.walk.pending().done_at_unix_ms, None);
        walk_to_the_done_line(&mut room);
        let at = room
            .walk
            .kept()
            .done_at_unix_ms
            .expect("the walk's end is dated");
        assert_eq!(room.walk.pending().done_at_unix_ms, Some(at));
        // The voice restarts: the date is read back.
        let mut again = restarted(&room);
        assert_eq!(again.walk.kept().done_at_unix_ms, Some(at));
        assert_eq!(again.walk.pending().done_at_unix_ms, Some(at));
        // Real time passes, so a second dating would show.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        // `restarted` turns the Harness line on, signed out.
        walk_to(&mut again, skill::PREFERENCES_DONE_HARNESS);
        assert_eq!(again.walk.kept().done_at_unix_ms, Some(at));
        again.walk.redo_step(Step::Preferences, again.at);
        again.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(again.walk.kept().done_at_unix_ms, Some(at));
        assert_eq!(again.walk.pending().done_at_unix_ms, Some(at));
    }

    /// The app's step-by-step signal (#5979, `onboarding.step`): a walk
    /// takes an id as its first step is asked; its four walk steps carry
    /// their ends, in the order they ended, through a restart; a redo of one
    /// step keeps the id, and a redo of the whole walk makes a new one.
    #[test]
    fn the_walks_steps_end_in_order_under_one_walk_id() {
        let four = ["where_you_sit", "who_you_are", "touch", "how_you_sound"];
        let mut room = Room::new("walk-id");
        assert_eq!(room.walk.pending().walk_id, None);
        walk_to_the_done_line(&mut room);
        let id = room.walk.kept().walk_id.expect("the walk has an id");
        let pending = room.walk.pending();
        assert_eq!(pending.walk_id, Some(id));
        let ended = pending.steps_ended;
        let mut names: Vec<_> = ended.iter().map(|ended| ended.step.as_str()).collect();
        names.sort_unstable();
        let mut sorted = four;
        sorted.sort_unstable();
        assert_eq!(names, sorted, "{ended:?}");
        assert!(
            ended.windows(2).all(|two| two[0].at <= two[1].at),
            "{ended:?}"
        );
        assert!(ended.iter().all(|ended| ended.at >= id), "{ended:?}");
        assert!(
            ended
                .iter()
                .all(|ended| ["done", "skipped", "failed", "not_available"]
                    .contains(&ended.outcome.as_str())),
            "{ended:?}"
        );
        // In the order they ended, whatever the walk's order: "where you
        // sit" ending last is told last.
        let file = room.walk.file.clone();
        let mut progress: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let last = ended.last().unwrap().at + 1;
        progress["steps"]["where_you_sit"]["ended_at_unix_ms"] = last.into();
        std::fs::write(&file, progress.to_string()).unwrap();
        // The voice restarts: the id and the ends are read back.
        let mut again = restarted(&room);
        let pending = again.walk.pending();
        assert_eq!(pending.walk_id, Some(id));
        assert_eq!(pending.steps_ended.len(), 4);
        assert_eq!(pending.steps_ended[3].step, "where_you_sit");
        assert_eq!(pending.steps_ended[3].at, last);
        // Real time passes, so a new id would show.
        std::thread::sleep(std::time::Duration::from_millis(5));
        // A redo of one step keeps the walk's id; its end is told anew.
        again.walk.redo_step(Step::WhoYouAre, again.at);
        again.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(again.walk.kept().walk_id, Some(id));
        assert!(
            !again
                .walk
                .pending()
                .steps_ended
                .iter()
                .any(|ended| ended.step == "who_you_are")
        );
        // A redo of the whole walk: a new id as its first step is asked,
        // written with its first step's end, and nothing ended under it yet.
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        again.wait(S, Some(NEAR_MIDDLE));
        let new = again.walk.desired.walk_id.expect("the redo has an id");
        assert!(new > id, "{new} {id}");
        assert!(again.walk.pending().steps_ended.is_empty());
        // `restarted` turns the Harness line on, signed out.
        walk_to(&mut again, skill::PREFERENCES_DONE_HARNESS);
        let pending = again.walk.pending();
        assert_eq!(pending.walk_id, Some(new));
        assert_eq!(pending.steps_ended.len(), 4, "{pending:?}");
        assert!(pending.steps_ended.iter().all(|ended| ended.at >= new));
    }

    /// #5488: signed in (or signed in and offline), or with no tasks part,
    /// the closing is the plain done line, and the sentence is kept as
    /// skipped, so no later closing says it.
    #[test]
    fn the_sentence_about_harness_is_dropped_unless_harness_is_signed_out() {
        for (linked, kept) in [
            (
                Some(harness_line::Linked::Yes),
                harness_line::Kept::SignedIn,
            ),
            (None, harness_line::Kept::NoTasks),
        ] {
            let mut room = harness_room(&format!("harness-skip-{kept:?}"), true, linked);
            walk_to_the_done_line(&mut room);
            assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty(), "{kept:?}");
            assert_eq!(room.walk.kept().harness_line, Some(kept));
            // Signed out later: a later closing is still the plain one.
            room.walk.harness_read =
                Some(Arc::new(std::sync::Mutex::new(harness_line::Linked::No)));
            assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE);
        }
    }

    /// #5488 review (P3 1): a tasks part that does not say at the closing
    /// (lamp-tasks just restarted, its sign-in not read yet) leaves the
    /// closing plain and keeps nothing, so the next closing reads again:
    /// signed out by then, it carries the sentence, once.
    #[test]
    fn an_unknown_sign_in_is_read_again_at_the_next_closing() {
        let mut room = harness_room("harness-unknown", true, Some(harness_line::Linked::Unknown));
        walk_to_the_done_line(&mut room);
        assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.walk.kept().harness_line, None);
        assert!(room.walk.harness_read.is_some(), "still read");
        let read = room.walk.harness_read.clone().unwrap();
        *read.lock().unwrap() = harness_line::Linked::No;
        assert_eq!(
            room.walk.preferences_done(),
            skill::PREFERENCES_DONE_HARNESS
        );
        assert_eq!(
            room.walk.desired.harness_line,
            Some(harness_line::Kept::Said)
        );
        assert!(room.walk.harness_read.is_none(), "let go once decided");
        assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE);
    }

    /// The reviewer-lead's P3 on #5583: a read whose thread could not be
    /// started is not kept as a read that stays unknown for good: the
    /// closing is plain, nothing is decided, and the next closing starts the
    /// read again, once each time (no loop of tries).
    #[test]
    fn a_read_that_could_not_be_started_is_started_again_at_the_next_closing() {
        let mut room = harness_room("harness-not-started", true, None);
        room.walk.harness_socket = Some(PathBuf::from("/nonexistent/request.sock"));
        room.walk.harness_spawn = |_| Err(std::io::Error::other("no threads left"));
        room.walk.keep_harness_read();
        assert!(room.walk.harness_read.is_none(), "not started");
        assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE);
        assert_eq!(room.walk.kept().harness_line, None, "not decided");
        assert!(room.walk.harness_read.is_none(), "still not started");
        room.walk.harness_spawn = |_| Ok(());
        assert_eq!(room.walk.preferences_done(), skill::PREFERENCES_DONE);
        assert!(room.walk.harness_read.is_some(), "started again");
    }

    /// #5488 review (P3 2): once the sentence is decided the walk lets its
    /// read go, so the thread asking the tasks part every 20 s ends; a
    /// voice started again on a decided file lets it go as the file loads.
    #[test]
    fn the_read_of_harness_is_let_go_once_the_sentence_is_decided() {
        for (linked, done) in [
            (harness_line::Linked::No, skill::PREFERENCES_DONE_HARNESS),
            (harness_line::Linked::Yes, skill::PREFERENCES_DONE),
        ] {
            let mut room = harness_room(&format!("harness-let-go-{linked:?}"), true, Some(linked));
            walk_to(&mut room, done);
            assert!(room.walk.kept().harness_line.is_some(), "{linked:?}");
            assert!(room.walk.harness_read.is_none(), "{linked:?}");
            let mut again = restarted(&room);
            // The fixture loads the file before the switch is set; a voice
            // started with it on loads it with the switch on, as here.
            again.walk.keep_harness_read();
            assert!(again.walk.harness_read.is_none(), "{linked:?}");
            assert!(again.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
            assert!(again.walk.harness_read.is_none(), "{linked:?}");
        }
    }

    /// #5488, the PM's condition: with `LAMP_ONBOARDING_FIRST_TRIES` on
    /// too, a new owner hears one closing, not two: the sentence ends the
    /// done line with the tries, one note and one turn, and nothing follows
    /// it. Signed in, it is dropped: the done line with the tries alone.
    /// Either way it is kept as decided, as alone.
    #[test]
    fn with_the_first_tries_the_sentence_about_harness_is_in_the_one_closing() {
        for (linked, done, kept) in [
            (
                harness_line::Linked::No,
                skill::PREFERENCES_DONE_TRIES_HARNESS,
                harness_line::Kept::Said,
            ),
            (
                harness_line::Linked::Yes,
                skill::PREFERENCES_DONE_TRIES,
                harness_line::Kept::SignedIn,
            ),
        ] {
            let mut room = harness_room(&format!("harness-tries-{kept:?}"), true, Some(linked));
            room.walk.first_tries = true;
            walk_to(&mut room, done);
            assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty(), "{kept:?}");
            assert_eq!(room.walk.kept().harness_line, Some(kept));
            assert!(room.walk.kept().tries_said);
        }
        assert_eq!(
            fixed(skill::PREFERENCES_DONE_TRIES_HARNESS),
            format!(
                "{} {}",
                fixed(skill::PREFERENCES_DONE_TRIES),
                harness_line::SENTENCE
            )
        );
    }

    /// #5488 on #5499's two-step walk: its done line, now said when "who you
    /// are" ends, carries the sentence as it does after "preferences": one
    /// closing turn, said once (a restart says nothing more). With the
    /// tries on too, that one closing has both.
    #[test]
    fn the_two_step_walks_one_closing_carries_the_sentence() {
        for (tries, done) in [
            (false, skill::PREFERENCES_DONE_HARNESS),
            (true, skill::PREFERENCES_DONE_TRIES_HARNESS),
        ] {
            let mut room = harness_room(
                &format!("harness-two-steps-{tries}"),
                true,
                Some(harness_line::Linked::No),
            );
            room.walk.first_tries = tries;
            let mut definition = (*room.walk.definition).clone();
            definition.order = vec![Step::WhereYouSit, Step::WhoYouAre];
            room.walk.definition = Arc::new(definition.checked().unwrap());
            assert_eq!(
                room.wait(27 * S, Some(NEAR_MIDDLE)),
                [SIT_NOTE, SIT_DONE, WHO_NOTE]
            );
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [done], "{tries}");
            assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty(), "{tries}");
            assert_eq!(
                room.walk.kept().harness_line,
                Some(harness_line::Kept::Said)
            );
            let mut again = restarted(&room);
            again.walk.definition = room.walk.definition.clone();
            assert!(again.wait(60 * S, Some(NEAR_MIDDLE)).is_empty(), "{tries}");
        }
    }

    /// #5488: the done note itself carries the sentence, so it goes
    /// wherever the done line is said: chosen by [`Onboarding::preferences_done`]
    /// for each switch combination, appended once, dropped when Harness is
    /// signed in.
    #[test]
    fn the_done_note_carries_the_sentence_once_for_each_switch() {
        for (harness, tries, linked, first) in [
            (
                true,
                false,
                harness_line::Linked::No,
                skill::PREFERENCES_DONE_HARNESS,
            ),
            (
                true,
                true,
                harness_line::Linked::No,
                skill::PREFERENCES_DONE_TRIES_HARNESS,
            ),
            (
                true,
                false,
                harness_line::Linked::Yes,
                skill::PREFERENCES_DONE,
            ),
            (
                true,
                true,
                harness_line::Linked::Yes,
                skill::PREFERENCES_DONE_TRIES,
            ),
            (
                false,
                false,
                harness_line::Linked::No,
                skill::PREFERENCES_DONE,
            ),
            (
                false,
                true,
                harness_line::Linked::No,
                skill::PREFERENCES_DONE_TRIES,
            ),
        ] {
            let mut room = harness_room(
                &format!("harness-done-{harness}-{tries}-{linked:?}"),
                harness,
                Some(linked),
            );
            room.walk.first_tries = tries;
            let case = format!("{harness} {tries} {linked:?}");
            assert_eq!(room.walk.preferences_done(), first, "{case}");
            assert_eq!(
                room.walk.preferences_done(),
                skill::PREFERENCES_DONE,
                "{case}: once"
            );
            assert_eq!(room.walk.desired.harness_line.is_some(), harness, "{case}");
        }
    }

    /// #5488: the switch off, nothing changes: the plain done line, no
    /// sentence, nothing kept.
    #[test]
    fn without_the_harness_line_switch_the_walk_ends_as_before() {
        let mut room = harness_room("harness-off", false, Some(harness_line::Linked::No));
        walk_to_the_done_line(&mut room);
        assert!(room.wait(60 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.walk.kept().harness_line, None);
        assert!(
            !serde_json::to_string(room.walk.kept())
                .unwrap()
                .contains("harness")
        );
    }

    /// #5500: a redo of the whole walk, and a redo of either yes step, say
    /// when, so a yes the owner gave in the app before it is taken back at
    /// the next write (`storage::app_yes_stands`); a redo of another step
    /// leaves the time as it was. Kept across a save and a read; an older
    /// file has none.
    #[test]
    fn a_redo_says_when_the_yeses_were_redone() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let redone = Progress::default().redone();
        for step in [ROOM_SOUNDS, FACE_EXPRESSIONS] {
            assert!(redone.yes_redone_at_unix_s[step] >= now, "{step}");
        }
        let mut room = Room::new("yes-redone");
        room.walk.redo_step(Step::WhoYouAre, room.at);
        assert!(room.walk.desired.yes_redone_at_unix_s.is_empty());
        room.walk.redo_step(Step::FaceExpressions, room.at);
        assert_eq!(
            room.walk
                .desired
                .yes_redone_at_unix_s
                .keys()
                .collect::<Vec<_>>(),
            [FACE_EXPRESSIONS]
        );
        let kept: Progress =
            serde_json::from_str(&serde_json::to_string(&room.walk.desired).unwrap()).unwrap();
        assert_eq!(
            kept.yes_redone_at_unix_s,
            room.walk.desired.yes_redone_at_unix_s
        );
        // Each redo and each "no" of a yes step counts once more (Jarvis's
        // P3 on #5848), kept across a save and a read and a whole redo.
        assert_eq!(kept.yes_taken_back, room.walk.desired.yes_taken_back);
        assert_eq!(kept.yes_taken_back[FACE_EXPRESSIONS], 1);
        room.walk
            .finish(Step::FaceExpressions, Outcome::Skipped, None, room.at);
        assert_eq!(room.walk.desired.yes_taken_back[FACE_EXPRESSIONS], 2);
        let whole = room.walk.desired.redone();
        assert_eq!(whole.yes_taken_back[FACE_EXPRESSIONS], 3);
        assert_eq!(whole.yes_taken_back[ROOM_SOUNDS], 1);
        let old: Progress = serde_json::from_str(r#"{"steps":{}}"#).unwrap();
        assert!(old.yes_redone_at_unix_s.is_empty());
        assert!(old.yes_taken_back.is_empty());
        assert!(
            !serde_json::to_string(&Progress::default())
                .unwrap()
                .contains("yes_redone")
        );
        assert!(
            !serde_json::to_string(&Progress::default())
                .unwrap()
                .contains("yes_taken_back")
        );
    }

    /// Reviewer-two's P2 on #4326: the hello is owed after the first answer
    /// to the quiet hours, whatever its words, since the model never asks it.
    #[test]
    fn any_first_answer_owes_the_hello() {
        for (n, answer) in [
            "Only when I'm sleeping.",
            "Weekends, please.",
            "From ten to six.",
            "Could you keep quiet after 10 PM?",
            "Can you be quiet at night?",
            "Hi, quiet after ten at night please.",
            "Hey, no quiet hours.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("any-answer-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(answer, room.at);
            // The model's short reply came: the hello follows it.
            room.walk.lamp_said(room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_HELLO],
                "{answer}"
            );
            assert_eq!(room.outcome(Step::Preferences), None, "{answer}");
            room.walk.heard("Yes, that's fine.", room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
            assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
        }
    }

    /// lamp-52e6 (29 Oct): room speech gave the quiet hours, then the
    /// person's own quiet-hours line took its "please" as the hello's yes and
    /// the step ended with the hello never asked. A line naming hours never
    /// answers the hello, and before the hello is said only a line about
    /// hello does.
    #[test]
    fn a_second_quiet_hours_line_is_no_hello_answer() {
        let mut room = Room::new("two-quiet-lines");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk
            .heard("After ten at night, you're falling", room.at);
        room.walk
            .heard("Please stay quiet after 10PM each day.", room.at);
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
        assert_eq!(room.outcome(Step::Preferences), None);
        // Said again after the hello question: still not its answer.
        room.walk
            .heard("Please stay quiet after 10PM each day.", room.at);
        assert!(room.wait(S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.outcome(Step::Preferences), None);
        room.walk.heard("Yes.", room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
    }

    /// The Reviewer-lead's P2 on #4346: an unclear first line ("Hmm.") is
    /// the quiet hours' answer; the hello follows the model's few words, and
    /// nothing else is asked.
    #[test]
    fn an_unclear_first_line_gets_the_hello_and_nothing_else() {
        let mut room = Room::new("unclear-first");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Hmm.", room.at);
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
        assert!(room.wait(10 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.outcome(Step::Preferences), None);
        assert!(!PREFERENCES_NOTE.contains("again"));
    }

    /// Reviewer-three's P2 on #4346: "again" makes a line no answer unless it
    /// names a time, and an hour said as a word is one for the quiet hours,
    /// so this line owes the hello. "from" and an hour word name no hours for
    /// the hello: "Yes, from now on." and "Yes, any time from seven." answer it
    /// (Reviewer-three's P2s on #4384).
    #[test]
    fn number_word_hours_with_again_get_the_hello() {
        for (n, yes) in ["Yes, from now on.", "Yes, any time from seven."]
            .into_iter()
            .enumerate()
        {
            let mut room = Room::new(&format!("number-word-hours-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk
                .heard("Quiet from ten until I wake up again.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
            room.walk.heard(yes, room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_DONE],
                "{yes}"
            );
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{yes}"
            );
        }
    }

    /// An hour word beside a time cue is the quiet hours' answer even in a
    /// line the walk would otherwise pass over (a greeting, a question, an
    /// "again"), so it owes the hello (Fourth's P3 on #4384).
    #[test]
    fn an_hour_word_beside_a_time_cue_is_the_quiet_hours() {
        for (n, line) in [
            "Quiet from ten until I wake up again.",
            "Hi, quiet from ten please.",
            "Can you be quiet from eleven?",
            "Again, nine to six.",
            "Quiet at ten again",
            "Hi, ten pm please.",
            "Again, quiet until seven thirty.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("hour-cue-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(line, room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_HELLO],
                "{line}"
            );
        }
    }

    /// The replies the three reads of #4384 probed after the hello question
    /// (Reviewer-two's six with a number word, and Reviewer-three's): each
    /// answers the hello and the step ends done, as on lamp-voice before it.
    #[test]
    fn hello_answers_with_number_words_end_the_step() {
        for (n, reply) in [
            "Yes, that one is fine.",
            "Sure, no one minds.",
            "Yes, one hundred percent.",
            "Yes, for the two of us.",
            "No, not one bit.",
            "Yes, any time, twenty four seven.",
            "Yes, from now on.",
            "Sure, until I tell you to stop.",
            "Yes, that one's fine.",
            "Yes, please.",
            "No, thanks.",
            "Yes, any time from seven.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("hello-number-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard("After ten at night.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
            room.walk.heard(reply, room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_DONE],
                "{reply}"
            );
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{reply}"
            );
        }
    }

    /// lamp-e82d (29 Oct, 8545, #3530): "No, please." to the quiet hours got
    /// the model's "No quiet hours." and the step was re-asked 2 min later. A
    /// no is the quiet hours' answer (none), its "please" no yes and no hello
    /// answer: the hello follows, and its answer ends the step done.
    #[test]
    fn a_no_to_the_quiet_hours_goes_on_to_the_hello() {
        for (n, answer) in ["No, please.", "No.", "No quiet hours.", "Nope"]
            .into_iter()
            .enumerate()
        {
            let mut room = Room::new(&format!("no-quiet-hours-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(answer, room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_HELLO],
                "{answer}"
            );
            assert_eq!(room.outcome(Step::Preferences), None, "{answer}");
            room.walk.heard("Yes, you can.", room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{answer}"
            );
        }
    }

    /// Reviewer-three's P2 on #4346: a question about the question owes no
    /// hello and leaves the quiet hours unheard, so the real answer after it
    /// still owes the hello.
    #[test]
    fn a_question_about_quiet_hours_is_no_answer() {
        for (n, question) in [
            "What are quiet hours?",
            "What hours?",
            "What do you mean by quiet hours?",
            "What do you mean?",
            "What did you say",
            "I didn't catch that.",
            "Sorry, can you repeat that",
            "Can you say that one more time?",
            "Say that last one again",
            // A number word alone names no hours (Fourth's P3 on #4384).
            "Which two questions?",
            "Can you repeat the two choices?",
            "What, ten?",
            // Nor a number beside a word that also sits in questions
            // (Seventh's P3s on #4399).
            "Which two to pick?",
            "What, two and three?",
            "Can you say the two in the middle again?",
            // A bare hour said again, or after a greeting, owes nothing:
            // the step's re-ask asks for it again.
            "Ten again.",
            "Hi, ten please.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("question-first-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(question, room.at);
            room.walk.lamp_said(room.at);
            assert!(room.wait(7 * S, Some(NEAR_MIDDLE)).is_empty(), "{question}");
            room.walk.heard("After ten at night.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [skill::PREFERENCES_HELLO],
                "{question}"
            );
            room.walk.heard("Yes.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{question}"
            );
        }
    }

    /// Reviewer-two's P3 on #4346: asking to hear the question again, its
    /// "?" dropped by the speech-to-text, is no answer and owes no hello.
    #[test]
    fn asking_again_owes_no_hello() {
        let mut room = Room::new("asking-again");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Sorry, can you repeat that", room.at);
        room.walk.lamp_said(room.at);
        assert!(room.wait(6 * S, Some(NEAR_MIDDLE)).is_empty());
        room.walk.heard("After ten at night.", room.at);
        room.walk.lamp_said(room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
    }

    /// Fourth, on #4469's read: once the hello was asked, a request to hear
    /// it again or have it explained, with or without its "?", is no answer
    /// to it, though it says "please" or "okay"; the answer after it is.
    #[test]
    fn asking_again_after_the_hello_is_no_answer() {
        for (n, line) in [
            "Sorry, can you repeat that please",
            "Say that again please.",
            "Could you repeat that, okay",
            "Sorry, what? Okay.",
            "Please explain what you mean.",
            "Say hello again?",
            // Reviewer-three's P2 on #4480: a line that defers, asks for
            // more or answers at length is no answer to it either.
            "Please tell me more.",
            "Okay, let me think about it.",
            "Okay, let me think.",
            "Hold on, okay, one second.",
            "Okay, what does that mean.",
            "Can you say it slower please.",
            "Please.",
            // Reviewer-three's second P2 on #4480: a firm opening or a short
            // line that still puts it off.
            "No, tell me more first.",
            "Sure, let me check first.",
            "Okay, not sure.",
            "Yeah, I don't know.",
            "Maybe later.",
            "Yes, but no idea how.",
            // Seventh's P3: a "?" after a yes, as speech to text may write
            // it, waits for a plain answer; the model or the re-ask asks.
            "Yes, say hello?",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("hello-again-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard("After ten at night.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
            room.walk.heard(line, room.at);
            room.walk.lamp_said(room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::Preferences), None, "{line}");
            room.walk.heard("Yes, that's fine.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{line}"
            );
        }
    }

    /// Reviewer-three's P2 on #4480: a short yes or no, or a line naming the
    /// hello, still answers it once asked.
    #[test]
    fn a_short_answer_or_one_naming_the_hello_answers_it() {
        for (n, line) in [
            "Yes, that's fine.",
            "That's fine.",
            "Okay.",
            "Sure.",
            "No thanks.",
            "Yes, you can say hello when I sit down.",
            "Please don't greet me.",
            // Opens with a firm yes: its condition is the model's to keep.
            "Sure, but not every time.",
            // Reviewer-three's P3 on #4480: "think" and "mean" alone, and
            // "Please do.", answer.
            "No, I don't think so.",
            "Yes, I mean it.",
            "Please do.",
            "Of course, any time you like.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("hello-short-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard("After ten at night.", room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_HELLO]);
            room.walk.heard(line, room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{line}"
            );
        }
    }

    /// The lead's bound on #4326 (lamp-52e6, 29 Oct: the hello ~15 s after
    /// the quiet hours were heard): the hello follows the end of the model's
    /// reply turn within 1 s, with no wait for the room's quiet, even when
    /// its first hand-out played none; with no reply at all it comes
    /// [`HELLO_WAIT_US`] after the line.
    #[test]
    fn the_hello_follows_the_models_reply_within_a_second() {
        let mut room = Room::new("hello-after-reply");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Quiet after ten at night.", room.at);
        // The model's reply, still playing: the lamp may not speak.
        room.walk.lamp_said(room.at);
        for _ in 0..8 {
            room.at += S / 4;
            room.walk.drain_storage_for_test(room.at);
            let note = room
                .walk
                .tick(room.at, 0, false, false, Some(NEAR_MIDDLE), true);
            assert_eq!(note, None);
        }
        // Its turn over, the room quiet for no time at all: the hello now.
        let ended = room.at;
        let mut handed = None;
        while handed.is_none() && room.at < ended + S {
            room.at += S / 4;
            room.walk.drain_storage_for_test(room.at);
            handed = room.walk.tick(
                room.at,
                room.at - ended,
                true,
                false,
                Some(NEAR_MIDDLE),
                true,
            );
        }
        assert_eq!(handed.as_deref(), Some(skill::PREFERENCES_HELLO));
        // Its turn played none of it: said again at once, the lamp having
        // been the last to speak.
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
        assert!(room.walk.bind_opener(boot, turn));
        room.walk
            .invitation_finished(boot, turn, Delivery::Unsaid, room.at);
        room.at += S / 4;
        room.walk.drain_storage_for_test(room.at);
        let again = room
            .walk
            .tick(room.at, 0, true, false, Some(NEAR_MIDDLE), true);
        assert_eq!(again.as_deref(), Some(skill::PREFERENCES_HELLO));

        // No reply at all: the hello [`HELLO_WAIT_US`] after the line.
        let mut room = Room::new("hello-no-reply");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Quiet after ten at night.", room.at);
        assert!(room.wait(4 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(
            room.wait(2 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_HELLO]
        );
    }

    /// The model's own report ends the step with the same done line, and a
    /// line that answers the hello first is not asked it again.
    #[test]
    fn preferences_reported_done_say_the_walks_done_line() {
        let mut room = Room::new("preferences-reported");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk.heard("Yes, say hello when I come in.", room.at);
        room.walk.heard("No quiet hours.", room.at);
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));

        let mut room = Room::new("preferences-reported-call");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "done");
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [skill::PREFERENCES_DONE]);
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
    }

    /// The hello answered before the quiet hours: a line about hello with
    /// a yes or a no is the answer, whichever order they come in.
    #[test]
    fn a_hello_answer_needs_a_yes_or_a_no_in_it() {
        for (n, answer) in [
            "Yes, say hello when I come in.",
            "Please don't greet me.",
            "No hellos please.",
            "Sure, you can say hi.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("hello-first-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(answer, room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                None,
                "{answer}: quiet hours still owed"
            );
            room.walk.heard("Quiet after ten at night.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{answer}"
            );
        }
    }

    /// "Good evening, Lamp." before the quiet hours is a greeting: the step
    /// still owes them after a hello answer (Fourteen's probe on #3673).
    #[test]
    fn a_good_evening_is_not_the_quiet_hours() {
        for (n, opener) in [
            "Good evening, Lamp.",
            "Good morning!",
            "Good afternoon.",
            "Good night, Lamp.",
        ]
        .into_iter()
        .enumerate()
        {
            let mut room = Room::new(&format!("good-evening-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard(opener, room.at);
            room.walk.heard("Yes, you can say hello.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                None,
                "{opener}: quiet hours still owed"
            );
        }
        // A part of the day as an hour still answers.
        for (n, hours) in ["Quiet in the evening.", "After ten at night."]
            .into_iter()
            .enumerate()
        {
            let mut room = Room::new(&format!("evening-hours-{n}"));
            assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
            room.walk.heard("Good evening, Lamp.", room.at);
            room.walk.heard(hours, room.at);
            room.walk.heard("Yes, you can say hello.", room.at);
            room.wait(S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.outcome(Step::Preferences),
                Some(Outcome::Done),
                "{hours}"
            );
        }
    }

    #[test]
    fn a_step_whose_conversation_ended_is_asked_again_not_failed() {
        // lamp-29e7, 27 Oct: `preferences: failed` at 14:22:20, 100 s after
        // the last answered line, the conversation under it over (#3754).
        let mut room = Room::new("conversation-ended");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(5 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        room.walk
            .heard("Please stay quiet after ten at night.", room.at);
        // Nothing more: the conversation ends, the step's time runs out.
        assert_eq!(
            room.wait(95 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_HELLO, PREFERENCES_NOTE]
        );
        assert_eq!(room.outcome(Step::Preferences), None, "not failed");
        assert!(
            room.walk
                .take_records()
                .iter()
                .any(|row| row["why"] == "no conversation" && row["asked_again"] == true)
        );
        // Asked again, it ends on the person's answers.
        room.walk
            .heard("Please stay quiet after ten at night.", room.at);
        room.walk
            .heard("Yes, you can say hello in the morning.", room.at);
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));
    }

    #[test]
    fn a_turn_gone_before_its_first_audio_is_no_ask_and_a_redo_forgets_the_count() {
        // The route failed, the service stopped or a privacy gap came
        // before any of the invitation played: never said (#3754).
        assert_eq!(Delivery::unsettled(false), Delivery::Unsaid);
        assert_eq!(Delivery::unsettled(true), Delivery::Cut);
        let mut room = Room::new("unsaid-redo");
        room.walk.privacy_flow.unsaid = MOST_UNSAID;
        room.walk.privacy_flow.failures = 1;
        room.walk.apply_mailbox("{\"redo\":true}\n", room.at);
        assert_eq!(room.walk.privacy_flow.unsaid, 0);
        assert_eq!(room.walk.privacy_flow.failures, 0);
    }

    #[test]
    fn where_you_sit_guides_only_once() {
        let mut room = Room::new("once");
        room.still = false;
        assert_eq!(room.wait(55 * S, Some(SIDE)), [SIT_NOTE, SIT_TURN]);
        assert_eq!(room.outcome(Step::WhereYouSit), None);
    }

    #[test]
    fn a_failing_step_says_what_to_do_and_moves_on() {
        let mut room = Room::new("fail");
        let far = Framing {
            size: 0.05,
            x: 0.0,
            y: 0.0,
        };
        // A face that never holds still: one guide, then given up on.
        room.still = false;
        assert_eq!(
            room.wait(64 * S, Some(far)),
            [SIT_NOTE, SIT_CLOSER, SIT_FAILED]
        );
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Failed));
        room.still = true;
        assert_eq!(room.walk.kept().steps["where_you_sit"].framing, Some(far));
        assert_eq!(room.wait(4 * S, Some(far)), [WHO_NOTE]);
        // Never answered: asked twice more once its conversation is over
        // (#3754), then, nothing heard, left for later (#3996).
        assert_eq!(room.wait(95 * S, Some(far)), [WHO_NOTE]);
        assert_eq!(room.wait(95 * S, Some(far)), [WHO_NOTE]);
        assert_eq!(
            room.wait(95 * S, Some(far)),
            [crate::onboarding::skill::LATER, PREFERENCES_NOTE]
        );
        assert_eq!(room.outcome(Step::WhoYouAre), Some(Outcome::Later));
    }

    /// The pause drops the step being led; it is asked again after.
    fn asked_again(room: &mut Room) {
        for _ in 0..40 {
            room.at += S;
            assert_eq!(
                room.walk
                    .tick(room.at, 60 * S, true, true, Some(SIDE), true),
                None
            );
        }
        assert!(!room.walk.leading());
    }

    /// The intro is kept as said only when its turn was heard (the
    /// Reviewer-lead's P3 on #4095): cut or never said, the next ask says
    /// it again, and past [`MOST_UNSAID`] such asks it is kept anyway.
    #[test]
    fn the_intro_is_kept_as_said_only_when_heard() {
        for heard in [Delivery::Whole, Delivery::Gapped] {
            let mut room = Room::new("opener-heard");
            assert_eq!(room.wait_played(4 * S, Some(SIDE), heard), [SIT_NOTE]);
            assert!(room.walk.kept().opened, "{heard:?}");
            asked_again(&mut room);
            assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_OFFER]);
        }
        // Cut: each counts toward [`MOST_UNSAID`]; the pause drops the step
        // before a wordless cut's re-say would come
        // ([`an_intro_cut_with_no_words_is_said_again_once`]).
        let mut room = Room::new("opener-unheard");
        for last in [false, false, true] {
            assert_eq!(
                room.wait_played(4 * S, Some(SIDE), Delivery::Cut),
                [SIT_NOTE]
            );
            // The third unheard intro is kept as said: it is not repeated forever.
            assert_eq!(room.walk.kept().opened, last);
            asked_again(&mut room);
        }
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_OFFER]);
    }

    /// An intro's first cut is asked again fresh, once, after the chat's
    /// answer, whether a sound with no words cut it (lamp-52e6, build 11372:
    /// a wordless cut-in stopped it after 100 ms and the step ended on the
    /// face, so nobody heard "Four quick steps") or words did, heard after
    /// the cut or before it (#6217: a noise heard as "And you're late." was
    /// answered and the step ended on the face). The re-said intro cut again
    /// is never said a third time; a touch stop (no line, no words) leaves it
    /// said once. No ask comes within [`START_QUIET_US`] of the lamp's last
    /// words, so the answer plays first.
    #[test]
    fn an_intro_cut_with_no_words_is_said_again_once() {
        for (case, intros_said) in [
            ("wordless", 2),
            ("words", 2),
            ("words-before", 2),
            ("touch", 1),
        ] {
            let mut room = Room::new("opener-cut-wordless");
            let mut notes = Vec::new();
            let mut cut_at = None;
            while room.at < 16 * S {
                room.walk.drain_storage_for_test(room.at);
                // What cut it comes a second after the cut, and the lamp
                // answers it then: its last words.
                if cut_at.is_some_and(|at| room.at >= at + S) {
                    cut_at = None;
                    match case {
                        "wordless" => room.walk.lamp_words(crate::cut_in_wordless::LINE),
                        "words" => room.walk.heard_line("And you're late."),
                        _ => {}
                    }
                    if case != "touch" {
                        room.said = room.at;
                    }
                }
                if let Some(note) = room.walk.tick(
                    room.at,
                    room.at - room.said,
                    true,
                    false,
                    Some(NEAR_MIDDLE),
                    room.still,
                ) {
                    // Each ask waits for quiet; the step's done line may not.
                    assert!(
                        note != SIT_NOTE || room.at - room.said >= START_QUIET_US,
                        "{case}: {note:?} {} us after the lamp's last words, after {notes:?}",
                        room.at - room.said
                    );
                    let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at + 1);
                    if room.walk.bind_opener(boot, turn) {
                        if case == "words-before" {
                            room.walk.heard_line("And you're late.");
                        }
                        room.walk
                            .invitation_finished(boot, turn, Delivery::Cut, room.at);
                        cut_at = Some(room.at);
                    }
                    notes.push(note);
                    room.said = room.at;
                }
                room.at += S / 4;
            }
            let intros = notes.iter().filter(|note| *note == SIT_NOTE).count();
            assert_eq!(intros, intros_said, "{case}: {notes:?}");
            let done = notes.iter().position(|note| note == SIT_DONE);
            let last_intro = notes.iter().rposition(|note| note == SIT_NOTE);
            assert!(done > last_intro, "{case}: {notes:?}");
            if case.starts_with("words") {
                let records = room.walk.take_records();
                assert!(
                    records
                        .iter()
                        .any(|line| line["kind"] == "onboarding_opener"
                            && line["cut_words"] == true
                            && line["asked_again"] == true),
                    "{case}: {records:?}"
                );
            }
        }
    }

    /// An intro never said is said again at once, while the step goes on,
    /// as near's and giving way's unsaid invitations are (jarvis's P3 on
    /// #4120); the third is kept as said, and the step goes on silent. A
    /// heard one after an unsaid one is kept, and not said again.
    #[test]
    fn an_unsaid_intro_is_said_again_at_once_three_times_at_most() {
        let mut room = Room::new("opener-unsaid");
        assert_eq!(
            room.wait_played(10 * S, Some(SIDE), Delivery::Unsaid),
            [SIT_NOTE, SIT_NOTE, SIT_NOTE]
        );
        assert!(room.walk.kept().opened);
        assert!(room.walk.leading());
        let records = room.walk.take_records();
        let agains: Vec<_> = records
            .iter()
            .filter(|line| line["kind"] == "onboarding_opener")
            .map(|line| line["asked_again"].clone())
            .collect();
        assert_eq!(agains, [true, true, false], "{records:?}");

        let mut room = Room::new("opener-unsaid-heard");
        assert_eq!(
            room.wait_played(4 * S, Some(SIDE), Delivery::Unsaid),
            [SIT_NOTE]
        );
        assert!(!room.walk.kept().opened);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(room.walk.kept().opened);
        assert_eq!(room.wait(3 * S, Some(SIDE)), NONE);
    }

    #[test]
    fn the_pause_and_an_empty_room_stop_the_step_being_led() {
        let mut room = Room::new("pause");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(room.walk.leading());
        // Paused: nothing said, the step dropped and asked again after.
        for at in 0..40 {
            assert_eq!(
                room.walk
                    .tick(4 * S + at * S, 60 * S, true, true, Some(SIDE), true),
                None
            );
        }
        assert!(!room.walk.leading());
        assert!(room.walk.kept().steps.is_empty());
        room.at = 44 * S;
        // The intro is said once a walk: asked again, the short line.
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_OFFER]);
        // They leave: after half a minute the step is dropped, and asked
        // again when they are back, with the short line too.
        room.wait(31 * S, None);
        assert!(!room.walk.leading());
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_OFFER]);
        // A restart mid-step keeps that the intro was said.
        let mut restarted = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        assert!(restarted.walk.kept().opened);
        assert_eq!(restarted.wait(4 * S, Some(SIDE)), [SIT_OFFER]);
        // Not at rest: nothing is begun.
        let mut busy = Onboarding::at(file("busy"));
        for at in 0..20 {
            assert_eq!(
                busy.tick(at * S, 60 * S, false, false, Some(SIDE), true),
                None
            );
        }
    }

    /// A walk led to "touch", with Controls' touches on a bus of its own.
    fn at_touch(name: &str) -> (Room, lamp_bus::Publisher, PathBuf) {
        use lamp_msgs::TouchEvent;
        // Short, for the sockets' path limit.
        // Not the reminders tests' `/tmp/lvo-`: the crate's unit tests are one process.
        let root = PathBuf::from(format!("/tmp/lvon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut room = Room::new(name);
        room.walk.touches = Some(
            bus.subscribe_typed(TouchEvent::TOPIC, SUBSCRIBER, TouchEvent::TYPE)
                .unwrap(),
        );
        let says = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.walk.take_gesture(), None);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [TOUCH_NOTE]);
        assert_eq!(room.walk.take_gesture(), None);
        (room, says, root)
    }

    /// [`at_touch`] with touch's PARKED `later` give-up (#4080): the
    /// `later` re-offers (#3996) stay tested through it.
    fn at_touch_later(name: &str) -> (Room, lamp_bus::Publisher, PathBuf) {
        let (mut room, says, root) = at_touch(name);
        room.walk.touch_later = true;
        (room, says, root)
    }

    /// Ticks at the same moment until "touch" has an outcome, or for up to
    /// two seconds while the bus delivers.
    fn until_touch_ends(room: &mut Room) {
        let since = std::time::Instant::now();
        while room.outcome(Step::Touch).is_none()
            && since.elapsed() < std::time::Duration::from_secs(2)
        {
            room.walk.drain_storage_for_test(room.at);
            room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                true,
            );
            room.walk.drain_storage_for_test(room.at);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_touch_on_the_head_after_the_ask_is_done() {
        let (mut room, mut says, root) = at_touch("touched");
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        assert!(!touches.is_empty());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        until_touch_ends(&mut room);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Done));
        // Spoken, never a nod (the owner's #841 decision).
        assert_eq!(room.walk.take_gesture(), None);
        // That it worked is said before the next step is asked (#3769).
        assert_eq!(
            room.wait(8 * S, Some(NEAR_MIDDLE)),
            [TOUCH_DONE, PREFERENCES_NOTE]
        );
        // Only the outcome is kept.
        assert_eq!(room.walk.kept().steps["touch"].framing, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #4080: a pet on the head ends "touch", and the walk steps aside
    /// (`walk` false) so the lamp's own pet response (Head pat wiggle) may
    /// play before the next step is asked. Controls says a pet's first
    /// contact as a head touch, as any hand on the pads.
    #[test]
    fn a_pet_on_the_head_ends_touch_and_lets_the_pet_response_play() {
        let (mut room, mut says, root) = at_touch("petted");
        assert!(room.walk.pending().walk);
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        until_touch_ends(&mut room);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Done));
        assert!(!room.walk.pending().walk, "the pet response may play");
        assert_eq!(
            room.wait(8 * S, Some(NEAR_MIDDLE)),
            [TOUCH_DONE, PREFERENCES_NOTE]
        );
        assert!(room.walk.pending().walk);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A tap is one event, read on one tick (#3756: 3e83 and 29e7, where
    /// taps never counted and only a hand left resting did). A tick that
    /// reads it and then returns before the touch step is looked at, here
    /// with a note owed, as it does too while storage is busy or a privacy
    /// receipt is read, still ends the step on it.
    #[test]
    fn a_tap_read_on_a_tick_that_returns_early_still_ends_touch() {
        let (mut room, mut says, root) = at_touch("tap-early");
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        // The bus delivers, then one tick reads every touch and returns
        // with the note it owed.
        std::thread::sleep(std::time::Duration::from_millis(50));
        room.walk.drain_storage_for_test(room.at);
        room.walk.owed = Some("owed".into());
        assert_eq!(
            room.walk
                .tick(
                    room.at,
                    room.at - room.said,
                    true,
                    false,
                    Some(NEAR_MIDDLE),
                    true
                )
                .as_deref(),
            Some("owed")
        );
        assert_eq!(room.outcome(Step::Touch), None);
        // Nothing more is felt; the next ticks end the step on that tap.
        until_touch_ends(&mut room);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Done));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A touch felt before "touch" is asked never ends it (#3756's latch
    /// holds only what came after the ask).
    #[test]
    fn a_touch_before_the_touch_step_is_asked_is_not_kept() {
        let (mut room, mut says, root) = at_touch("tap-before");
        // Back before the ask: the step is led but not yet asked.
        room.walk.led.as_mut().unwrap().asked_us = None;
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        room.walk.drain_storage_for_test(room.at);
        room.walk.owed = Some("owed".into());
        room.walk.tick(
            room.at,
            room.at - room.said,
            true,
            false,
            Some(NEAR_MIDDLE),
            true,
        );
        assert!(!room.walk.led.as_ref().is_some_and(|led| led.touched));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// With the onboarding file an older updater's `install` writes (before
    /// #3769), a touch still ends the step and the walk goes on, as before:
    /// no line of its own (Reviewer-two's P2 on #3781).
    #[test]
    fn with_the_file_from_before_3769_a_touch_still_ends_the_step() {
        let (mut room, mut says, root) = at_touch("touched-before-3769");
        room.walk.definition = Arc::new(skill::parse(skill::tests::BEFORE_3769).unwrap());
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        until_touch_ends(&mut room);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Done));
        let next = room
            .walk
            .definition
            .note(Step::Preferences, false)
            .to_owned();
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [next]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn touch_is_done_only_by_what_controls_feels() {
        let (mut room, _says, root) = at_touch("touch-forged");
        let done = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "touch", "outcome": "done"}),
        };
        assert!(run(&room.walk.file, &done).0.get("error").is_some());
        std::fs::write(
            mailbox_of(&room.walk.file),
            "{\"step\":\"touch\",\"outcome\":\"done\"}\n",
        )
        .unwrap();
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Touch), None);
        // Skipped is theirs to ask. The walk says which step it skipped,
        // from the record, before the next (#3769); the model is told to
        // say nothing of it.
        let skip = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "touch", "outcome": "skipped"}),
        };
        let (answer, _) = run(&room.walk.file, &skip);
        assert!(
            answer["note"]
                .as_str()
                .unwrap()
                .contains("Say nothing about it")
        );
        assert_eq!(
            room.wait(8 * S, Some(NEAR_MIDDLE)),
            [TOUCH_SKIPPED, PREFERENCES_NOTE]
        );
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Skipped));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #4080, the lead's rule: no pet felt gets one reminder, then the
    /// step fails with its "redo the setup later" line and the walk moves
    /// on (it was `later`, #3996; parked as `touch_later`).
    #[test]
    fn no_pet_is_reminded_once_then_fails_and_the_walk_moves_on() {
        let (mut room, _says, root) = at_touch("untouched");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, TOUCH_FAILED, PREFERENCES_NOTE]
        );
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Failed));
        assert_eq!(room.walk.take_gesture(), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// lamp-52e6, 9 Nov: room noise opens a wordless turn every 7 s, so
    /// 8 s of quiet never comes; the remind is still said before the fail.
    #[test]
    fn a_noisy_room_still_hears_the_touch_remind_before_the_fail() {
        let (mut room, _says, root) = at_touch("noisy");
        let mut notes = Vec::new();
        for _ in 0..10 {
            room.said = room.at;
            notes.extend(room.wait(7 * S, Some(NEAR_MIDDLE)));
        }
        assert_eq!(notes[..2], [TOUCH_REMIND, TOUCH_FAILED]);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Failed));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// When "touch" was asked, by the walk's own record.
    fn touch_asked_us(room: &Room) -> u64 {
        room.walk
            .records
            .iter()
            .rev()
            .find(|record| {
                record["kind"] == "onboarding_step"
                    && record["step"] == "touch"
                    && record["state"] == "asked"
            })
            .and_then(|record| record["at_us"].as_u64())
            .expect("touch asked")
    }

    /// The Reviewer-lead's P2 on #5857: the room's first 3 s of quiet comes
    /// just after 60 s; the remind is said and heard out 8 s before the
    /// fail, never followed at once by it.
    #[test]
    fn a_remind_said_after_a_minute_is_heard_out_before_the_fail() {
        let (mut room, _says, root) = at_touch("late-remind");
        let asked = touch_asked_us(&room);
        let mut notes = Vec::new();
        // Noise every 2.5 s to 58 s: quiet first reaches 3 s at 61 s.
        while room.at < asked + 58 * S {
            room.said = room.at;
            notes.extend(room.wait(5 * S / 2, Some(NEAR_MIDDLE)));
        }
        room.said = asked + 58 * S;
        let mut timed = Vec::new();
        while room.at < asked + 75 * S && timed.len() < 2 {
            for note in room.wait(S / 4, Some(NEAR_MIDDLE)) {
                timed.push((room.at - asked, note));
            }
        }
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(timed.len(), 2, "{timed:?}");
        assert_eq!(timed[0].1, TOUCH_REMIND);
        assert_eq!(timed[1].1, TOUCH_FAILED);
        assert!(timed[0].0 > 60 * S, "{timed:?}");
        assert!(
            timed[1].0 - timed[0].0 >= TOUCH_REMIND_HEARD_US,
            "{timed:?}"
        );
        assert!(timed[1].0 <= 70 * S + S, "{timed:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The same, the quiet first after 62 s: too late to be heard out, so no
    /// remind; the step fails at 70 s.
    #[test]
    fn no_remind_is_said_too_late_to_be_heard_out() {
        let (mut room, _says, root) = at_touch("no-late-remind");
        let asked = touch_asked_us(&room);
        while room.at < asked + 62 * S {
            room.said = room.at;
            assert!(room.wait(3 * S - S / 2, Some(NEAR_MIDDLE)).is_empty());
        }
        room.said = room.at;
        let notes = room.wait(10 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            notes.first().map(String::as_str),
            Some(TOUCH_FAILED),
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Failed));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Back-dates the walk's kept times by `by` seconds, as the clock
    /// moving on would.
    fn back_date(room: &mut Room, by: u64) {
        for kept in room.walk.desired.steps.values_mut() {
            kept.at_unix_s -= by;
            if let Some(at) = kept.offered_at_unix_s.as_mut() {
                *at -= by;
            }
        }
    }

    /// #3996: a step nobody tried is offered again after the walk, at
    /// `later_after_s` and then once after `reoffer_after_s`, twice at most;
    /// a tap during a re-offer does it.
    #[test]
    fn a_step_left_for_later_is_offered_again_after_the_walk_twice_at_most() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, _says, root) = at_touch_later("later");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        // The walk is over: nothing before `later_after_s`.
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        let again = room.walk.definition.note(Step::Touch, true).to_owned();
        let named = room
            .walk
            .definition
            .later_reoffer(Step::Touch)
            .unwrap()
            .to_owned();
        // 30 minutes on: offered again, its line naming the step first, then
        // the step's own re-offer words (the first builder's P2 on #4012).
        back_date(&mut room, 1_801);
        assert_eq!(
            room.wait(4 * S, Some(NEAR_MIDDLE)),
            [named.clone(), again.clone()]
        );
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        // Silent again: later, its count kept, not offered again this sitting.
        assert_eq!(room.wait(61 * S, Some(NEAR_MIDDLE)), [TOUCH_REMIND, later]);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Later));
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        // The next day: once more, and then never again.
        back_date(&mut room, 86_401);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [named, again]);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 2);
        // The last offer's end promises no later: the setup can be redone.
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, crate::onboarding::skill::LAST_LATER]
        );
        back_date(&mut room, 2 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Later));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Seventh's P3 4 on #4192: a `later` re-offer dropped before it was
    /// asked is given back, not counted, and offered again at its usual
    /// spacing from the drop. One dropped after its ask stays spent (the
    /// Reviewer-lead's P2 on #4311): the cap holds, and the last offer's
    /// silent end says the setup can be redone.
    #[test]
    fn a_later_offer_dropped_before_its_ask_is_given_back_and_after_it_spent() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, _says, root) = at_touch_later("later-back");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        let named = room
            .walk
            .definition
            .later_reoffer(Step::Touch)
            .unwrap()
            .to_owned();
        back_date(&mut room, 1_801);
        // Only its naming line out, then the keeper's pause: given back.
        assert_eq!(room.wait(S, Some(NEAR_MIDDLE)), [named]);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        room.walk
            .tick(room.at, 0, true, true, Some(NEAR_MIDDLE), room.still);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 0);
        // Not at once: `later_after_s` from the drop.
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        back_date(&mut room, 1_801);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)).len(), 2);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        // Asked, then nobody there: spent, the step still `later`, and not
        // offered again before `reoffer_after_s`.
        room.wait(31 * S, None);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Later));
        back_date(&mut room, 1_801);
        assert_eq!(room.wait(10 * S, Some(NEAR_MIDDLE)), NONE);
        // A day on, the last offer: its silent end says the setup can be
        // redone, and then it is never offered again.
        back_date(&mut room, 86_401);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)).len(), 2);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 2);
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, crate::onboarding::skill::LAST_LATER]
        );
        back_date(&mut room, 3 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// An owed line whose turn played none of it (on lamp-52e6 a sound took
    /// a re-offer's `later` line 0.46 s in, before its audio) is said again
    /// once the room is quiet, [`MOST_UNSAID`] times in a row at most; one
    /// partly played is never said again.
    #[test]
    fn an_owed_line_whose_turn_played_none_of_it_is_said_again() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, _says, root) = at_touch_later("owed-unsaid");
        assert_eq!(
            room.wait_played(90 * S, Some(NEAR_MIDDLE), Delivery::Unsaid),
            // The next step's first note, never said either, is asked again
            // at once too.
            [
                TOUCH_REMIND,
                later,
                later,
                later,
                PREFERENCES_NOTE,
                PREFERENCES_NOTE,
                PREFERENCES_NOTE
            ]
        );
        std::fs::remove_dir_all(root).unwrap();
        let (mut room, _says, root) = at_touch_later("owed-cut");
        assert_eq!(
            room.wait_played(70 * S, Some(NEAR_MIDDLE), Delivery::Cut),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Who you are, asked: [`WHO_NOTE`] handed out, its turn played as
    /// `delivery` says.
    fn who_asked(name: &str, delivery: Delivery) -> Room {
        let mut room = Room::new(name);
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        let mut notes = Vec::new();
        while notes.is_empty() && room.at < 60 * S {
            notes = room.wait_played(S / 4, Some(NEAR_MIDDLE), delivery);
        }
        assert_eq!(notes, [WHO_NOTE]);
        room
    }

    /// lamp-52e6, build 10507: who_you_are's first note committed, its turn
    /// retired by a room line heard as no words before any audio. Never
    /// heard, it is asked again once the room is quiet, not after
    /// [`STEP_GIVE_UP_US`] of silence.
    #[test]
    fn a_first_note_never_said_is_asked_again_at_once() {
        let mut room = who_asked("first-note-unsaid", Delivery::Unsaid);
        let lost = room.at;
        assert_eq!(room.wait(START_QUIET_US + S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        assert!(room.at - lost < STEP_GIVE_UP_US);
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_note_unsaid"
                    && line["step"] == "who_you_are"
                    && line["said_again"] == true),
            "{records:?}"
        );
        // Heard this time: not said again.
        assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), NONE);
    }

    /// The Reviewer-lead's P3 on #5532: a first note unsaid, but the person
    /// spoke words since the ask, is not asked again with "Nobody has
    /// spoken"; the normal path answers their words.
    #[test]
    fn a_first_note_unsaid_after_words_is_not_asked_again() {
        let mut room = Room::new("first-note-words");
        assert_eq!(room.wait(7 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        let mut note = None;
        while note.is_none() && room.at < 60 * S {
            room.walk.drain_storage_for_test(room.at);
            note = room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                room.still,
            );
            room.at += S / 4;
        }
        assert_eq!(note.as_deref(), Some(WHO_NOTE));
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at);
        assert!(room.walk.bind_opener(boot, turn));
        room.walk.heard_line("Hi there, who is this?");
        room.walk
            .invitation_finished(boot, turn, Delivery::Unsaid, room.at);
        room.said = room.at;
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_note_unsaid"
                    && line["said_again"] == false),
            "{records:?}"
        );
        assert_eq!(room.wait(START_QUIET_US + S, Some(NEAR_MIDDLE)), NONE);
    }

    /// Run 11 on lamp-9adf (30 Nov): with the walk v2, "who you are"'s first
    /// ask was retired unsaid by a line that began right after it was handed
    /// out, and was never heard. A step's first ask is always said whole:
    /// asked again, its own first line, though words were heard since.
    #[test]
    fn the_walk_v2_says_a_first_ask_left_unsaid_again_after_words() {
        let mut room = walk_v2_room("v2-first-unsaid-words");
        room.walk.face_kept = true;
        room.walk.desired.steps.insert(
            Step::WhereYouSit.name().into(),
            Kept {
                outcome: Outcome::Done,
                at_unix_s: unix_ms() / 1_000,
                framing: None,
                offered_at_unix_s: None,
                later_offers: 0,
                ended_at_unix_ms: Some(unix_ms()),
            },
        );
        room.walk.save();
        let mut note = None;
        while note.is_none() && room.at < 60 * S {
            room.walk.drain_storage_for_test(room.at);
            note = room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                room.still,
            );
            room.at += S / 4;
        }
        let first = note.expect("who you are asked");
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at);
        assert!(room.walk.bind_opener(boot, turn));
        room.walk.heard_line("My name is John.");
        room.walk
            .invitation_finished(boot, turn, Delivery::Unsaid, room.at);
        room.said = room.at;
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_note_unsaid"
                    && line["step"] == "who_you_are"
                    && line["said_again"] == true),
            "{records:?}"
        );
        let again = room.wait(START_QUIET_US + S, Some(NEAR_MIDDLE));
        assert_eq!(again, [first], "the step's own first ask, whole");
    }

    /// Run 11 on lamp-9adf (30 Nov): with the walk v2, "who you are"'s first
    /// ask was retired unsaid by a line that began right after it was handed
    /// out, and was never heard. A step's first ask is always said whole:
    /// asked again, its own first line, though words were heard since.
    #[test]
    fn the_walk_v2_says_a_first_ask_cut_again_in_full_after_words() {
        let mut room = walk_v2_room("v2-first-cut-words");
        room.walk.face_kept = true;
        room.walk.desired.steps.insert(
            Step::WhereYouSit.name().into(),
            Kept {
                outcome: Outcome::Done,
                at_unix_s: unix_ms() / 1_000,
                framing: None,
                offered_at_unix_s: None,
                later_offers: 0,
                ended_at_unix_ms: Some(unix_ms()),
            },
        );
        room.walk.save();
        let mut note = None;
        while note.is_none() && room.at < 60 * S {
            room.walk.drain_storage_for_test(room.at);
            note = room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                room.still,
            );
            room.at += S / 4;
        }
        let first = note.expect("who you are asked");
        let (boot, turn) = (BootId::new([3; 16]).unwrap(), room.at);
        assert!(room.walk.bind_opener(boot, turn));
        room.walk.heard_line("My name is John.");
        room.walk
            .invitation_finished(boot, turn, Delivery::Cut, room.at);
        room.said = room.at;
        let records = room.walk.take_records();
        assert!(
            records
                .iter()
                .any(|line| line["kind"] == "onboarding_note_unsaid"
                    && line["step"] == "who_you_are"
                    && line["said_again"] == true),
            "{records:?}"
        );
        let again = room.wait(START_QUIET_US + S, Some(NEAR_MIDDLE));
        assert_eq!(again, [first], "the step's own first ask, whole");
    }

    /// A first note any of which played (whole, or cut by someone speaking)
    /// is not said again while the step waits for its answer.
    #[test]
    fn a_first_note_played_is_not_asked_again() {
        for delivery in [Delivery::Whole, Delivery::Cut] {
            let mut room = who_asked(&format!("first-note-{delivery:?}"), delivery);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), NONE, "{delivery:?}");
        }
    }

    /// The Reviewer-lead's P3s on #4012: an offer that ends unsaid keeps
    /// the count, so the cap holds; and an attempt seen before a restart is
    /// kept, so the step then ends `failed`, never `later`.
    #[test]
    fn the_later_count_outlasts_an_unsaid_offer_and_an_attempt_a_restart() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, _says, root) = at_touch_later("later-kept");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        room.walk
            .desired
            .steps
            .get_mut("touch")
            .unwrap()
            .later_offers = 1;
        room.walk
            .finish(Step::Touch, Outcome::NotAvailable, None, room.at);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        room.walk.finish(Step::Touch, Outcome::Later, None, room.at);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        // An attempt is kept in the progress file and read back.
        room.walk.mark_tried(Step::Preferences);
        assert!(room.walk.was_tried(Step::Preferences));
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(10 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        assert!(!room.walk.was_tried(Step::Preferences), "ended: forgotten");
        let mut redone = Room::new("later-kept-file");
        redone.walk.mark_tried(Step::GivingWay);
        redone.walk.drain_storage_for_test(redone.at);
        assert!(redone.walk.kept().tried.contains(&"giving_way".to_owned()));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The first builder's P2 on #4012: offers left unsaid count, so a step
    /// that came from `later` is offered twice in all, then never again.
    #[test]
    fn unsaid_offers_of_a_later_step_count_and_then_it_is_never_asked_again() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, _says, root) = at_touch_later("later-unsaid");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        // Its first offer left unsaid: `not_available`, the count kept.
        back_date(&mut room, 1_801);
        assert!(!room.wait(4 * S, Some(NEAR_MIDDLE)).is_empty());
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        room.walk
            .finish(Step::Touch, Outcome::NotAvailable, None, room.at);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 1);
        // A day on, offered as `not_available` is, and counted: the second.
        back_date(&mut room, 86_401);
        let said = room.wait(12 * S, Some(NEAR_MIDDLE));
        assert!(!said.is_empty(), "{:?}", room.walk.desired.steps["touch"]);
        assert_eq!(room.walk.desired.steps["touch"].later_offers, 2);
        room.walk
            .finish(Step::Touch, Outcome::NotAvailable, None, room.at);
        // Then never again, however long.
        back_date(&mut room, 3 * 86_401);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::NotAvailable));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_tap_in_a_later_steps_offer_does_it() {
        let later = crate::onboarding::skill::LATER;
        let (mut room, mut says, root) = at_touch_later("later-tap");
        assert_eq!(
            room.wait(61 * S, Some(NEAR_MIDDLE)),
            [TOUCH_REMIND, later, PREFERENCES_NOTE]
        );
        report(&room.walk, "preferences", "done");
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            [skill::PREFERENCES_DONE]
        );
        back_date(&mut room, 1_801);
        let again = room.walk.definition.note(Step::Touch, true).to_owned();
        let named = room
            .walk
            .definition
            .later_reoffer(Step::Touch)
            .unwrap()
            .to_owned();
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [named, again]);
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        // The step already has its `later`: ticked until the tap is taken.
        let since = std::time::Instant::now();
        while room.outcome(Step::Touch) != Some(Outcome::Done)
            && since.elapsed() < std::time::Duration::from_secs(2)
        {
            room.walk.drain_storage_for_test(room.at);
            room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                true,
            );
            room.walk.drain_storage_for_test(room.at);
        }
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Done));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn touch_is_not_available_without_the_bus() {
        let room = walked("touch-no-bus");
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::NotAvailable));
    }

    fn room_sounds_file(room: &Room) -> PathBuf {
        room.walk.file.parent().unwrap().join("room-sounds.json")
    }

    /// A no-slide lamp's walk up to the room sounds question.
    fn asked_room_sounds(name: &str) -> Room {
        let mut room = Room::new(name);
        room.walk.no_slide = true;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [ROOM_SOUNDS_NOTE]);
        room
    }

    #[test]
    fn room_sounds_is_offered_only_on_a_lamp_with_no_slide() {
        assert!(no_slide(Some("no-slide")));
        for value in [None, Some("on"), Some("off"), Some(""), Some("no-slide ")] {
            assert!(!no_slide(value), "{value:?}");
        }
        // A slide lamp, or the switch unset: passed over unspoken.
        let room = walked("room-sounds-slide");
        assert_eq!(room.outcome(Step::RoomSounds), Some(Outcome::NotAvailable));
        assert!(!room_sounds_file(&room).exists());
        assert!(
            ROOM_SOUNDS_NOTE
                .contains("May I notice music and laughter in the room? Nothing is recorded.")
        );
    }

    #[test]
    fn a_yes_to_room_sounds_is_kept_once_and_redo_wipes_it() {
        use std::os::unix::fs::PermissionsExt;
        let mut room = asked_room_sounds("room-sounds-yes");
        report(&room.walk, "room_sounds", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        let path = room_sounds_file(&room);
        let kept: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let at = room.walk.kept().steps["room_sounds"].at_unix_s;
        // With the fresh revision kept for it first (#5500).
        assert_eq!(kept["rev"].as_str().map(str::len), Some(32));
        assert_eq!(
            kept,
            json!({"version":1,"room_sounds":"yes","at_unix_s":at,"by":"voice","rev":kept["rev"]})
        );
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        report(&room.walk, "preferences", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        // A walk rebuilt (a restart, a mute) does not ask again.
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        again.walk.no_slide = true;
        assert_eq!(again.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(path.exists());
        // "Let's redo the setup": the yes goes with every other outcome.
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        assert_eq!(again.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(again.walk.kept().steps.is_empty());
        assert!(!path.exists());
    }

    /// Roll-back safety (#2110): a progress file with a step a later build
    /// added loads here; the known steps are intact, the walk does not ask
    /// them again, and the unknown one is kept as it was.
    #[test]
    fn a_step_this_build_does_not_know_is_read_past_and_kept() {
        let mut room = asked_room_sounds("unknown-step");
        report(&room.walk, "room_sounds", "skipped");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let file = room.walk.file.clone();
        let mut written: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        written["steps"]["a_later_step"] = json!({"outcome":"done","at_unix_s":9});
        std::fs::write(&file, serde_json::to_vec(&written).unwrap()).unwrap();
        let known = room.walk.kept().steps.clone();
        let mut again = Room {
            walk: uncounted(Onboarding::at(file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        again.walk.no_slide = true;
        assert_eq!(again.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        let loaded = again.walk.kept().steps.clone();
        for (name, kept) in &known {
            assert_eq!(loaded.get(name), Some(kept), "{name}");
        }
        assert_eq!(loaded["a_later_step"].outcome, Outcome::Done);
        assert_eq!(loaded.len(), known.len() + 1);
    }

    #[test]
    fn no_or_silence_to_room_sounds_leaves_it_off_and_is_not_asked_again() {
        // No: skipped, kept as an outcome only.
        let mut room = asked_room_sounds("room-sounds-no");
        report(&room.walk, "room_sounds", "skipped");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::RoomSounds), Some(Outcome::Skipped));
        assert!(!room_sounds_file(&room).exists());
        // Silence: failed after ninety seconds and a quiet room.
        let mut room = asked_room_sounds("room-sounds-silence");
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [ROOM_SOUNDS_NOTE]);
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [ROOM_SOUNDS_NOTE]);
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::RoomSounds), Some(Outcome::Failed));
        assert!(!room_sounds_file(&room).exists());
        report(&room.walk, "preferences", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        again.walk.no_slide = true;
        assert_eq!(again.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(!room_sounds_file(&again).exists());
    }

    fn face_expressions_file(room: &Room) -> PathBuf {
        face_expressions_beside(&room_sounds_file(room))
    }

    /// A walk on a lamp whose eyes read faces, up to the face question.
    fn asked_face_expressions(name: &str) -> Room {
        let mut room = Room::new(name);
        room.walk.face_ask = true;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [FACE_EXPRESSIONS_NOTE]);
        room
    }

    #[test]
    fn face_expressions_is_offered_only_with_its_switch_and_kept_where_the_eyes_read() {
        assert_eq!(
            face_expressions_beside(Path::new(ROOM_SOUNDS_PATH)),
            Path::new(FACE_EXPRESSIONS_PATH)
        );
        let room = walked("face-expressions-off");
        assert_eq!(
            room.outcome(Step::FaceExpressions),
            Some(Outcome::NotAvailable)
        );
        assert!(!face_expressions_file(&room).exists());
        assert!(FACE_EXPRESSIONS_NOTE.contains(
            "A yes covers everyone at this lamp. I never say it aloud and keep no pictures."
        ));
    }

    #[test]
    fn a_yes_to_face_expressions_is_kept_once_and_redo_wipes_it() {
        let mut room = asked_face_expressions("face-expressions-yes");
        report(&room.walk, "face_expressions", "done");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        let path = face_expressions_file(&room);
        let at = room.walk.kept().steps["face_expressions"].at_unix_s;
        // Exactly what lamp-eyes' `face_expressions_yes` reads as a yes.
        let rev = lamp_msgs::consent::read(&path, "face_expressions")
            .rev
            .unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            format!(r#"{{"at_unix_s":{at},"by":"voice","face_expressions":"yes","rev":"{rev}","version":1}}"#)
                .as_bytes()
        );
        assert!(!room_sounds_file(&room).exists());
        report(&room.walk, "preferences", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        again.walk.face_ask = true;
        assert_eq!(again.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(path.exists());
        let redo = ToolCall {
            id: "c".into(),
            name: REDO.into(),
            args: json!({"step": "all"}),
        };
        assert!(run(&again.walk.file, &redo).1);
        assert_eq!(again.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(!path.exists());
    }

    #[test]
    fn no_or_silence_to_face_expressions_leaves_it_off_and_is_not_asked_again() {
        let mut room = asked_face_expressions("face-expressions-no");
        report(&room.walk, "face_expressions", "skipped");
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::FaceExpressions), Some(Outcome::Skipped));
        assert!(!face_expressions_file(&room).exists());
        let mut room = asked_face_expressions("face-expressions-silence");
        assert_eq!(
            room.wait(95 * S, Some(NEAR_MIDDLE)),
            [FACE_EXPRESSIONS_NOTE]
        );
        assert_eq!(
            room.wait(95 * S, Some(NEAR_MIDDLE)),
            [FACE_EXPRESSIONS_NOTE]
        );
        assert_eq!(room.wait(95 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        assert_eq!(room.outcome(Step::FaceExpressions), Some(Outcome::Failed));
        assert!(!face_expressions_file(&room).exists());
        report(&room.walk, "preferences", "done");
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let mut again = Room {
            walk: uncounted(Onboarding::at(room.walk.file.clone())),
            at: 0,
            said: 0,
            still: true,
            body_on_bus: false,
        };
        again.walk.face_ask = true;
        assert_eq!(again.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(!face_expressions_file(&again).exists());
    }

    /// lamp-52e6 (30 Oct 08:55, #3769): "Yes. That's fine." to the face
    /// question got the model's words but no `setup_step`, and the step was
    /// asked 3 times and failed. The walk takes a plain yes itself: done,
    /// the same consent file the model's report writes, and its own line.
    #[test]
    fn a_plain_yes_heard_ends_face_expressions_with_the_walks_line() {
        let mut room = asked_face_expressions("face-expressions-heard-yes");
        room.walk.heard("Yes. That's fine.", room.at);
        assert_eq!(
            room.wait(S, Some(NEAR_MIDDLE)),
            [own_line(skill::FACE_EXPRESSIONS_YES.into())]
        );
        assert_eq!(room.outcome(Step::FaceExpressions), Some(Outcome::Done));
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [PREFERENCES_NOTE]);
        // Exactly one worked line: the walk's. The model's note tells it to
        // say nothing after a plain yes or no, and to say the worked line only
        // after a `setup_step` of its own, so the lamp never says it twice.
        let worked = "Got it, I'll notice how people look.";
        assert!(skill::FACE_EXPRESSIONS_YES.contains(worked));
        let (asked, model_path) = FACE_EXPRESSIONS_NOTE
            .split_once("If they answer with a plain yes or no, say nothing and call nothing")
            .expect("the note leaves a plain yes or no to the walk");
        assert!(!asked.contains(worked));
        let (_, after_call) = model_path
            .split_once("For any other answer, call setup_step")
            .expect("the model keeps the other answers");
        assert!(after_call.contains(worked));
        let at = room.walk.kept().steps["face_expressions"].at_unix_s;
        let rev = lamp_msgs::consent::read(&face_expressions_file(&room), "face_expressions")
            .rev
            .unwrap();
        assert_eq!(
            std::fs::read(face_expressions_file(&room)).unwrap(),
            format!(r#"{{"at_unix_s":{at},"by":"voice","face_expressions":"yes","rev":"{rev}","version":1}}"#)
                .as_bytes()
        );
        // The model's late report changes nothing.
        report(&room.walk, "face_expressions", "skipped");
        room.wait(S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::FaceExpressions), Some(Outcome::Done));
    }

    #[test]
    fn a_plain_no_heard_skips_face_expressions_with_no_consent() {
        let mut room = asked_face_expressions("face-expressions-heard-no");
        room.walk.heard("No.", room.at);
        assert_eq!(
            room.wait(S, Some(NEAR_MIDDLE)),
            [own_line(skill::FACE_EXPRESSIONS_NO.into())]
        );
        assert_eq!(room.outcome(Step::FaceExpressions), Some(Outcome::Skipped));
        assert!(!face_expressions_file(&room).exists());
    }

    /// A question, a sound, a polite refusal, a request to repeat or
    /// explain, thinking aloud or a conditional yes is no strict yes or no:
    /// the step stays the model's, and no consent is kept (Fourth's and
    /// Reviewer-three's P2s on #4469).
    #[test]
    fn an_unclear_line_leaves_face_expressions_to_the_model() {
        let mut room = asked_face_expressions("face-expressions-heard-unclear");
        for line in [
            "What do you mean?",
            "Hmm.",
            "Okay, I'd rather you didn't.",
            "Fine, I'd prefer you wouldn't.",
            "Right, I won't want that.",
            "Say that again please.",
            "Please explain what that means.",
            "Okay, let me think about it.",
            "Right, and what pictures do you keep.",
            "Sure, but only when I'm home.",
            "Correct me if I'm wrong, that means a camera.",
        ] {
            room.walk.heard(line, room.at);
            assert!(room.wait(S, Some(NEAR_MIDDLE)).is_empty(), "{line}");
            assert_eq!(room.outcome(Step::FaceExpressions), None, "{line}");
        }
        assert!(!face_expressions_file(&room).exists());
    }

    /// The read-back's yes phrases are no consent: "That's it, forget it."
    /// means never mind, and "That's me." or "You did." answer no face
    /// question (the first builder's P2 on #5677). A plain yes still is one.
    #[test]
    fn the_read_backs_yes_phrases_are_no_consent_to_face_expressions() {
        let mut room = asked_face_expressions("face-expressions-read-back-phrases");
        for line in [
            "That's it, forget it.",
            "That's me.",
            "You did.",
            "You got it.",
        ] {
            room.walk.heard(line, room.at);
            assert!(room.wait(S, Some(NEAR_MIDDLE)).is_empty(), "{line}");
            assert_eq!(room.outcome(Step::FaceExpressions), None, "{line}");
        }
        assert!(!face_expressions_file(&room).exists());
        for (name, yes) in [
            ("face-expressions-plain-yes", "Yes."),
            ("face-expressions-plain-sure", "Sure."),
        ] {
            let mut room = asked_face_expressions(name);
            room.walk.heard(yes, room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [own_line(skill::FACE_EXPRESSIONS_YES.into())],
                "{yes}"
            );
            assert_eq!(
                room.outcome(Step::FaceExpressions),
                Some(Outcome::Done),
                "{yes}"
            );
        }
    }

    /// A yes heard before the face question was handed out is another
    /// step's, never this one's.
    #[test]
    fn a_yes_before_the_face_question_is_not_taken() {
        let mut room = Room::new("face-expressions-early-yes");
        room.walk.face_ask = true;
        assert_eq!(room.wait(8 * S, Some(NEAR_MIDDLE)), [SIT_NOTE, SIT_DONE]);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [WHO_NOTE]);
        report(&room.walk, "who_you_are", "done");
        room.walk.heard("Yes. That's fine.", room.at);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [FACE_EXPRESSIONS_NOTE]);
        assert_eq!(room.outcome(Step::FaceExpressions), None);
        assert!(room.wait(4 * S, Some(NEAR_MIDDLE)).is_empty());
        assert!(!face_expressions_file(&room).exists());
    }

    #[test]
    fn the_nearest_face_is_its_framing() {
        let face = |xmin: f32, ymin: f32, side: f32| lamp_msgs::Face {
            pitch: None,
            looking: None,
            speaking: None,
            id: "f".into(),
            xmin,
            ymin,
            xmax: xmin + side,
            ymax: ymin + side,
            confidence: 1.0,
            yaw: None,
            facing: None,
            follows: None,
        };
        let faces = lamp_msgs::Faces {
            faces: vec![face(0.0, 0.0, 0.1), face(0.4, 0.4, 0.2)],
        };
        let framing = nearest(&faces).unwrap();
        assert!((framing.size - 0.2).abs() < 1e-6);
        assert!(framing.x.abs() < 1e-6 && framing.y.abs() < 1e-6);
        assert_eq!(nearest(&lamp_msgs::Faces { faces: vec![] }), None);
    }

    /// lamp-29e7's re-test, 29 Oct 09:39 (#3702), a parked step told was
    /// asked in the model's own words; lamp-52e6, 6 Nov 13:26 (#5499), told
    /// the walk's two steps, it said "Step one is done: I know where you
    /// sit. Now the second step". The functions name no step and no count,
    /// and a report needs no step: it is the one led now.
    #[test]
    fn the_model_is_told_no_step_and_no_count() {
        let told = tools();
        let text = serde_json::to_string(
            &told
                .iter()
                .map(|tool| json!([tool.name, tool.description, tool.parameters]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        for name in Step::IDS {
            assert!(!text.contains(name), "{name}: {text}");
        }
        for word in ["second", "two", "nine", "giving way", "touch"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
        assert!(
            told[0].description.contains(
                "never name, number, announce, explain or ask a step yourself, never say what \
                 is done or what comes next"
            ),
            "{}",
            told[0].description
        );
        assert_eq!(
            told[0].parameters.as_ref().unwrap()["required"],
            json!(["outcome"])
        );
    }

    /// A report naming no step is the led step's (#5499): "where you sit"
    /// skipped with no step named says its skip, as one named would.
    #[test]
    fn a_report_naming_no_step_is_the_led_steps() {
        let mut room = Room::new("no-step-named");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        let call = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"outcome": "skipped"}),
        };
        let (told, ok) = run(&room.walk.file, &call);
        assert!(ok && told["ok"] == true, "{told}");
        assert_eq!(room.wait(S, None), [WHERE_YOU_SIT_SKIPPED]);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Skipped));
    }

    /// The hello answered, `setup_step` for "preferences" tells the model
    /// there is nothing more to ask: the walk's done line follows (#3769).
    #[test]
    fn preferences_reported_tells_the_model_no_more_questions() {
        let call = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "preferences", "outcome": "done"}),
        };
        let (told, ok) = run(&file("preferences-answer"), &call);
        assert!(ok, "{told}");
        assert_eq!(told, json!({"ok": true, "note": PREFERENCES_ANSWER}));
        assert!(PREFERENCES_ANSWER.contains("at most five words, never with a question"));
    }

    /// #4473 (b): in the owner's language, the walk says its fixed lines in
    /// it and reads the answers by the same rules as English: a question is
    /// no answer, a quiet-hours answer naming a time owes the hello, the
    /// hello's yes closes the step with the walk's done line, and a plain
    /// yes or no answers the face question.
    #[test]
    fn the_walk_hears_and_says_its_lines_in_the_owners_language() {
        use crate::language::Language;
        for (language, question, quiet, put_off, hello_yes, yes, no) in [
            (
                Language::Vietnamese,
                "Giờ yên lặng là gì?",
                "Sau mười giờ tối.",
                "Ừ, để mình nghĩ đã",
                "Vâng ạ.",
                "Có.",
                "Không.",
            ),
            (
                Language::Japanese,
                "静かな時間って何？",
                "夜十時以降。",
                "はい、ちょっと考えさせて",
                "はい、お願いします。",
                "はい。",
                "いいえ。",
            ),
            (
                Language::Chinese,
                "安静时间是什么？",
                "晚上十点以后。",
                "好吧，我想想",
                "好的，谢谢。",
                "好的。",
                "不要。",
            ),
            (
                Language::Korean,
                "조용한 시간이 뭐예요?",
                "밤 열 시 이후요.",
                "네, 잠깐만요",
                "네, 부탁해요.",
                "네.",
                "아니요.",
            ),
            (
                Language::French,
                "C'est quoi, les heures calmes ?",
                "Après dix heures du soir.",
                "Oui, laissez-moi réfléchir",
                "Oui, merci.",
                "Oui.",
                "Non.",
            ),
            (
                Language::Danish,
                "Hvad er stille timer?",
                "Efter klokken ti om aftenen.",
                "Ja, lad mig tænke",
                "Ja tak.",
                "Ja.",
                "Nej.",
            ),
        ] {
            let said = |note: &str| in_language::said(note.to_owned(), Some(language));
            let code = language.code();
            let mut room = Room::new(&format!("language-{code}"));
            room.walk.language = Some(language);
            assert_eq!(
                room.wait(7 * S, Some(NEAR_MIDDLE)),
                [said(SIT_NOTE), said(SIT_DONE)]
            );
            assert_ne!(said(SIT_NOTE), SIT_NOTE);
            assert_eq!(room.wait(20 * S, Some(NEAR_MIDDLE)), [said(WHO_NOTE)]);
            report(&room.walk, "who_you_are", "done");
            assert_eq!(
                room.wait(5 * S, Some(NEAR_MIDDLE)),
                [said(PREFERENCES_NOTE)]
            );
            room.walk.heard(question, room.at);
            room.walk.lamp_said(room.at);
            assert!(room.wait(7 * S, Some(NEAR_MIDDLE)).is_empty(), "{code}");
            room.walk.heard(quiet, room.at);
            room.walk.lamp_said(room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [said(skill::PREFERENCES_HELLO)],
                "{code}"
            );
            assert_eq!(room.outcome(Step::Preferences), None, "{code}");
            // A yes that puts it off is no answer (#4506).
            room.walk.heard(put_off, room.at);
            assert!(room.wait(S, Some(NEAR_MIDDLE)).is_empty(), "{code}");
            assert_eq!(room.outcome(Step::Preferences), None, "{code}");
            room.walk.heard(hello_yes, room.at);
            assert_eq!(
                room.wait(S, Some(NEAR_MIDDLE)),
                [said(skill::PREFERENCES_DONE)],
                "{code}"
            );
            assert_eq!(room.outcome(Step::Preferences), Some(Outcome::Done));

            for (answer, outcome, line) in [
                (yes, Outcome::Done, skill::FACE_EXPRESSIONS_YES),
                (no, Outcome::Skipped, skill::FACE_EXPRESSIONS_NO),
            ] {
                let mut room = Room::new(&format!("language-face-{code}-{outcome:?}"));
                room.walk.language = Some(language);
                room.walk.face_ask = true;
                room.wait(8 * S, Some(NEAR_MIDDLE));
                room.wait(4 * S, Some(NEAR_MIDDLE));
                report(&room.walk, "who_you_are", "done");
                assert_eq!(
                    room.wait(4 * S, Some(NEAR_MIDDLE)),
                    [said(FACE_EXPRESSIONS_NOTE)]
                );
                // A question is no answer: the model keeps the step.
                room.walk.heard(question, room.at);
                assert!(room.wait(S, Some(NEAR_MIDDLE)).is_empty(), "{code}");
                assert_eq!(room.outcome(Step::FaceExpressions), None, "{code}");
                room.walk.heard(answer, room.at);
                assert_eq!(
                    room.wait(S, Some(NEAR_MIDDLE)),
                    [said(&own_line(line.into()))],
                    "{code}"
                );
                assert_eq!(room.outcome(Step::FaceExpressions), Some(outcome));
            }
        }
    }

    /// #8871: the walk Lamp leads by voice, its switch on: the shipped
    /// skill's order with try and make a skill after how you sound, the
    /// file as it is.
    fn walk_v2_room(name: &str) -> Room {
        walk_v2::set_on_for_test(true);
        set_under_way(true);
        let mut room = Room::new(name);
        room.walk.definition =
            Arc::new(skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap());
        room.walk.make_on = true;
        room.walk.set_walk_v2();
        room.walk.desired.walk_v2_evidence_generation = 1;
        room
    }

    /// The walk's first two steps done, kept as committed: touch is next.
    fn walked_to_touch(room: &mut Room) {
        room.walk.desired.walk_id = Some(1);
        room.walk.desired.walk_v2_name_decided = true;
        room.walk.desired.walk_v2_face_receipt = Some(BootId::new([77; 16]).unwrap());
        room.walk.desired.walk_v2_face_target = Some([7; 32]);
        let now = unix_ms() / 1_000;
        for step in [Step::WhereYouSit, Step::WhoYouAre] {
            room.walk.desired.steps.insert(
                step.name().into(),
                Kept {
                    outcome: Outcome::Done,
                    at_unix_s: now,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: Some(unix_ms()),
                },
            );
        }
        room.walk.save();
        room.walk.drain_storage_for_test(room.at);
    }

    /// The walk's first four steps ended `outcome`, kept as committed.
    fn walked_to_try(room: &mut Room, outcome: Outcome) {
        room.walk.desired.walk_v2_name_decided = true;
        room.walk.desired.walk_v2_face_receipt = Some(BootId::new([77; 16]).unwrap());
        room.walk.desired.walk_v2_face_target = Some([7; 32]);
        let now = unix_ms() / 1_000;
        for step in [
            Step::WhereYouSit,
            Step::WhoYouAre,
            Step::Touch,
            Step::HowYouSound,
        ] {
            room.walk.desired.steps.insert(
                step.name().into(),
                Kept {
                    outcome,
                    at_unix_s: now,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: Some(unix_ms()),
                },
            );
        }
        // How you sound done is its sentence part's, which asked.
        room.walk.desired.sentence_prompts = 1;
        room.walk.desired.walk_id = Some(1);
        room.walk.save();
        room.walk.drain_storage_for_test(room.at);
    }

    fn v2_order(room: &Room) -> Vec<Step> {
        room.walk.definition.order.clone()
    }

    fn v2_control(room: &Room, control: &str) -> String {
        json!({"walk":control,"walk_id":room.walk.committed.walk_id,
            "evidence_generation":room.walk.committed.walk_v2_evidence_generation})
        .to_string()
    }

    #[test]
    fn v2_name_timer_ignores_previous_step_and_fenced_playback() {
        let mut room = walk_v2_room("v2-name-receipt");
        room.wait(12 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.led.as_ref().unwrap().step, Step::WhoYouAre);
        room.walk.name_answer_since_us = None;
        let boot = BootId::new([6; 16]).unwrap();
        room.walk.owed_note = OwedNote {
            bindable: true,
            line: Some((
                walk_v2::SIT_DONE.to_owned(),
                Some((Step::WhereYouSit, Some(1))),
            )),
            ..OwedNote::default()
        };
        assert!(room.walk.bind_opener(boot, 10));
        room.walk
            .invitation_finished(boot, 10, Delivery::Whole, room.at);
        assert!(room.walk.name_answer_since_us.is_none());
        room.walk.opener_said = true;
        assert!(room.walk.bind_opener(boot, 11));
        assert!(room.walk.name_invitation.is_some());
        room.walk.fence_walk_evidence();
        room.walk.drain_storage_for_test(room.at);
        room.walk
            .invitation_finished(boot, 11, Delivery::Whole, room.at + 1);
        assert!(room.walk.name_answer_since_us.is_none());
        room.walk.opener_said = true;
        assert!(room.walk.bind_opener(boot, 12));
        room.walk
            .invitation_finished(boot, 12, Delivery::Cut, room.at + 2);
        assert!(room.walk.name_answer_since_us.is_none());
        assert!(room.walk.led.as_ref().unwrap().asked_us.is_none());
        // Advancing three seconds makes the next mailbox read due. Settle
        // that real asynchronous read before expecting the retry's note.
        room.walk.drain_storage_for_test(room.at + 3 * S);
        assert!(
            room.walk
                .tick(
                    room.at + 3 * S,
                    3 * S,
                    true,
                    false,
                    Some(NEAR_MIDDLE),
                    room.still
                )
                .is_some()
        );
        assert!(room.walk.bind_opener(boot, 13));
        room.walk
            .invitation_finished(boot, 13, Delivery::Whole, room.at + 4 * S);
        assert_eq!(room.walk.name_answer_since_us, Some(room.at + 4 * S));
    }

    #[test]
    fn v2_forget_applies_only_to_its_current_verified_identity_and_receipt() {
        let mut room = walk_v2_room("v2-forget-bound");
        walked_to_touch(&mut room);
        let person = lamp_msgs::required_face::PersonId::new("p-0123456789abcdef").unwrap();
        room.walk.desired.walk_v2_face_target = Some(person.target_digest());
        room.walk.save();
        room.walk.drain_storage_for_test(room.at);
        let mut row = json!({"required_face_forgotten":{
            "ticket":{"walk_id":room.walk.committed.walk_id,
                "generation":room.walk.committed.walk_v2_evidence_generation,
                "receipt":room.walk.committed.walk_v2_face_receipt},
            "erased":{"person":"p-0123456789abcdef","before":{"privacy_epoch":1,"reset_generation":2},
                "after":{"privacy_epoch":1,"reset_generation":3}}}});
        room.walk
            .apply_mailbox("{\"face_forgotten\":true}", room.at);
        assert!(room.walk.desired.walk_v2_face_receipt.is_some());
        row["required_face_forgotten"]["erased"]["person"] = json!("p-fedcba9876543210");
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert!(room.walk.desired.walk_v2_face_receipt.is_some());
        row["required_face_forgotten"]["erased"]["person"] = json!("p-0123456789abcdef");
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert!(room.walk.desired.walk_v2_face_receipt.is_none());
        assert!(room.walk.desired.walk_v2_face_target.is_none());
        assert!(!room.walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        assert!(room.walk.voice_paused);
        room.walk.drain_storage_for_test(room.at);
        let generation = room.walk.committed.walk_v2_evidence_generation;
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.walk.desired.walk_v2_evidence_generation, generation);
    }

    #[test]
    fn v2_name_decline_continues_anonymously_but_cannot_complete_face() {
        let mut room = walk_v2_room("v2-no-name");
        room.wait(12 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            room.walk.led.as_ref().map(|led| led.step),
            Some(Step::WhoYouAre)
        );
        room.walk
            .apply_mailbox(&v2_control(&room, "name_declined"), room.at);
        room.walk.drain_storage_for_test(room.at);
        assert!(room.walk.committed.walk_v2_name_decided);
        assert!(room.walk.committed.owner.is_none());
        assert!(!room.walk.voice_paused);
        assert!(room.walk.face_light_hold());
        for outcome in [
            Outcome::Done,
            Outcome::Skipped,
            Outcome::Later,
            Outcome::Failed,
        ] {
            room.walk.finish(Step::WhoYouAre, outcome, None, room.at);
        }
        room.walk.apply_mailbox(
            "{\"step\":\"who_you_are\",\"outcome\":\"done\",\"by\":\"remember_my_face\"}",
            room.at,
        );
        assert!(!room.walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        assert!(room.walk.desired.walk_v2_face_receipt.is_none());
    }

    #[test]
    fn refused_make_changes_the_example_without_completing_or_spending_an_attempt() {
        let mut room = walk_v2_room("v2-make-refused");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        room.walk
            .finish(Step::TrySkill, Outcome::Done, None, room.at);
        room.walk.drain_storage_for_test(room.at);
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.walk.led.as_ref().unwrap().step, Step::MakeSkill);
        let row = json!({"step":"make_skill", "by":"make_skill", "example_refused":true,
            "walk_id":room.walk.committed.walk_id,
            "evidence_generation":room.walk.committed.walk_v2_evidence_generation,
            "face_target":room.walk.committed.walk_v2_face_target});
        for (key, value) in [
            ("walk_id", json!(0)),
            ("evidence_generation", json!(0)),
            ("face_target", json!(vec![8u8; 32])),
            ("by", json!("model_guess")),
            ("outcome", json!("done")),
        ] {
            let mut stale = row.clone();
            stale[key] = value;
            room.walk.apply_mailbox(&stale.to_string(), room.at);
            assert!(!room.walk.desired.walk_v2_make_refused, "{key}");
        }
        room.walk.voice_paused = true;
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert!(!room.walk.desired.walk_v2_make_refused);
        room.walk.voice_paused = false;
        room.walk.apply_mailbox(&row.to_string(), room.at);
        room.walk.drain_storage_for_test(room.at);
        assert!(room.walk.committed.walk_v2_make_refused);
        assert_eq!(room.outcome(Step::MakeSkill), None);
        assert_eq!(room.walk.committed.walk_v2_failures[5], 0);
        assert!(room.walk.committed.walk_v2_failed_calls[1].is_empty());
        assert_eq!(
            room.walk.step_note(Step::MakeSkill, true, false),
            walk_v2::MAKE_FALLBACK
        );
        assert_eq!(
            room.walk.coached_note(Step::MakeSkill, 1),
            walk_v2::MAKE_FALLBACK
        );
        room.walk.publish_state(false);
        assert!(walk_v2::state().unwrap().make_refused);
        let restored: Progress =
            serde_json::from_slice(&std::fs::read(&room.walk.file).unwrap()).unwrap();
        assert!(restored.walk_v2_make_refused);
        let mut off = Room::new("v2-refused-off");
        off.walk.apply_mailbox(&row.to_string(), off.at);
        assert!(!off.walk.desired.walk_v2_make_refused);
    }

    #[test]
    fn v2_actual_failed_exercises_are_bounded_and_stale_rows_do_not_count() {
        let mut room = walk_v2_room("v2-failure-bound");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let mut row = json!({"step":"try_skill","outcome":"failed","by":"light_colour",
            "walk_id":room.walk.committed.walk_id,"evidence_generation":0,
            "face_target":room.walk.committed.walk_v2_face_target,
            "attempt_key":"a".repeat(64)});
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
        row["evidence_generation"] = json!(room.walk.desired.walk_v2_evidence_generation);
        row["by"] = json!("model_guess");
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
        row["by"] = json!("light_colour");
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.walk.desired.walk_v2_failures[4], 1);
        assert_eq!(room.outcome(Step::TrySkill), None);
        room.wait(20 * S, Some(NEAR_MIDDLE));
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(
            room.walk.desired.walk_v2_failures[4], 1,
            "duplicate append is one attempt"
        );
        row["attempt_key"] = json!("b".repeat(64));
        room.walk.apply_mailbox(&row.to_string(), room.at);
        room.walk.drain_storage_for_test(room.at);
        assert_eq!(room.walk.desired.walk_v2_failures[4], 2);
        assert_eq!(room.outcome(Step::TrySkill), Some(Outcome::Later));
        assert_ne!(room.outcome(Step::TrySkill), Some(Outcome::Done));
    }

    #[test]
    fn v2_skill_mailbox_requires_the_durable_enrolled_target_for_success_and_failure() {
        for outcome in ["done", "failed"] {
            let mut room = walk_v2_room(&format!("v2-skill-person-{outcome}"));
            walked_to_try(&mut room, Outcome::Done);
            room.wait(4 * S, Some(NEAR_MIDDLE));
            let row = json!({"step":"try_skill","outcome":outcome,"by":"light_colour",
                "walk_id":room.walk.committed.walk_id,
                "evidence_generation":room.walk.committed.walk_v2_evidence_generation,
                "face_target":room.walk.committed.walk_v2_face_target,
                "attempt_key":"a".repeat(64)});
            for target in [Value::Null, json!(vec![8u8; 32]), json!(vec![7u8; 31])] {
                let mut forged = row.clone();
                forged["face_target"] = target;
                room.walk.apply_mailbox(&forged.to_string(), room.at);
                assert_eq!(room.outcome(Step::TrySkill), None);
                assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
            }
            room.walk.desired.walk_v2_face_target = Some([8; 32]);
            room.walk.apply_mailbox(&row.to_string(), room.at);
            assert_eq!(room.outcome(Step::TrySkill), None);
            assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
            room.walk.desired.walk_v2_face_target = Some([7; 32]);
            room.walk.committed.walk_v2_face_target = None;
            room.walk.apply_mailbox(&row.to_string(), room.at);
            assert_eq!(room.outcome(Step::TrySkill), None);
            assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
            room.walk.committed.walk_v2_face_target = Some([7; 32]);
            let generation = room.walk.desired.walk_v2_evidence_generation;
            room.walk.desired.walk_v2_evidence_generation += 1;
            let mut not_durable = row.clone();
            not_durable["evidence_generation"] =
                json!(room.walk.desired.walk_v2_evidence_generation);
            room.walk.apply_mailbox(&not_durable.to_string(), room.at);
            assert_eq!(room.outcome(Step::TrySkill), None);
            assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
            room.walk.desired.walk_v2_evidence_generation = generation;
            room.walk.apply_mailbox(&row.to_string(), room.at);
            room.walk.drain_storage_for_test(room.at);
            if outcome == "done" {
                assert_eq!(room.outcome(Step::TrySkill), Some(Outcome::Done));
            } else {
                assert_eq!(room.walk.desired.walk_v2_failures[4], 1);
                assert_eq!(room.outcome(Step::TrySkill), None);
            }
        }
    }

    #[test]
    fn v2_delayed_skill_success_cannot_cross_pause_or_redo_generation() {
        let mut room = walk_v2_room("v2-stale-skill");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let row = json!({"step":"try_skill","outcome":"done","by":"light_colour",
            "walk_id":room.walk.committed.walk_id,
            "face_target":room.walk.committed.walk_v2_face_target,
            "evidence_generation":room.walk.desired.walk_v2_evidence_generation});
        room.walk
            .apply_mailbox(&v2_control(&room, "pause"), room.at);
        room.walk.drain_storage_for_test(room.at);
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.outcome(Step::TrySkill), None);
        room.walk
            .apply_mailbox(&v2_control(&room, "resume"), room.at);
        room.wait(6 * S, Some(NEAR_MIDDLE));
        room.walk.apply_mailbox(&row.to_string(), room.at);
        assert_eq!(room.outcome(Step::TrySkill), None);
    }

    #[test]
    fn v2_old_controls_cannot_resume_a_later_pause_or_reset_the_walk() {
        let mut room = walk_v2_room("v2-stale-controls");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let pause = v2_control(&room, "pause");
        let old_redo = json!({"redo":true,"walk_confirmed":true,
            "walk_id":room.walk.committed.walk_id,
            "evidence_generation":room.walk.committed.walk_v2_evidence_generation})
        .to_string();
        room.walk.apply_mailbox("{\"walk\":\"pause\"}", room.at);
        assert!(!room.walk.voice_paused);
        room.walk.apply_mailbox(&pause, room.at);
        room.walk.drain_storage_for_test(room.at);
        assert!(room.walk.voice_paused);
        let old_resume = v2_control(&room, "resume");
        room.walk.apply_mailbox(&old_resume, room.at);
        room.walk.drain_storage_for_test(room.at);
        assert!(!room.walk.voice_paused);
        room.walk
            .apply_mailbox(&v2_control(&room, "pause"), room.at);
        room.walk.drain_storage_for_test(room.at);
        let generation = room.walk.committed.walk_v2_evidence_generation;
        for stale in [&old_resume, &pause, &old_redo] {
            room.walk.apply_mailbox(stale, room.at);
            assert!(room.walk.voice_paused);
            assert_eq!(room.walk.desired.walk_v2_evidence_generation, generation);
            assert!(room.walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        }
        room.walk
            .apply_mailbox(&v2_control(&room, "resume"), room.at);
        assert!(!room.walk.voice_paused);
    }

    #[test]
    fn the_walk_v2_puts_try_and_make_a_skill_after_how_you_sound_in_memory_only() {
        let room = walk_v2_room("v2-order");
        assert_eq!(
            room.walk.definition.order,
            [
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::Touch,
                Step::HowYouSound,
                Step::TrySkill,
                Step::MakeSkill
            ]
        );
        // The shipped file is unchanged: an older build still loads it.
        let shipped = skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap();
        assert_eq!(shipped.order.len(), 4);
        assert!(!shipped.steps.contains_key(&Step::TrySkill));
        // The model may only skip them.
        for step in walk_v2::STEPS {
            assert!(step.reportable(Outcome::Skipped));
            assert!(!step.reportable(Outcome::Done));
            assert!(!step.reportable(Outcome::Failed));
        }
    }

    /// A light call from the person's line ends "try a skill", said "See?
    /// Just ask.", then "make a skill" is asked; the skill
    /// made is read back, and the done line says what was learned.
    #[test]
    fn a_light_call_and_a_skill_made_from_their_lines_end_the_walk_read_back() {
        let mut room = walk_v2_room("v2-walk");
        room.walk.desired.owner = Some("Mia".into());
        walked_to_try(&mut room, Outcome::Done);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [walk_v2::TRY_FIRST]);
        let order = v2_order(&room);
        // A lamp's own turn's light is no try.
        walk_v2::tool_ran(
            &room.walk.file,
            Some(&order),
            "light_colour",
            false,
            &mut json!({"ok": true}),
        );
        room.walk.heard_line("Make it blue.");
        walk_v2::tool_ran(
            &room.walk.file,
            Some(&order),
            "light_colour",
            true,
            &mut json!({"ok": true}),
        );
        let notes = room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(notes, [walk_v2::TRY_DONE, walk_v2::MAKE_FIRST], "{notes:?}");
        assert_eq!(room.outcome(Step::TrySkill), Some(Outcome::Done));
        room.walk.heard_line("Remind me to stand every hour.");
        let mut made = json!({"made": "stand-up-hourly", "on": true,
            "description": "Tells you to stand up every hour.", "next": "I made it."});
        walk_v2::tool_ran(
            &room.walk.file,
            Some(&order),
            crate::made_skill::MAKE,
            true,
            &mut made,
        );
        assert_eq!(made["next"], walk_v2::MAKE_READ_BACK_NEXT);
        let notes = room.wait(8 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            notes,
            [
                "(Say only this, nothing before or after it: \"I made stand up hourly: it tells you to stand up every hour. You can change it any time in the app.\")",
                "(Say only this, nothing before or after it: \"All done, Mia! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!\")",
            ],
            "{notes:?}"
        );
        assert_eq!(room.outcome(Step::MakeSkill), Some(Outcome::Done));
        assert_eq!(room.walk.under_way(), Some(false));
        // The app hears every step's outcome, and the walk's steps.
        let pending = room.walk.pending();
        let ended: Vec<_> = pending
            .steps_ended
            .iter()
            .map(|e| e.step.as_str())
            .collect();
        assert!(
            ended.contains(&"try_skill") && ended.contains(&"make_skill"),
            "{ended:?}"
        );
        // No touch pads nor near-call evidence in this room: not offered.
        assert_eq!(
            pending.walk_steps,
            [
                "where_you_sit",
                "who_you_are",
                "touch",
                "how_you_sound",
                "try_skill",
                "make_skill"
            ]
        );
    }

    /// Evidence while another step is led, or a model's own done, ends
    /// nothing: only the walk's evidence while the step is asked.
    #[test]
    fn a_light_call_before_try_a_skill_or_a_models_done_ends_nothing() {
        let mut room = walk_v2_room("v2-not-led");
        walked_to_try(&mut room, Outcome::Done);
        let order = v2_order(&room);
        walk_v2::tool_ran(
            &room.walk.file,
            Some(&order),
            "light_colour",
            true,
            &mut json!({"ok": true}),
        );
        room.walk.drain_storage_for_test(room.at);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [walk_v2::TRY_FIRST]);
        assert_eq!(room.outcome(Step::TrySkill), None);
        let call = ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: json!({"step": "try_skill", "outcome": "done"}),
        };
        let (answer, _) = run_in(&room.walk.file, &call, Some(&order));
        assert!(
            answer.get("error").is_some() || answer["ok"] == true,
            "{answer}"
        );
        room.walk.apply_mailbox("{\"outcome\":\"done\"}\n", room.at);
        room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::TrySkill), None);
        // The model cannot manufacture a successful exercise or skip one.
        // The runner owns the bounded incomplete exit.
        let skip = ToolCall {
            id: "skip".into(),
            name: STEP.into(),
            args: json!({"step":"try_skill","outcome":"skipped"}),
        };
        let (answer, _) = run_in(&room.walk.file, &skip, Some(&order));
        assert!(answer.get("error").is_some());
        room.wait(2 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::TrySkill), None);
    }

    /// Silence (#8871 phase 2, the owner): one simpler reminder after 10 s
    /// of quiet, then asked again, coached, a new line each time, the gaps
    /// growing gently (15, 25, 40, then 60 s): never stuck more than 30 s
    /// at first, never left for later.
    #[test]
    fn a_silent_try_has_one_reminder_and_bounded_retries_then_later() {
        let mut room = walk_v2_room("v2-silent");
        walked_to_try(&mut room, Outcome::Done);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [walk_v2::TRY_FIRST]);
        let said = room.wait(5 * 60 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::TrySkill), Some(Outcome::Later));
        assert_eq!(room.walk.desired.walk_v2_failures[4], 0);
        // One reminder and one new attempt, then a truthful exit.
        assert_eq!(
            said.iter()
                .filter(|line| line.as_str() == walk_v2::TRY_FIRST)
                .count(),
            2
        );
        assert!(said.iter().any(|line| line == walk_v2::LATER));
        assert!(said.iter().any(|line| line == walk_v2::MAKE_FIRST));
        assert_eq!(room.walk.next_step(), Some(Step::MakeSkill));
    }

    /// The owner's rule: with the walk Lamp leads by voice, a step tried
    /// and not done, or left for later, is asked again; without it, failed
    /// or later as before.
    #[test]
    fn with_the_walk_v2_a_step_not_done_is_asked_again_only_with_its_switch() {
        for v2 in [false, true] {
            let mut room = if v2 {
                walk_v2_room("v2-failed")
            } else {
                Room::new("v1-failed")
            };
            room.walk
                .finish(Step::Touch, Outcome::Failed, None, room.at);
            room.walk
                .finish(Step::WhereYouSit, Outcome::Failed, None, room.at);
            room.walk
                .finish(Step::MakeSkill, Outcome::Later, None, room.at);
            room.walk.save();
            room.walk.drain_storage_for_test(room.at);
            // Phase 2: every walk step is needed, so none ends failed or
            // later; each is asked again.
            let ended = (!v2).then_some(Outcome::Failed);
            assert_eq!(room.outcome(Step::Touch), ended);
            assert_eq!(room.outcome(Step::WhereYouSit), ended);
            assert_eq!(room.outcome(Step::MakeSkill), Some(Outcome::Later));
        }
    }

    /// Wi-Fi is step one (#8871): the first ask is "Step 2 of n:", the last
    /// "Step n of n, the last one:", and the state lines count from the
    /// real state.
    #[test]
    fn the_walk_v2_keeps_six_public_ids_without_speaking_counts() {
        let mut room = walk_v2_room("v2-counted");
        room.walk.counted = true;
        room.walk.set_near_available(true);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [walk_v2::SIT_FIRST]);
        assert_eq!(room.walk.pending().walk_steps.len(), 6);
        for words in ["Which step are we on?", "Is setup done?", "How many more?"] {
            let line = walk_v2::state_words(words).unwrap();
            assert!(line.contains("Where you sit"), "{line}");
            assert!(
                !line.contains("step 2") && !line.contains("of 6") && !line.contains("Wi-Fi"),
                "{line}"
            );
        }
        assert!(walk_v2::state().is_some_and(|lines| lines.waits));
        room.wait(GONE_US + S, None);
        assert!(walk_v2::state().is_some_and(|lines| !lines.waits));
        walk_v2::set_state(None);
    }

    /// The owner, 30 Nov: the phone moves to a step's page when Lamp starts
    /// saying its ask. The app is told the step asked only once a turn that
    /// asks it is playing: never while the step is only led or its ask
    /// queued (run 12 on lamp-9adf), never on another step's words (run 11:
    /// "Step 6 of 7" taken for make a skill).
    #[test]
    fn the_app_is_told_a_step_asked_when_its_ask_starts_playing() {
        let mut room = walk_v2_room("v2-asked");
        let mut note = None;
        while note.is_none() && room.at < 10 * S {
            room.walk.drain_storage_for_test(room.at);
            note = room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                room.still,
            );
            room.at += S / 4;
        }
        assert!(note.is_some(), "where you sit asked");
        // Handed out, not playing: not told.
        assert!(room.walk.pending().asking.is_none());
        let boot = BootId::new([3; 16]).unwrap();
        assert!(room.walk.bind_opener(boot, 1));
        assert!(room.walk.pending().asking.is_none(), "bound, not playing");
        // Another turn playing tells nothing.
        room.walk.turn_sounded(boot, 7);
        assert!(room.walk.pending().asking.is_none());
        // Its first audio at the speaker: told, now.
        let first_at = std::time::Instant::now();
        room.walk.invitation_sounded(boot, 1);
        let asked = room.walk.pending().asking.expect("told");
        let first = first_at.elapsed();
        assert_eq!(asked.step, "where_you_sit");
        let mut repeated = Vec::with_capacity(1_000);
        for _ in 0..1_000 {
            let at = std::time::Instant::now();
            room.walk.invitation_sounded(boot, 1);
            assert_eq!(
                room.walk.pending().asking.as_ref().map(|a| a.step.as_str()),
                Some("where_you_sit")
            );
            repeated.push(at.elapsed());
        }
        repeated.sort_unstable();
        eprintln!(
            "carryover host accepted-playback to pending: first={first:?}, repeated p95={:?}, n=1000; excludes Cloud polling, network and phone rendering",
            repeated[950]
        );
        assert!(repeated[950] < std::time::Duration::from_millis(1));
        let wire = serde_json::to_value(room.walk.pending()).unwrap();
        assert_eq!(wire["asking"]["step"], "where_you_sit");
        assert!(wire["walk_steps"].is_array());
        // Cloud may first look only after the step closes. Its cached ask
        // must not reopen that page, including after a reconnect.
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, Some(NEAR_MIDDLE), room.at);
        room.walk.drain_storage_for_test(room.at);
        assert!(room.walk.pending().asking.is_none());
        assert!(
            room.walk
                .pending()
                .steps_ended
                .iter()
                .any(|end| end.step == "where_you_sit")
        );
        room.walk.turn_sounded(boot, 1);
        assert!(
            room.walk.pending().asking.is_none(),
            "late playback cannot reopen it"
        );
        // Switch off: no `asking`.
        let mut off = Room::new("v2-asked-off");
        off.wait(4 * S, Some(NEAR_MIDDLE));
        assert!(off.walk.pending().asking.is_none());
    }

    /// The walk's next note handed out, bound to `turn`: what it said.
    fn next_note_bound(room: &mut Room, boot: BootId, turn: u64) -> String {
        let until = room.at + 20 * S;
        while room.at < until {
            room.walk.drain_storage_for_test(room.at);
            if let Some(note) = room.walk.tick(
                room.at,
                room.at - room.said,
                true,
                false,
                Some(NEAR_MIDDLE),
                room.still,
            ) {
                room.said = room.at;
                assert!(room.walk.bind_opener(boot, turn), "{note}");
                return note;
            }
            room.at += S / 4;
        }
        panic!("no note handed out");
    }

    fn asking(room: &Room) -> Option<(String, u64)> {
        room.walk
            .pending()
            .asking
            .map(|asked| (asked.step, asked.at))
    }

    /// Mobile, 9 Dec: on walk v1 the app moved to step N on N-1's end,
    /// while the lamp had not begun N. Each step is told asked only once its
    /// own first line plays, in walk v1 too, with no v2 fields; a redo of
    /// one step tells it again, and a redo of the whole walk tells its first
    /// step with the new walk's id.
    #[test]
    fn walk_v1_tells_each_step_asked_as_its_first_line_plays() {
        let mut room = Room::new("v1-asked");
        let boot = BootId::new([3; 16]).unwrap();
        next_note_bound(&mut room, boot, 1);
        assert_eq!(asking(&room), None, "bound, not playing");
        room.walk.turn_sounded(boot, 7);
        assert_eq!(asking(&room), None, "another turn playing");
        room.walk.turn_sounded(boot, 1);
        let (step, first_at) = asking(&room).expect("told");
        assert_eq!(step, "where_you_sit");
        let wire = serde_json::to_value(room.walk.pending()).unwrap();
        assert_eq!(wire["asking"]["step"], "where_you_sit");
        assert!(wire["asking"].get("tries").is_none(), "{wire}");
        assert!(
            wire.get("walk_steps")
                .is_none_or(|steps| steps.as_array().is_some_and(Vec::is_empty))
        );
        room.walk
            .invitation_finished(boot, 1, Delivery::Whole, room.at);
        room.walk
            .finish(Step::WhereYouSit, Outcome::Done, Some(NEAR_MIDDLE), room.at);
        room.walk.drain_storage_for_test(room.at);
        assert_eq!(asking(&room), None, "its end closes it");
        let walk_id = room.walk.pending().walk_id.expect("dated");
        // The next step: nothing until its own first line plays.
        let note = next_note_bound(&mut room, boot, 2);
        assert_eq!(note, WHO_NOTE);
        assert_eq!(
            asking(&room),
            None,
            "the step before's end alone moves nothing"
        );
        room.walk.turn_sounded(boot, 2);
        assert_eq!(
            asking(&room).map(|(step, _)| step).as_deref(),
            Some("who_you_are")
        );
        room.walk
            .invitation_finished(boot, 2, Delivery::Whole, room.at);
        room.walk.finish(
            Step::WhoYouAre,
            Outcome::Skipped,
            Some(NEAR_MIDDLE),
            room.at,
        );
        room.walk.drain_storage_for_test(room.at);
        // A redo of one step: asked again, the same walk.
        post(&room.walk.file, &json!({"redo_step": "who_you_are"})).unwrap();
        let note = next_note_bound(&mut room, boot, 3);
        assert_eq!(note, WHO_NOTE);
        room.walk.turn_sounded(boot, 3);
        let (step, again_at) = asking(&room).expect("asked again");
        assert_eq!(step, "who_you_are");
        assert!(again_at >= first_at);
        assert_eq!(room.walk.pending().walk_id, Some(walk_id));
        // A redo of the whole walk: its first step asked, a new walk.
        post(&room.walk.file, &json!({"redo": true})).unwrap();
        let note = next_note_bound(&mut room, boot, 4);
        assert_eq!(note, SIT_NOTE);
        room.walk.turn_sounded(boot, 4);
        assert_eq!(
            asking(&room).map(|(step, _)| step).as_deref(),
            Some("where_you_sit")
        );
        let new_walk = room.walk.desired.walk_id.expect("dated");
        assert_ne!(new_walk, walk_id);
    }

    fn controlled_by(room: &Room) -> String {
        room.walk
            .pending()
            .app_walk
            .map(|walk| walk.controlled_by)
            .unwrap_or_default()
    }

    /// The owner, 11 Dec: led from the app the walk has no "how you sound"
    /// (where you sit, who you are, touch, then the closing). An older
    /// app's `go how_you_sound` is still taken: told asked, then done, with
    /// nothing said or listened for, no near-call bar written and no why.
    /// Switch off: the step stays in the order.
    #[test]
    fn led_from_the_app_how_you_sound_is_out_of_the_walk_and_an_old_go_ends_it_done() {
        use app_leads::Command;
        let mut off = Room::new("app-leads-call-off");
        off.walk.set_app_leads_order();
        assert!(off.walk.definition.order.contains(&Step::HowYouSound));

        let mut room = Room::new("app-leads-no-call");
        room.walk.app.on = true;
        room.walk.set_app_leads_order();
        assert!(!room.walk.definition.order.contains(&Step::HowYouSound));
        assert!(room.walk.definition.order.contains(&Step::Touch));
        room.walk
            .app_command(Command::Lead { walk_id: 77 }, room.at);
        room.wait(S, Some(SIDE));
        let pending = room.walk.pending();
        assert!(!pending.walk_steps.iter().any(|step| step == "how_you_sound"));
        assert!(
            !pending
                .app_walk
                .expect("the app's walk")
                .order
                .iter()
                .any(|step| step == "how_you_sound")
        );
        // An older app's go: asked first, nothing said, then done.
        room.walk.app_command(
            Command::Go {
                step: Step::HowYouSound,
            },
            room.at,
        );
        let notes = room.wait(S, Some(SIDE));
        assert_eq!(notes, NONE);
        assert!(room.walk.near_pending().is_none(), "no prompt offered");
        assert!(!room.walk.near_waits_for_call(), "a call is a request");
        assert_eq!(
            asking(&room).map(|(step, _)| step).as_deref(),
            Some("how_you_sound")
        );
        assert_eq!(room.outcome(Step::HowYouSound), None);
        let notes = room.wait(4 * S, Some(SIDE));
        assert_eq!(notes, NONE, "nothing said, no re-prompt");
        assert_eq!(room.outcome(Step::HowYouSound), Some(Outcome::Done));
        assert!(room.walk.desired.near_call_tries.is_empty());
        let ended = room.walk.pending().steps_ended;
        let call = ended
            .iter()
            .find(|end| end.step == "how_you_sound")
            .expect("told ended");
        assert_eq!((call.outcome.as_str(), call.why.as_deref()), ("done", None));
        assert_eq!(asking(&room), None);
        // A "Hey Lamp" line is never the step's.
        assert!(room.walk.near_text_call(room.at, room.at + S).is_err());
    }

    /// The owner, 11 Dec: led from the app, the closing of a finished walk,
    /// and the line of one the app stopped, end with how to call the lamp,
    /// the call and the question in one breath, in the owner's language;
    /// never with the switch off.
    #[test]
    fn led_from_the_app_the_closing_ends_with_how_to_call_the_lamp() {
        let mut room = Room::new("app-leads-closing");
        room.walk.closing = Some(skill::PREFERENCES_DONE.to_owned());
        assert_eq!(
            room.walk.closing_line().as_deref(),
            Some(skill::PREFERENCES_DONE),
            "switch off"
        );
        room.walk.app.on = true;
        let line = room.walk.closing_line().expect("closing");
        assert!(
            line.ends_with(&format!(" {}\")", app_leads::CALL_GUIDE)),
            "{line}"
        );
        assert!(line.starts_with(FIXED_OPENING) && fixed_words(&line).is_some());
        let vietnamese = in_language::said(line, Some(crate::language::Language::Vietnamese));
        assert!(
            vietnamese.ends_with(
                " Khi cần mình, bạn chỉ cần nói 'Hey Lamp' rồi hỏi luôn điều bạn muốn, ví dụ 'Hey Lamp, mấy giờ rồi?'\")"
            ),
            "{vietnamese}"
        );
        assert!(!vietnamese.contains("All done"), "{vietnamese}");
        // The app's stop: its own line, then the same sentence.
        room.walk.closing = Some(app_leads::STOPPED_SKIPPED.to_owned());
        let stopped = room.walk.closing_line().expect("stop's line");
        assert!(
            stopped.ends_with(&format!(
                "any time. {}\")",
                app_leads::CALL_GUIDE
            )),
            "{stopped}"
        );
        assert_eq!(
            in_language::said(stopped, Some(crate::language::Language::Vietnamese)),
            "(Say only this, nothing before or after it: \"Không sao, bạn có thể làm lại phần cài đặt trong app bất cứ lúc nào. Khi cần mình, bạn chỉ cần nói 'Hey Lamp' rồi hỏi luôn điều bạn muốn, ví dụ 'Hey Lamp, mấy giờ rồi?'\")"
        );
    }

    /// The owner, 9 Dec (`LAMP_ONBOARDING_APP_LEADS`): the phone leads the
    /// walk step by step and the lamp only runs the step it is told, then
    /// waits. A step again after its end is a redo of it; a redo by voice is
    /// asked of the app; no word from the app for 30 s and the lamp goes on
    /// by itself; a later ask takes the lead back from the next step; the
    /// closing waits for the app's finish.
    #[test]
    fn the_app_leads_the_walk_step_by_step_and_the_lamp_waits() {
        use app_leads::Command;
        let mut room = Room::new("app-leads");
        room.walk.app.on = true;
        // Not begun: the lamp waits for the app's start, saying nothing.
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE);
        room.walk
            .app_command(Command::Lead { walk_id: 42 }, room.at);
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE, "no go yet");
        assert_eq!(controlled_by(&room), "app");
        assert_eq!(room.walk.desired.walk_id, Some(42));
        // The step it is told, and nothing after it.
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        assert_eq!(room.wait(10 * S, Some(SIDE)), [WHERE_YOU_SIT_SKIPPED]);
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        // Another step while one runs is not taken.
        room.walk.app_command(
            Command::Go {
                step: Step::Preferences,
            },
            room.at,
        );
        assert_eq!(room.walk.app.permitted, Some(Step::WhoYouAre));
        // A redo by voice meanwhile: asked of the app, nothing redone.
        post(&room.walk.file, &json!({"redo": true})).unwrap();
        room.wait(S, Some(SIDE));
        assert_eq!(
            room.walk.app.asked.as_ref().map(|(what, _)| what.as_str()),
            Some("all")
        );
        assert_eq!(
            room.walk
                .pending()
                .app_walk
                .and_then(|walk| walk.asked)
                .map(|asked| asked.redo),
            Some("all".to_owned())
        );
        assert_eq!(
            room.outcome(Step::WhereYouSit),
            Some(Outcome::Skipped),
            "nothing redone"
        );
        report(&room.walk, "who_you_are", "skipped");
        room.wait(10 * S, Some(SIDE));
        assert_eq!(
            room.outcome(Step::Preferences),
            None,
            "never moved on by itself"
        );
        // A step again after its end: redone.
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        // No word from the app for 30 s: never on by itself (the owner, 10
        // Dec): the walk paused, one short line, then nothing.
        let notes = room.wait(app_leads::WAIT_US + 5 * S, Some(SIDE));
        assert_eq!(
            notes.last().map(String::as_str),
            Some(app_leads::STOPPED_CLOSED),
            "{notes:?}"
        );
        assert!(!notes.iter().any(|note| note == PREFERENCES_NOTE));
        assert!(room.walk.pending().app_walk.is_some_and(|walk| walk.paused));
        assert_eq!(room.wait(60 * S, Some(SIDE)), NONE, "never on by itself");
        assert_eq!(room.outcome(Step::Preferences), None);
        // The app back: its start leads on, its go runs the next step, and
        // the closing waits for its finish.
        room.walk
            .app_command(Command::Lead { walk_id: 42 }, room.at);
        assert_eq!(controlled_by(&room), "app");
        assert!(!room.walk.pending().app_walk.is_some_and(|walk| walk.paused));
        room.walk.app_command(
            Command::Go {
                step: Step::Preferences,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [PREFERENCES_NOTE]);
        report(&room.walk, "preferences", "skipped");
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE, "the closing waits");
        room.walk.app_command(Command::Finish, room.at);
        assert_eq!(room.wait(4 * S, Some(SIDE)).len(), 1, "the closing");
        assert_eq!(controlled_by(&room), "lamp");
    }

    /// The owner, 11 Dec: the app's `stop` `closed` ends onboarding for
    /// good, as `skipped` does: the step running cut and told `stopped`,
    /// the skip's own line and nothing after it, `onboarding.done` with
    /// `skipped`, nothing offered again by voice.
    #[test]
    fn the_apps_stop_closed_ends_the_walk_as_skipped() {
        use app_leads::Command;
        let mut room = Room::new("app-stop-closed");
        room.walk.app.on = true;
        room.walk
            .app_command(Command::Lead { walk_id: 50 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        room.walk
            .app_command(Command::Stop { skipped: false }, room.at);
        let line = room.walk.with_call_guide(app_leads::STOPPED_SKIPPED);
        assert_eq!(room.wait(6 * S, Some(SIDE)), [line]);
        let pending = room.walk.pending();
        let walk = pending.app_walk.as_ref().expect("the app's walk");
        assert!(walk.skipped && !walk.paused, "{walk:?}");
        assert_eq!(walk.controlled_by, "lamp");
        assert!(pending.done_at_unix_ms.is_some(), "onboarding.done");
        assert!(
            pending
                .steps_ended
                .iter()
                .any(|end| end.step == "who_you_are" && end.outcome == app_leads::STOPPED),
            "{:?}",
            pending.steps_ended
        );
        for step in room.walk.definition.order.clone() {
            assert_eq!(room.outcome(step), Some(Outcome::Later), "{step:?}");
        }
        assert_eq!(room.walk.under_way(), Some(false));
        assert_eq!(room.wait(90 * S, Some(SIDE)), NONE, "nothing after it");
        room.walk.app_command(Command::Seen, room.at);
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE, "never resumed");
    }

    /// Before 11 Dec a `stop closed` paused the walk; now only the app's
    /// silence does ([`Onboarding::app_stop`] with `closed`): one short
    /// line, the step `stopped`, and the app's `start` and `go` lead on.
    #[test]
    fn the_apps_silence_pauses_the_walk_until_it_leads_on() {
        use app_leads::Command;
        let mut room = Room::new("app-quiet-paused");
        room.walk.app.on = true;
        room.walk
            .app_command(Command::Lead { walk_id: 50 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        room.walk.app_stop(false, room.at);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [app_leads::STOPPED_CLOSED]);
        let pending = room.walk.pending();
        assert!(pending.app_walk.as_ref().is_some_and(|walk| walk.paused));
        assert!(
            pending
                .steps_ended
                .iter()
                .any(|end| end.step == "who_you_are" && end.outcome == app_leads::STOPPED),
            "{:?}",
            pending.steps_ended
        );
        assert_eq!(room.outcome(Step::WhoYouAre), None, "not ended");
        assert_eq!(room.wait(90 * S, Some(SIDE)), NONE, "paused, no fallback");
        // The app's `get`s keep nothing going: still paused.
        room.walk.app_command(Command::Seen, room.at);
        assert_eq!(room.wait(10 * S, Some(SIDE)), NONE);
        room.walk
            .app_command(Command::Lead { walk_id: 50 }, room.at);
        let pending = room.walk.pending();
        assert!(!pending.app_walk.as_ref().is_some_and(|walk| walk.paused));
        assert!(!pending.steps_ended.iter().any(|end| end.outcome == app_leads::STOPPED));
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
    }

    /// Mobile on #9839, 10 Dec: the app's `stop` `skipped` ends the walk:
    /// the steps not ended left for later, its own line instead of the
    /// closing, the walk dated, and `skipped` for `onboarding.done`.
    #[test]
    fn the_apps_stop_skipped_ends_the_walk_with_its_own_line() {
        use app_leads::Command;
        let mut room = Room::new("app-stop-skipped");
        room.walk.app.on = true;
        room.walk
            .app_command(Command::Lead { walk_id: 51 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        room.walk
            .app_command(Command::Stop { skipped: true }, room.at);
        let notes = room.wait(6 * S, Some(SIDE));
        let line = room.walk.with_call_guide(app_leads::STOPPED_SKIPPED);
        assert_eq!(notes, [line], "{notes:?}");
        for step in room.walk.definition.order.clone() {
            assert_eq!(room.outcome(step), Some(Outcome::Later), "{step:?}");
        }
        let pending = room.walk.pending();
        assert!(pending.app_walk.as_ref().is_some_and(|walk| walk.skipped));
        assert!(
            pending
                .steps_ended
                .iter()
                .any(|end| end.step == "where_you_sit" && end.outcome == app_leads::STOPPED),
            "{:?}",
            pending.steps_ended
        );
        assert_eq!(controlled_by(&room), "lamp");
    }

    /// Mobile's question on #9839, 10 Dec: `stop closed` while the photos
    /// run, then the app's `go` of "where you sit": with all four kept this
    /// walk the step is done at once with one line, never taken again, and
    /// the photos are kept under the name; with some missing it is asked
    /// again and they begin (the missing angles only, `face_angles`).
    #[test]
    fn where_you_sit_again_after_a_pause_reuses_the_photos_kept() {
        use app_leads::Command;
        set_face_photos_for_test(Some(true));
        for complete in [true, false] {
            SIT_PHOTOS_FOR_TEST.set(Some(true));
            SIT_PHOTOS_SETTLED.with(|settled| settled.borrow_mut().clear());
            let mut room = Room::new(if complete { "sit-again-all" } else { "sit-again-some" });
            room.walk.app.on = true;
            room.walk
                .app_command(Command::Lead { walk_id: 60 }, room.at);
            room.walk.app_command(
                Command::Go {
                    step: Step::WhereYouSit,
                },
                room.at,
            );
            assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
            room.wait(8 * S, Some(NEAR_MIDDLE));
            assert_eq!(room.walk.sit_photos, SitPhotos::Running);
            room.walk
                .app_stop(false, room.at);
            assert_eq!(room.wait(4 * S, Some(SIDE)), [app_leads::STOPPED_CLOSED]);
            assert_eq!(room.walk.sit_photos, SitPhotos::Idle);
            assert_eq!(room.outcome(Step::WhereYouSit), None);
            SIT_PHOTOS_COMPLETE_FOR_TEST.set(Some(complete));
            room.walk
                .app_command(Command::Lead { walk_id: 60 }, room.at);
            room.walk.app_command(
                Command::Go {
                    step: Step::WhereYouSit,
                },
                room.at,
            );
            if complete {
                assert_eq!(room.walk.sit_photos, SitPhotos::Taken);
                let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
                assert_eq!(notes, [app_leads::PHOTOS_ALREADY], "{notes:?}");
                assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
                room.walk.app_command(
                    Command::Go {
                        step: Step::WhoYouAre,
                    },
                    room.at,
                );
                room.wait(4 * S, Some(NEAR_MIDDLE));
                name_confirmed(&room.walk.file, "Minh");
                room.wait(2 * S, Some(NEAR_MIDDLE));
                assert_eq!(
                    SIT_PHOTOS_SETTLED.with(|settled| settled.borrow().clone()),
                    [Some("Minh".to_owned())]
                );
            } else {
                assert_eq!(room.outcome(Step::WhereYouSit), None);
                let notes = room.wait(8 * S, Some(NEAR_MIDDLE));
                assert_eq!(notes.first().map(String::as_str), Some(SIT_NOTE), "{notes:?}");
                assert_eq!(room.walk.sit_photos, SitPhotos::Running, "they begin again");
            }
            SIT_PHOTOS_COMPLETE_FOR_TEST.set(None);
            SIT_PHOTOS_FOR_TEST.set(None);
        }
        set_face_photos_for_test(None);
    }

    /// The owner, 9 Dec: the face photos are taken in "where you sit", the
    /// person sat facing the lamp; the step ends once they end. They wait
    /// for the name "who you are" confirms and are kept under it; with no
    /// name they are let go. The order stays four steps.
    #[test]
    fn the_face_photos_are_taken_in_where_you_sit_and_kept_under_the_name() {
        set_face_photos_for_test(Some(true));
        for (name, settled) in [(Some("Minh"), Some("Minh".to_owned())), (None, None)] {
            SIT_PHOTOS_FOR_TEST.set(Some(true));
            SIT_PHOTOS_SETTLED.with(|settled| settled.borrow_mut().clear());
            let mut room = Room::new(if name.is_some() {
                "sit-photos-named"
            } else {
                "sit-photos-none"
            });
            assert!(
                !room
                    .walk
                    .definition
                    .order
                    .iter()
                    .any(|step| step.name() == "face_photos")
            );
            assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
            let seen = room.wait(8 * S, Some(NEAR_MIDDLE));
            assert_eq!(
                room.walk.sit_photos,
                SitPhotos::Running,
                "seen: the photos begin"
            );
            // lamp-0c89, 9 Dec 16:38: the seen line was said again every
            // hold while the photos ran. Said once; then the photos' own
            // cues alone, however long they take.
            let during = room.wait(60 * S, Some(NEAR_MIDDLE));
            assert_eq!(
                seen.iter()
                    .chain(&during)
                    .filter(|note| *note == SIT_DONE)
                    .count(),
                1,
                "{seen:?} {during:?}"
            );
            assert!(during.is_empty(), "{during:?}");
            assert_eq!(room.outcome(Step::WhereYouSit), None);
            assert_eq!(
                room.outcome(Step::WhereYouSit),
                None,
                "the step waits for them"
            );
            photos_ended(&room.walk.file, true);
            let notes = room.wait(4 * S, Some(NEAR_MIDDLE));
            assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Done));
            assert_eq!(
                notes.last().map(String::as_str),
                Some(WHO_NOTE),
                "{notes:?}"
            );
            match name {
                Some(name) => name_confirmed(&room.walk.file, name),
                None => report(&room.walk, "who_you_are", "skipped"),
            }
            room.wait(2 * S, Some(NEAR_MIDDLE));
            assert!(room.outcome(Step::WhoYouAre).is_some());
            assert_eq!(
                SIT_PHOTOS_SETTLED.with(|settled| settled.borrow().clone()),
                [settled],
                "{name:?}"
            );
            SIT_PHOTOS_FOR_TEST.set(None);
        }
        set_face_photos_for_test(None);
    }

    /// A walk keeps the order it began with: a step of today's order it
    /// never had is not owed, so a restart on another build says nothing
    /// new to a walk over (lamp-0c89, 9 Dec 15:44: a finished walk took a
    /// new step and said its closing again).
    #[test]
    fn a_walk_keeps_the_order_it_began_with_across_a_restart() {
        let mut room = Room::new("order-as-begun");
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        let begun = room.walk.desired.order.clone();
        assert!(!begun.is_empty(), "kept as it began");
        report(&room.walk, "where_you_sit", "skipped");
        room.wait(4 * S, Some(SIDE));
        report(&room.walk, "who_you_are", "skipped");
        room.wait(4 * S, Some(SIDE));
        report(&room.walk, "preferences", "skipped");
        room.wait(8 * S, Some(SIDE));
        assert_eq!(room.walk.under_way(), Some(false));
        // Restarted on a build whose order has one more step (parked out of
        // the order before: it keeps that, never led nor told).
        let touch_before = room.outcome(Step::Touch);
        let ended_before = room.walk.pending().steps_ended;
        let mut again = Onboarding::at(room.walk.file.clone());
        let mut definition = (*room.walk.definition).clone();
        definition.order.insert(2, Step::Touch);
        again.definition = Arc::new(definition);
        room.walk = again;
        assert_eq!(room.wait(30 * S, Some(SIDE)), NONE, "nothing said");
        assert_eq!(
            room.outcome(Step::Touch),
            touch_before.or(Some(Outcome::Skipped))
        );
        assert_eq!(room.walk.under_way(), Some(false), "still over");
        assert_eq!(
            room.walk.pending().steps_ended,
            ended_before,
            "nothing new told"
        );
    }

    /// lamp-0c89, 9 Dec 14:18: with the four-angle photos, the name's yes
    /// then "May I remember your face?" and its yes looped. The shipped
    /// skill's "who you are" note holds the face question exactly, so the
    /// photos' note takes it out whole, and the one yes is the name's.
    #[test]
    fn with_the_photos_who_you_are_asks_no_face_question() {
        let definition =
            skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap();
        for again in [false, true] {
            let note = definition.note(Step::WhoYouAre, again);
            assert!(note.contains(FACE_QUESTION_ASKED), "{note}");
            let photos = note.replace(FACE_QUESTION_ASKED, PHOTOS_ON_THE_NAMES_YES);
            assert!(!photos.contains("May I remember your face"), "{photos}");
            assert!(photos.contains("call setup_step with step"), "{photos}");
            assert!(!photos.contains("remember_my_face"), "{photos}");
            assert!(photos.contains("What should I call you?"));
        }
        assert!(FOCUS_NOTE.contains("Never begin a setup question you were not given"));
    }

    /// lamp-0c89, 9 Dec 12:06: "Hey Lamp" said three times during "how you
    /// sound" was answered as a chat's call. In walk v1 the whole of the
    /// step's name part takes a line that is only the name as the step's,
    /// not a prompt's window alone; the sentence part and other steps do
    /// not, nor walk v2's rule.
    #[test]
    fn during_how_you_sound_a_call_is_the_steps_not_a_chat() {
        let mut room = Room::new("call-is-the-steps");
        room.walk.definition =
            Arc::new(skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap());
        room.walk.set_near_available(true);
        assert!(!room.walk.near_waits_for_call(), "not led yet");
        for step in [Step::WhereYouSit, Step::WhoYouAre, Step::Touch] {
            room.walk.finish(step, Outcome::Skipped, None, room.at);
        }
        room.walk.drain_storage_for_test(room.at);
        room.walk.led = Some(Led {
            step: Step::HowYouSound,
            ..Led::default()
        });
        assert_eq!(room.walk.under_way(), Some(true));
        assert!(
            room.walk.near_waits_for_call(),
            "led, no prompt's window open"
        );
        room.walk.led = None;
        assert!(!room.walk.near_waits_for_call());
        assert!(near::STEP_CALL_SCORE < lamp_near_call::SCORE);
        assert!(near::STEP_CALL_SCORE >= 0.8);
    }

    /// Ticks for `for_us` with the lamp able to speak or not (`quiet`):
    /// the notes handed out.
    fn ticks(room: &mut Room, for_us: u64, quiet: bool) -> Vec<String> {
        let mut notes = Vec::new();
        let until = room.at + for_us;
        while room.at < until {
            room.walk.drain_storage_for_test(room.at);
            if let Some(note) = room.walk.tick(
                room.at,
                if quiet { room.at - room.said } else { 0 },
                quiet,
                false,
                Some(SIDE),
                room.still,
            ) {
                notes.push(note);
                room.said = room.at;
            }
            room.at += S / 4;
        }
        notes
    }

    /// The app's Retry (Mobile on #9839, 14 Dec): a `go` on the step
    /// running cuts it and runs it again from its first line; the walk and
    /// the other steps' ends stay.
    #[test]
    fn a_go_on_the_step_running_runs_it_again() {
        use app_leads::Command;
        let mut room = Room::new("app-again");
        room.walk.app.on = true;
        room.walk
            .app_command(Command::Lead { walk_id: 42 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        room.wait(10 * S, Some(SIDE));
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE]);
        room.wait(5 * S, Some(SIDE));
        room.walk.app_command(
            Command::Go {
                step: Step::WhoYouAre,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [WHO_NOTE], "asked again");
        assert_eq!(room.outcome(Step::WhoYouAre), None);
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Skipped));
        assert_eq!(room.walk.desired.walk_id, Some(42));
        assert_eq!(room.walk.app.permitted, Some(Step::WhoYouAre));
    }

    /// The owner, 10 Dec: once an app led, the lamp never goes on by itself.
    /// The app's `get` every 10 s (`seen`) keeps it the app's, however long
    /// between its `go`s (the face photos' results screen); 30 s with no
    /// word from it pauses the walk as `stop closed` would, one short line,
    /// and a redo asked by voice meanwhile stays the app's.
    #[test]
    fn the_app_gone_quiet_pauses_the_walk_and_its_gets_keep_it_led() {
        use app_leads::Command;
        let mut room = Room::new("app-quiet");
        room.walk.app.on = true;
        room.walk.app_command(Command::Lead { walk_id: 3 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        post(&room.walk.file, &json!({"redo": true})).unwrap();
        report(&room.walk, "where_you_sit", "skipped");
        let mut notes = Vec::new();
        for _ in 0..6 {
            room.walk.app_command(Command::Seen, room.at);
            notes.extend(ticks(&mut room, 10 * S, true));
        }
        assert_eq!(
            notes,
            [WHERE_YOU_SIT_SKIPPED, app_leads::REDO_IN_THE_APP],
            "no next step, no pause, while the app is there"
        );
        assert_eq!(controlled_by(&room), "app");
        // Then nothing from it: 29 s still the app's, at 30 s paused.
        assert_eq!(ticks(&mut room, 19 * S, true), NONE);
        assert_eq!(ticks(&mut room, 3 * S, true), [app_leads::STOPPED_CLOSED]);
        assert!(room.walk.pending().app_walk.is_some_and(|walk| walk.paused));
        assert_eq!(room.outcome(Step::WhoYouAre), None, "never on by itself");
        assert_eq!(room.outcome(Step::WhereYouSit), Some(Outcome::Skipped));
        assert_eq!(ticks(&mut room, 60 * S, true), NONE);
    }

    /// The owner, 9 Dec: re-onboarding starts from the app. With the switch
    /// on, a redo asked by voice after setup is done redoes nothing: the
    /// lamp says its own fixed line (where in the app to go) and the app is
    /// asked (`app_walk.asked`, pushed as `onboarding.asked`) under the last
    /// walk's id. Off, the voice's redo is as before.
    #[test]
    fn after_setup_a_redo_by_voice_points_to_the_app() {
        let walked = |on: bool| {
            let mut room = Room::new(if on { "redo-app-on" } else { "redo-app-off" });
            room.walk.app.on = on;
            // As the voice starts with the switch on: no "how you sound".
            room.walk.set_app_leads_order();
            room.walk.app.lamp = true;
            assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
            report(&room.walk, "where_you_sit", "skipped");
            room.wait(4 * S, Some(SIDE));
            report(&room.walk, "who_you_are", "skipped");
            room.wait(4 * S, Some(SIDE));
            report(&room.walk, "preferences", "skipped");
            room.wait(6 * S, Some(SIDE));
            assert_eq!(room.walk.under_way(), Some(false), "setup done");
            post(&room.walk.file, &json!({"redo": true})).unwrap();
            room
        };
        let mut room = walked(true);
        assert_eq!(room.wait(4 * S, Some(SIDE)), [app_leads::REDO_IN_THE_APP]);
        assert_eq!(
            room.outcome(Step::WhereYouSit),
            Some(Outcome::Skipped),
            "nothing redone"
        );
        let walk = room.walk.pending().app_walk.expect("the app's walk");
        assert_eq!(walk.asked.map(|asked| asked.redo), Some("all".to_owned()));
        assert!(room.walk.pending().walk_id.is_some(), "the last walk's id");
        let mut off = walked(false);
        assert_eq!(off.wait(4 * S, Some(SIDE)), [SIT_NOTE], "redone as before");
        // The line is said in each of the lamp's languages, the menu names
        // as the app has them.
        for language in [
            crate::language::Language::Vietnamese,
            crate::language::Language::Japanese,
            crate::language::Language::Chinese,
            crate::language::Language::Korean,
            crate::language::Language::French,
            crate::language::Language::Danish,
        ] {
            let said = in_language::said(app_leads::REDO_IN_THE_APP.to_owned(), Some(language));
            assert_ne!(said, app_leads::REDO_IN_THE_APP, "{language:?}");
            assert!(said.contains("Re-onboarding"), "{said}");
        }
    }

    /// The app's start that never comes: after 30 s the lamp leads the walk
    /// itself, as with the switch off; with it off, nothing waits.
    #[test]
    fn with_no_app_the_lamp_leads_after_its_wait_and_without_the_switch_at_once() {
        let mut room = Room::new("app-never");
        room.walk.app.on = true;
        assert_eq!(room.wait(app_leads::WAIT_US - S, Some(SIDE)), NONE);
        assert_eq!(room.wait(5 * S, Some(SIDE)), [SIT_NOTE]);
        assert_eq!(controlled_by(&room), "lamp");
        let mut off = Room::new("app-off");
        assert_eq!(off.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        assert!(off.walk.pending().app_walk.is_none());
    }

    /// The app's start over: the whole walk again with the app's new id,
    /// led by the app from its first go.
    #[test]
    fn the_apps_start_over_redoes_the_walk_under_its_id() {
        use app_leads::Command;
        let mut room = Room::new("app-over");
        room.walk.app.on = true;
        room.walk.app_command(Command::Lead { walk_id: 5 }, room.at);
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
        report(&room.walk, "where_you_sit", "skipped");
        room.wait(4 * S, Some(SIDE));
        room.walk
            .app_command(Command::Over { walk_id: 77 }, room.at);
        assert_eq!(room.wait(4 * S, Some(SIDE)), NONE, "waits for a go");
        assert_eq!(room.outcome(Step::WhereYouSit), None, "redone");
        assert_eq!(room.walk.desired.walk_id, Some(77));
        room.walk.app_command(
            Command::Go {
                step: Step::WhereYouSit,
            },
            room.at,
        );
        assert_eq!(room.wait(4 * S, Some(SIDE)), [SIT_NOTE]);
    }

    /// A model turn asks a step: told when that turn plays with the step's
    /// own "step n of N", not on another step's number.
    #[test]
    fn a_model_turn_that_asks_the_step_tells_the_app_as_it_plays() {
        let mut room = walk_v2_room("v2-asked-model");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(3 * S, Some(NEAR_MIDDLE));
        assert_eq!(
            room.walk.led.as_ref().map(|led| led.step),
            Some(Step::TrySkill)
        );
        let place = room.walk.state_key.map(|(_, at, of, ..)| (at, of)).unwrap();
        // Drop what the walk's own first line may have told.
        room.walk.asked_told = None;
        let boot = BootId::new([4; 16]).unwrap();
        // Another step's number, playing: not this step's ask.
        room.walk
            .turn_words(20, "Step 5 of 7: say 'Hey Lamp' three times.");
        room.walk.turn_sounded(boot, 20);
        assert!(room.walk.pending().asking.is_none());
        // Its own ask, words before the audio: told when it plays.
        let ask = format!(
            "Step {} of {}: say 'Hey Lamp, turn blue.' See how easy asking is.",
            place.0, place.1
        );
        room.walk.turn_words(21, &ask);
        assert!(room.walk.pending().asking.is_none(), "not playing yet");
        room.walk.turn_sounded(boot, 21);
        assert_eq!(room.walk.pending().asking.unwrap().step, "try_skill");
    }

    /// #8871 phase 2: with the switch on, the model can't skip a walk
    /// step; it is told to plead and ask again. Off, a skip is as before.
    #[test]
    fn with_the_walk_v2_a_models_skip_is_refused_warmly() {
        let file = std::env::temp_dir().join(format!("lvo-skip-{}", std::process::id()));
        let call = |step: Option<&str>| ToolCall {
            id: "c".into(),
            name: STEP.into(),
            args: match step {
                Some(step) => json!({"step": step, "outcome": "skipped"}),
                None => json!({"outcome": "skipped"}),
            },
        };
        walk_v2::set_on_for_test(true);
        for step in [Some("touch"), Some("try_skill"), None] {
            let (answer, _) = answer(&file, &call(step), None);
            assert_eq!(answer["error"], walk_v2::SKIP_REFUSED, "{step:?}");
        }
        assert!(!file.exists(), "nothing posted");
        walk_v2::set_on_for_test(false);
        let (answer, _) = answer(&file, &call(Some("touch")), None);
        assert!(answer.get("error").is_none(), "{answer}");
        let _ = std::fs::remove_file(file);
    }

    /// #8871 phase 2, the owner: touch never ends later or failed with the
    /// walk Lamp leads by voice; no touch felt, it is asked again with a
    /// coached line, a new one each time, quiet between; a touch then is
    /// done.
    #[test]
    fn with_the_walk_v2_touch_wait_is_bounded_and_late_touch_is_not_success() {
        use lamp_msgs::TouchEvent;
        let root = PathBuf::from(format!("/tmp/lvon-v2t-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut room = walk_v2_room("v2-touch");
        room.walk.touches = Some(
            bus.subscribe_typed(TouchEvent::TOPIC, SUBSCRIBER, TouchEvent::TYPE)
                .unwrap(),
        );
        let mut says = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        walked_to_touch(&mut room);
        let asked = room.wait(4 * S, Some(NEAR_MIDDLE));
        assert_eq!(asked, [walk_v2::TOUCH_FIRST]);
        let said = room.wait(8 * 60 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Later), "{said:?}");
        assert!(
            said.iter()
                .filter(|line| line.as_str() == walk_v2::TOUCH_FIRST)
                .count()
                <= 1
        );
        let (_, touches) = crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us());
        for (at, touch) in touches.iter().enumerate() {
            says.publish_json(at as u64 + 1, touch).unwrap();
        }
        room.wait(5 * S, Some(NEAR_MIDDLE));
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::Later));
        let _ = std::fs::remove_dir_all(root);
    }

    /// The first builder's change 2: a step this lamp's body can't do
    /// completes itself with one line saying so; setup never waits on it.
    #[test]
    fn with_the_walk_v2_a_step_without_its_hardware_completes_with_one_line() {
        let mut room = walk_v2_room("v2-no-pads");
        walked_to_touch(&mut room);
        // No touch pads on this lamp (no Controls' touches).
        assert!(room.walk.touches.is_none());
        let mut said = Vec::new();
        for _ in 0..3 {
            said.extend(room.wait(4 * S, Some(NEAR_MIDDLE)));
        }
        assert_eq!(room.outcome(Step::Touch), Some(Outcome::NotAvailable));
        assert_eq!(
            said.iter()
                .filter(|note| note.as_str() == walk_v2::TOUCH_NOT_AVAILABLE)
                .count(),
            1,
            "{said:?}"
        );
    }

    /// #8871 phase 2: paused by voice, nothing is asked and the step is
    /// kept; back in view after being away, one offer to carry on, then
    /// quiet; carried on, the same step is asked again.
    #[test]
    fn a_walk_paused_by_voice_offers_once_and_carries_on_at_the_same_step() {
        let mut room = walk_v2_room("v2-paused");
        walked_to_try(&mut room, Outcome::Done);
        assert_eq!(room.wait(4 * S, Some(NEAR_MIDDLE)), [walk_v2::TRY_FIRST]);
        room.walk
            .apply_mailbox(&v2_control(&room, "pause"), room.at);
        assert_eq!(room.wait(60 * S, Some(NEAR_MIDDLE)), NONE);
        assert!(walk_v2::state().is_some_and(|lines| lines.paused && !lines.waits));
        assert_eq!(room.outcome(Step::TrySkill), None);
        // Away, then back: one offer.
        assert_eq!(room.wait(GONE_US + S, None), NONE);
        assert_eq!(
            room.wait(6 * S, Some(NEAR_MIDDLE)),
            [
                "(Say only this, nothing before or after it: \"Shall we carry on? We were at Try a skill.\")"
            ]
        );
        room.wait(GONE_US + S, None);
        assert_eq!(
            room.wait(30 * S, Some(NEAR_MIDDLE)),
            NONE,
            "offered once a pause"
        );
        room.walk
            .apply_mailbox(&v2_control(&room, "resume"), room.at);
        assert_eq!(room.wait(6 * S, Some(NEAR_MIDDLE)), [walk_v2::TRY_FIRST]);
    }

    /// lamp-9adf at 16443: "Hey Lamp, redo the whole setup, from the
    /// start." reached `redo_setup` with no step, refused twice. With the
    /// walk Lamp leads by voice, the whole walk's words redo it, and a
    /// second ask with no step is never refused; without it, as before.
    #[test]
    fn a_whole_setup_redo_requires_a_fresh_confirmation_for_this_walk() {
        let mut room = walk_v2_room("v2-redo");
        walked_to_try(&mut room, Outcome::Done);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        let redo = ToolCall {
            id: "r".into(),
            name: REDO.into(),
            args: json!({"step":"the whole setup"}),
        };
        for _ in 0..2 {
            let (answer, _) = run_in(&room.walk.file, &redo, None);
            assert!(answer.get("error").is_some(), "{answer}");
        }
        room.walk.apply_mailbox("{\"redo\":true}", room.at);
        assert!(!room.walk.desired.steps.contains_key(Step::TrySkill.name()));
        assert!(room.walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        let mut rows = Vec::new();
        assert!(walk_v2::talk_words("start over", |row| rows.push(row.clone())).is_some());
        assert!(rows.is_empty());
        assert!(walk_v2::talk_words("yes", |row| rows.push(row.clone())).is_some());
        assert_eq!(rows.len(), 1);
        room.walk.apply_mailbox(&rows[0].to_string(), room.at);
        assert!(!room.walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        assert!(room.walk.desired.walk_v2_face_receipt.is_none());
        // Replaying the old confirmation cannot reset the new walk.
        let generation = room.walk.desired.walk_v2_evidence_generation;
        room.walk.apply_mailbox(&rows[0].to_string(), room.at);
        assert_eq!(room.walk.desired.walk_v2_evidence_generation, generation);
    }

    /// With the switch off nothing changes: no new steps, no state lines,
    /// the heartbeat as before.
    #[test]
    fn with_the_walk_v2_off_the_walk_is_as_before() {
        walk_v2::set_on_for_test(false);
        let mut room = Room::new("v2-off");
        room.walk.definition =
            Arc::new(skill::parse(include_str!("../../../skills/onboarding/skill.toml")).unwrap());
        walk_v2::set_state(None);
        room.wait(4 * S, Some(NEAR_MIDDLE));
        assert!(!room.walk.definition.order.contains(&Step::TrySkill));
        assert_eq!(walk_v2::state(), None);
        assert!(room.walk.pending().walk_steps.is_empty());
        for step in [Step::TrySkill, Step::MakeSkill] {
            assert_eq!(Step::named(step.name()), None);
            assert_eq!(Step::spoken(step.name()), None);
            assert!(!step.available());
            let report = ToolCall {
                id: "generated-off-report".into(),
                name: STEP.into(),
                args: json!({"step":step.name(),"outcome":"skipped"}),
            };
            let (answer, _) = run_in(&room.walk.file, &report, None);
            assert!(answer.get("error").is_some(), "{answer}");
        }
    }
}

#[cfg(test)]
mod giving_way_flow_tests;
#[cfg(test)]
mod near_flow_tests;
#[cfg(test)]
mod privacy_flow_tests;
#[cfg(test)]
mod walk_end_to_end_tests;
