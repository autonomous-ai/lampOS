//! What the lamp's first topics carry. See `docs/msgs.md`.
//!
//! Each topic carries one message type. Publishers and subscribers must
//! agree on its layout. The bus checks the type name (`docs/bus.md`).
//! This crate defines the messages behind those names,
//! so that the two ends share one definition and not two copies of it.
//!
//! Each type is a plain structure sent as JSON, with the name the bus
//! compares (`TYPE`), a version (`VERSION`), the topic or topics it travels
//! on, and that topic's declaration: its kind and how often it is promised.
//! Fields follow the usual robotics convention for units. Use SI units,
//! angles in radians, times in seconds.
//!
//! Three rules hold for every type here:
//!
//! - A field this version does not know is ignored, so that a newer
//!   publisher does not break an older subscriber.
//! - A field that may be absent is an `Option` and is left out when there is
//!   nothing to say. Every other field has to be there.
//! - A value of an enumerated field that this version does not know is an
//!   error for that message: a state cannot be guessed. Adding one means a
//!   new `VERSION`.
//!
//! ```no_run
//! use pai_bus::Bus;
//! use pai_msgs::JointState;
//!
//! let bus = Bus::from_environment()?;
//! let mut joints = bus.publisher_declared(JointState::TOPIC, &JointState::declaration(), "body")?;
//! joints.publish_json(98_123_456, &JointState {
//!     name: vec!["yaw".into()],
//!     position: vec![0.12],
//!     velocity: vec![],
//!     effort: vec![],
//!     commanded: vec![0.15],
//! })?;
//!
//! let mut follow = bus.subscribe_typed(JointState::TOPIC, "follow", JointState::TYPE)?;
//! if let Some(message) = follow.recv(std::time::Duration::from_millis(100))? {
//!     let state: JointState = message.parse()?;
//!     println!("{} at {} rad", state.name[0], state.position[0]);
//! }
//! # Ok::<(), std::io::Error>(())
//! ```
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, io, time::Duration};

// Transport metadata is shared with the bus CLI, which cannot depend back on
// this crate. The canonical schema is defined once in pai_bus::logging.
pub use pai_bus::logging::{Log, LogLevel};

/// The independent root-controlled kit choice, shared by runtime readers.
pub mod kit;
pub mod lan;
mod service_call;
pub use service_call::{ServiceCall, ServiceResult};

mod expression;
pub use expression::*;
mod controls;
pub use controls::*;
mod shutdown;
pub use shutdown::*;
mod setup_press;
pub use setup_press::*;
mod ears;
pub use ears::*;
mod app_triggers;
pub use app_triggers::*;
mod app_tools;
pub use app_tools::*;
mod play_allow;
pub use play_allow::*;
/// An installed app's help (`apps/help`, #7415): its bounds and tidying.
pub mod app_help;
pub use app_help::{AppHelps, AppsHelp, app_help_topics};
/// Every installed app's name, title and summary (`apps/installed`, the
/// owner's ask of 30 Nov).
pub mod app_installed;
pub use app_installed::{InstalledApp, InstalledApps, app_installed_topics};
mod body_sound;
/// What Lamp Doctor's app is told of a turn and may send out (#8726).
pub mod doctor;
pub use body_sound::*;
mod lamp_did;
pub use lamp_did::*;

/// The topics whose messages never leave the lamp: a person's body sounds
/// (#7685), what the lamp did and why (#7757), how the near face seems
/// (`humans/seems`, #1671: a mood is read on the lamp and never sent out),
/// and what the person at the desk is doing as the lamp's eyes read it
/// (`humans/doing_now`, #10529).
/// A part that carries the bus off the lamp, the developer kit's bridge to
/// laptops, never lists or forwards one, whether or not it is switched on.
pub const STAYS_ON_THE_LAMP: &[&str] = &[
    BodySound::TOPIC,
    LampDid::TOPIC,
    HumanSeems::TOPIC,
    HumanDoingNow::TOPIC,
];

/// The fields that never leave the lamp though their topic does: what Mood
/// felt (`mood/state`'s `felt`), which a face read starts (glad at a smile,
/// low beside someone low). A part that carries the bus off the lamp sends
/// each such message as [`leaving_the_lamp`] makes it.
pub const FIELDS_STAY_ON_THE_LAMP: &[(&str, &str)] = &[(MoodState::TOPIC, MoodState::FELT)];

/// A JSON message on `topic` as it may leave the lamp: the fields
/// [`FIELDS_STAY_ON_THE_LAMP`] names for it taken out, and the payload as it
/// came when it held none. For such a topic, a payload that is not a JSON
/// object leaves as `{}`, since what it holds can't be told. Any other topic
/// is passed as it came.
pub fn leaving_the_lamp<'a>(topic: &str, payload: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
    use std::borrow::Cow;
    let fields: Vec<&str> = FIELDS_STAY_ON_THE_LAMP
        .iter()
        .filter(|(of, _)| *of == topic)
        .map(|(_, field)| *field)
        .collect();
    if fields.is_empty() {
        return Cow::Borrowed(payload);
    }
    let Ok(serde_json::Value::Object(mut object)) =
        serde_json::from_slice::<serde_json::Value>(payload)
    else {
        return Cow::Owned(b"{}".to_vec());
    };
    let mut had = false;
    for field in fields {
        had |= object.remove(field).is_some();
    }
    if !had {
        return Cow::Borrowed(payload);
    }
    Cow::Owned(serde_json::to_vec(&object).unwrap_or_else(|_| b"{}".to_vec()))
}
mod sound_classes;
pub use sound_classes::*;
mod air;
pub use air::*;
mod schedule;
pub use schedule::*;
mod mood;
pub use mood::*;
mod attention;
pub use attention::*;
mod speaker_check;
mod tasks;
pub use speaker_check::*;
pub use tasks::*;
mod brain_mirror;
pub use brain_mirror::*;
mod exchange;
pub use exchange::*;
mod selftest;
pub use selftest::*;
mod skills;
pub use skills::*;
mod onboarding;
pub use onboarding::*;
mod online;
pub use online::*;
mod arrival;
pub use arrival::*;
mod attachments;
pub use attachments::*;
mod npu_calls;
pub use npu_calls::*;
// The eyes' camera helper's call (#2892, #10152): `camera/reauthorize`.
mod camera_calls;
pub use camera_calls::*;
mod skill_ask;
pub use skill_ask::*;
// The core loop's goals (#9152): quiet hours, focus windows, the nudge budget.
mod goals;
pub use goals::*;
mod addon;
pub use addon::*;
mod arbitration;
pub use arbitration::*;
mod privacy;
pub use privacy::*;
mod output_caps;
pub use output_caps::*;
mod chat;
pub use chat::*;
mod presence;
pub use presence::*;
mod heat;
pub use heat::*;
mod account;
pub use account::*;
mod peek_monitor;
pub use peek_monitor::*;
mod eyes_near;
pub use eyes_near::*;
mod eyes_light;
pub use eyes_light::*;
mod bodies;
pub use bodies::*;
mod energy;
pub use energy::*;
mod reports;
pub use reports::*;
mod familiar;
pub use familiar::*;
mod seems;
pub use seems::*;
mod doing;
pub use doing::*;
mod doing_now;
pub use doing_now::*;
mod devices;
pub use devices::*;

mod activity;
pub use activity::*;
mod action_done;
pub use action_done::*;
mod action_evidence;
pub use action_evidence::*;
mod requested_audio;
pub use requested_audio::*;
mod speaker_state;
pub use speaker_state::*;
mod world;
pub use world::*;

/// The memory's id for a person the eyes know, and the `known` file (#2176).
pub mod known;

/// Strict local required-face IPC and verification proof; no bus topic.
pub mod required_face;

/// What a Store app or a paired computer tells Lamp's memory: a kept fact
/// marked with its source, and a live context line never kept (#7415).
pub mod app_fact;

/// The owner's approximate place from the app, rounded, and its file
/// (#4333, `docs/owner-place.md`).
pub mod owner_place;

/// The voice and character the owner chose in the app (#5394,
/// `docs/chosen-voice.md`).
pub mod chosen_voice;

/// Lamp's shared persona and setup wording, without file I/O.
pub mod persona;

/// Where a person's own ElevenLabs key and voice go: ElevenLabs' own API, or
/// a test lamp's `PAI_OWN_ELEVENLABS_URL` (#8367, `docs/own-keys.md`).
pub mod own_voice;

/// Which of a person's own model keys is the lamp's model, and where each
/// named service is asked (#8362, #8420, #8735, `docs/own-keys.md`): for the
/// keys helper, the voice and pai-cloud's forwarder alike.
pub mod own_model;

/// Phonon, the voice that runs on the lamp (#8754, `docs/phonon.md`): its
/// socket, the person's choice, the pinned model and voices, and the framing.
pub mod phonon;

/// The local agent's user, group, socket folder and drop-in text (the owner's
/// switch, `docs/control.md`).
pub mod local_agent;

/// The face expressions and room sounds yeses, kept for the eyes and the
/// ears, given by voice or in the app (#5500, `docs/onboarding.md`).
pub mod consent;

/// The privacy light's look, red, dim or off (#8696,
/// `docs/ring-choreography.md`): kept by root's change helper, read by the
/// privacy ring worker, red whenever it cannot be read.
pub mod privacy_light;

/// Whether Harness's own self-update is held: on the stable feed and any
/// other, not on the pai-voice feed (the canary, #6300). Decided here for
/// pai-tasks and lamp-update both.
pub mod harness_hold;

/// Whether the camera's head has settled, from `body/joint_states`: what a
/// full look waits on, in the eyes and in the voice's look from
/// `camera/image` (#836, #10152).
pub mod head_settle;

/// The safe shutdown's line (#3697, `docs/shutdown.md`): said by
/// `pai-setup shutdown-now` and rendered ahead into the voice's speech
/// cache, which is keyed by these exact words, so both take them from here.
/// The ring's unplug light is soft green.
pub const GOING_TO_SLEEP: &str = "Going to sleep now. Unplug me when my light turns green.";

/// The factory reset's line (#5929, V1's "Factory reset starting"): said by
/// `pai-setup reset-now` when the reset button is let go after its 5 s,
/// before the reset stops the voice, played from the voice's speech cache,
/// which is keyed by these exact words.
pub const RESET_STARTING: &str = "Factory reset starting.";

/// The reset pinhole's short press line (`PAI_RESET_OPENS_SETUP`, Queue
/// #9075, 7 Dec): said by `pai-setup watch-reset` once it has asked for
/// setup's hotspot, so the person knows the press took, as the factory
/// reset's line does. Played from the voice's speech cache, keyed by these
/// exact words: the lamp is leaving its network.
pub const SETUP_OPENED: &str = "Setup is open. Set my Wi-Fi again in the app.";

/// The sleep line (#3748, `docs/controls.md`): said by a hand's hold on the
/// head with `PAI_SLEEP_LINE=on`, played from the voice's speech cache
/// (rendered at start in the product voice), and by the `go_to_sleep`
/// function. The cache is keyed by these exact words.
pub const SLEEP_LINE: &str = "Going to sleep. Tap my head to wake me.";

/// The line a replugged lamp says once (#9036, `docs/controls.md`), only
/// when the power cut ended a sleep, never on an ordinary boot,
/// played from the voice's speech cache (rendered at start). The cache is
/// keyed by these exact words.
pub const BACK_LINE: &str = "I'm back and listening.";

/// Why a message is not one its type allows, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid(pub String);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Invalid {}

fn invalid<T>(why: String) -> Result<T, Invalid> {
    Err(Invalid(why))
}

/// One block of sound from a microphone (`mic1/audio`, `mic2/audio`).
///
/// This is the block's header only. The samples are not JSON: a message's
/// payload is this header as one line, a line end, then the samples as they
/// are (`Audio::block`, `Audio::split`), under the encoding
/// [`Audio::ENCODING`]. The first three fields give the sample rate,
/// channel count and sample format. Each block carries all three so
/// a reader can decode any block in isolation, even when starting
/// midway through a recording.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audio {
    /// Samples a second for each channel, in hertz.
    pub sample_rate: u32,
    /// How many channels are interleaved in the block.
    pub channels: u8,
    /// How one sample is written: [`Audio::S16LE`] is signed 16 bits, low
    /// byte first.
    pub sample_format: String,
    /// The block's count since the microphone's owner started, from 0. A
    /// step of more than one between two blocks is sound that was lost.
    pub sequence: u64,
}

impl Audio {
    pub const TYPE: &str = "pai_msgs/Audio";
    pub const VERSION: u32 = 1;
    pub const TOPICS: [&str; 2] = ["mic1/audio", "mic2/audio"];
    /// Legacy 20 ms audio topic. Current voice and name services neither publish nor consume it.
    pub const SLEEP_TOPIC: &str = "mic2/sleep_audio";
    /// Sound a paired computer sends to the lamp's speaker (`speaker.stream`,
    /// docs/control.md "The speaker"): the same header and `json+pcm` payload
    /// as a microphone's block, 24 kHz mono S16LE (the voice's speaker path),
    /// published by pai-control alone and read by the voice only while it
    /// holds that computer's open stream. A block is 10 to 100 ms long, not
    /// the microphone's fixed 20 ms.
    pub const SPEAKER_TOPIC: &str = "speaker/audio";
    /// The sound the VOICE plays, put on the bus instead of into a sound card
    /// (`pai-voice --speaker-device bus:speaker1`, for a developer's computer
    /// beside pai-sim): the voice publishes it and a simulator plays it. The
    /// reverse of [`Audio::SPEAKER_TOPIC`], which carries a computer's sound
    /// into the voice. The same header and `json+pcm` payload, 24 kHz mono
    /// S16LE ([`Audio::SPEAKER_SAMPLE_RATE`]), one block per write the voice's
    /// speaker queue takes (up to 10 ms, a shorter one when the queue had room
    /// for only part), the sequence rising by one a block. The voice writes at
    /// the pace its queue drains, in real time; the bus has no back-pressure.
    pub const PLAY_TOPIC: &str = "speaker1/play";
    /// The speaker path's sample rate, in hertz: the only one on
    /// [`Audio::SPEAKER_TOPIC`].
    pub const SPEAKER_SAMPLE_RATE: u32 = 24_000;
    /// The bus's label for a payload made by [`Audio::block`].
    pub const ENCODING: &str = "json+pcm";
    pub const S16LE: &str = "S16LE";

    /// A stream: each block is over when it has been sent. One every 20 ms.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event).every(Duration::from_millis(20))
    }

    /// A stream to the speaker: blocks of 10 to 100 ms, so one at least every
    /// 100 ms while a stream runs.
    pub fn speaker_declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event).every(Duration::from_millis(100))
    }

    /// A message's payload: this header, a line end, then `samples`.
    pub fn block(&self, samples: &[u8]) -> io::Result<Vec<u8>> {
        let mut payload = serde_json::to_vec(self)?;
        payload.push(b'\n');
        payload.extend_from_slice(samples);
        Ok(payload)
    }

    /// The header and the samples of a payload made by [`Audio::block`].
    pub fn split(payload: &[u8]) -> io::Result<(Self, &[u8])> {
        let Some(end) = payload.iter().position(|&byte| byte == b'\n') else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "no line end after the audio header",
            ));
        };
        Ok((
            serde_json::from_slice(&payload[..end])?,
            &payload[end + 1..],
        ))
    }
}

/// Where the camera's newest picture is (`camera/image`). The picture
/// stays in a file its publisher keeps: it is too large for a message.
///
/// `width` and `height` count pixels. `encoding` describes the file format.
/// `stamp` records the capture time in seconds since the Unix epoch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageRef {
    /// The file that holds the frame: an absolute path.
    pub path: String,
    /// Columns, in pixels.
    pub width: u32,
    /// Rows, in pixels.
    pub height: u32,
    /// How the file is to be read: `jpeg`, or a ROS encoding such as
    /// `rgb8`.
    pub encoding: String,
    /// When the frame was captured, not when this was sent: seconds since
    /// 1970.
    pub stamp: f64,
}

impl ImageRef {
    pub const TYPE: &str = "pai_msgs/ImageRef";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "camera/image";
    /// The voice's name as a subscriber of [`Self::TOPIC`] while a look
    /// waits for its frame (take a look's picture, #10152), and only then:
    /// the eyes keep their camera as it is while one listens, as they did
    /// while their own still was asked for.
    pub const LOOK_SUBSCRIBER: &str = "voice_look";

    /// The newest picture replaces the one before. At least two a second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_millis(500))
    }

    /// The path has to mean the same file to every process.
    pub fn check(&self) -> Result<(), Invalid> {
        if !self.path.starts_with('/') {
            return invalid(format!("image path {:?} is not absolute", self.path));
        }
        if self.width == 0 || self.height == 0 {
            return invalid(format!(
                "an image of {} by {} has no pixels",
                self.width, self.height
            ));
        }
        Ok(())
    }
}

/// The measured state of every joint (`body/joint_states`) alongside
/// the most recent position requested for each joint.
///
/// All values in one message describe the same instant, and each
/// list is as long as `name` or empty: a body that cannot measure effort
/// leaves `effort` empty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointState {
    /// The joints, in the order of every other list.
    pub name: Vec<String>,
    /// Where each joint is, in radians.
    pub position: Vec<f64>,
    /// How fast each is turning, in radians a second.
    pub velocity: Vec<f64>,
    /// How hard each is working: the share of its full strength its servo
    /// reports, from 0 to 1, without a direction. These servos do not
    /// measure torque in newton metres.
    pub effort: Vec<f64>,
    /// Where each was last asked to be, in radians. A persistent gap
    /// between this target and `position` can indicate a joint that is
    /// held or blocked.
    pub commanded: Vec<f64>,
}

impl JointState {
    pub const TYPE: &str = "pai_msgs/JointState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "body/joint_states";

    /// Where the joints are now replaces where they were. At least ten a
    /// second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_millis(100))
    }

    /// Each list is as long as `name`, or empty.
    pub fn check(&self) -> Result<(), Invalid> {
        let joints = self.name.len();
        for (list, length) in [
            ("position", self.position.len()),
            ("velocity", self.velocity.len()),
            ("effort", self.effort.len()),
            ("commanded", self.commanded.len()),
        ] {
            if length != 0 && length != joints {
                return invalid(format!(
                    "{list} has {length} values for {joints} joints: as many, or none"
                ));
            }
        }
        Ok(())
    }
}

/// One joint's bounds and poses, as [`BodyLimits`] carries it, in the
/// servo's own counts (4,096 a turn).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointLimits {
    /// The bus's name, as in [`JointState`]: `base_yaw`, `shoulder`,
    /// `elbow`, `head_roll`, `head_pitch`.
    pub name: String,
    /// The least and the most the body ever asks of it.
    pub min: u16,
    pub max: u16,
    /// Where it was found when the body started, the frame a computer's
    /// degrees are counted from. None for a joint the body doesn't drive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<u16>,
    /// The arm's folded and stood-up poses, on a lamp that may stand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<u16>,
}

/// What the body may do, joint by joint (`body/limits`): its bounds, the
/// poses it keeps, and the caps on how it moves. Said once the body has
/// found where it is, and again every 10 s, so a reader that starts later
/// has it. Nothing here can be raised from outside the body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyLimits {
    /// In the order of every list of [`JointState`].
    pub joints: Vec<JointLimits>,
    /// The fastest the head and base are moved, in counts a second, and
    /// how fast that may change, in counts a second squared.
    pub speed: f64,
    pub acceleration: f64,
    /// The most force the joints that carry the lamp may push with, of
    /// 1,000; none where the body leaves each servo its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<u16>,
    /// A joint this warm, in degrees Celsius, stops what it does.
    pub heat_stop: u8,
    /// Whether the lamp may stand: the shoulder and the elbow are driven.
    pub stands: bool,
    /// Whether a computer's hold takes the app's reach (the reach map read and holding,
    /// #8983): the shoulder's, the elbow's and the head's pitch's `min` and `max` are then that reach around the stand,
    /// not the fold to the stand. Absent (false) from a body that says nothing of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub app_reach: bool,
}

impl BodyLimits {
    pub const TYPE: &str = "pai_msgs/BodyLimits";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "body/limits";

    /// The newest replaces the last; said at least every 10 s.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_secs(10))
    }

    /// Each joint's bounds in order, and its poses inside them.
    pub fn check(&self) -> Result<(), Invalid> {
        for joint in &self.joints {
            let inside = |count: Option<u16>| count.is_none_or(|count| count <= 4_095);
            if joint.min > joint.max || joint.max > 4_095 {
                return invalid(format!("{}: min over max, or past 4095", joint.name));
            }
            if !(inside(joint.home) && inside(joint.folded) && inside(joint.stand)) {
                return invalid(format!("{}: a pose past 4095", joint.name));
            }
        }
        if !(self.speed.is_finite() && self.speed >= 0.0 && self.acceleration.is_finite()) {
            return invalid("speed and acceleration: finite, speed 0 or more".to_owned());
        }
        Ok(())
    }
}

/// One face in the camera's view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    /// A passing id, as in ROS4HRI: the same for as long as this face stays
    /// in view, and nobody's once it has gone. It does not say who it is.
    pub id: String,
    /// The face's box in the picture, each edge as a fraction of the
    /// picture from 0 to 1, with (0, 0) the top left corner: ROS4HRI's
    /// `hri_msgs/NormalizedRegionOfInterest2D`.
    pub xmin: f32,
    pub ymin: f32,
    pub xmax: f32,
    pub ymax: f32,
    /// How sure the detector is that this is a face, from 0 to 1.
    pub confidence: f32,
    /// How far the head is turned to one side, in radians, if that was
    /// estimated: 0 when it faces the camera, and more to the face's own
    /// left, which is counter-clockwise seen from above as ROS has yaw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f32>,
    /// Whether the face is turned to the lamp, if that was judged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing: Option<bool>,
    /// How far the head is tipped, in radians, if that was estimated: 0
    /// level, positive tipped down, as ROS has pitch; π/2 when the marks
    /// could not be read (lost: never facing). Only with the eyes'
    /// `PAI_EYES_PITCH_GAZE=on` (#7442); a reader that does not know it
    /// ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    /// Whether the eyes themselves look toward the lamp, if that was read:
    /// for the largest face, with the eyes' `PAI_EYES_NPU` `,mesh` and
    /// `,gaze` both (the gaze model's answer joins where pai-npu has it),
    /// the median of its gaze's angles from the camera over the last second:
    /// `true` at 16 degrees or less, `false` above (docs/eyes.md, "Whether a
    /// face looks at the lamp", #10529), each gaze voted from the look after
    /// it. A face that stops being the largest keeps it for up to that
    /// second, from its last gazes. Absent is unknown (too few looks, or not
    /// read), not away. The voice does not read it yet: no line is held on
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looking: Option<bool>,
    /// Whether the face's mouth moves as a speaking mouth does, if the
    /// eyes were asked to judge it (`PAI_EYES_SPEAKING=on`, docs/eyes.md,
    /// "Whether a face is speaking"). Absent when they were not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaking: Option<Speaking>,
    /// The passing id of the face this one is taken to be, as the eyes
    /// followed it across a new track (`f3`), only with the eyes'
    /// `PAI_FACE_KNOWN_HOLD=on` and `PAI_FACE_REFOUND=on` (#4885). Absent
    /// otherwise; a reader that does not know it ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
}

/// A face's mouth, judged from its landmarks over the last second or so.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speaking {
    /// `yes`, `no`, or `unknown` when the face is too small, turned, too
    /// new, or its landmarks jitter too much to tell.
    pub state: SpeakingState,
    /// How much the mouth moved, on the scale of what judged it (`from`):
    /// from YuNet's corners, beyond the landmarks' own jitter, in
    /// inter-ocular distances a look (`yes` from 0.02); from Face Mesh V2,
    /// the root mean square look-to-look change of the inner lips' gap over
    /// the face's height (`yes` from 0.015), or, when the lips decided
    /// (`PAI_EYES_SPEAKING_HEARD` while a line is heard), the window's
    /// widest gap less its narrowest, so two Mesh scores are not always on
    /// one scale; from `heard` (`PAI_EYES_SPEAKING_SPAN`), the face's own
    /// window's score. Light-ASD's
    /// verdict (`PAI_EYES_SPEAKING_ASD`) comes with
    /// `from` absent and the share of its second's frames over its bar.
    /// 0 when `unknown`. Two scores are compared only when `from` is the
    /// same.
    pub score: f32,
    /// What judged it. Absent from eyes before #1470, and then it is the
    /// corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SpeakingFrom>,
}

/// What a face's `speaking` was judged from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeakingFrom {
    /// YuNet's two mouth corners against the eyes.
    Corners,
    /// Face Mesh V2's inner lips (`pai-eyes --mouth-model`, #720).
    Mesh,
    /// Not read from the mouth: the one face near the lamp while the voice
    /// hears a line (`PAI_EYES_SPEAKING_SPAN`, #9157). A guess for a
    /// quiet room; a TV or a call on speaker reads the same.
    Heard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeakingState {
    Yes,
    No,
    Unknown,
}

impl Face {
    /// The box lies in the picture and has a size, and the confidence is
    /// one.
    pub fn check(&self) -> Result<(), Invalid> {
        let unit = |value: f32| (0.0..=1.0).contains(&value);
        let edges = [self.xmin, self.ymin, self.xmax, self.ymax];
        if !edges.into_iter().all(unit) || self.xmin >= self.xmax || self.ymin >= self.ymax {
            return invalid(format!(
                "face {:?} has the box {edges:?}: each edge is from 0 to 1, min before max",
                self.id
            ));
        }
        if !unit(self.confidence) {
            return invalid(format!(
                "face {:?} has confidence {}: from 0 to 1",
                self.id, self.confidence
            ));
        }
        Ok(())
    }
}

/// The faces in view now (`humans/faces/tracked`). An empty list means
/// the camera looked and saw no faces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Faces {
    pub faces: Vec<Face>,
}

impl Faces {
    pub const TYPE: &str = "pai_msgs/Faces";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/faces/tracked";

    /// Who is in view now replaces who was. With each look: no period is
    /// promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        self.faces.iter().try_for_each(Face::check)
    }

    /// A message on `topic` as skills may see it (#7442, the Reviewer-lead's
    /// P2 on #7450): on [`Self::TOPIC`], each face's `pitch` and `looking`
    /// are taken out unless the face-expressions yes is allowed at
    /// `yes_file` ([`consent::allowed`]: a kept no or a file that can't be
    /// read is no yes; a missing file is `by_default`, which callers take
    /// from [`consent::noticing_by_default`], #7767). Where a face
    /// looks is for the lamp's own parts (the voice's said-to-me rule); a
    /// skill can send what it reads off the lamp. Any other topic, a payload
    /// with neither field, or not JSON, is passed as it came.
    pub fn for_skills<'a>(
        topic: &str,
        payload: &'a [u8],
        yes_file: &std::path::Path,
        by_default: bool,
    ) -> std::borrow::Cow<'a, [u8]> {
        use std::borrow::Cow;
        if topic != Self::TOPIC {
            return Cow::Borrowed(payload);
        }
        let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(payload) else {
            return Cow::Borrowed(payload);
        };
        let mut had = false;
        for face in value
            .get_mut("faces")
            .and_then(serde_json::Value::as_array_mut)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_object_mut)
        {
            had |= face.remove("pitch").is_some() | face.remove("looking").is_some();
        }
        if !had || consent::allowed(yes_file, consent::FACE_EXPRESSIONS, by_default) {
            return Cow::Borrowed(payload);
        }
        Cow::Owned(serde_json::to_vec(&value).unwrap_or_default())
    }
}

/// What was heard, or what was said, as text (`voice/heard`,
/// `voice/said`). Both partial and final transcripts use the same
/// `text` field. The `finished` flag tells readers when the words
/// are final.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub text: String,
    /// False while the words are still coming and `text` may yet change,
    /// true for the whole of what was said.
    pub finished: bool,
    /// The language, as `en_GB`, if it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// The number of the request this belongs to, if it is known: what
    /// ties what was heard to what was said in answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<u64>,
}

impl Speech {
    pub const TYPE: &str = "pai_msgs/Speech";
    pub const VERSION: u32 = 1;
    pub const TOPICS: [&str; 2] = ["voice/heard", "voice/said"];

    /// A stream: a thing said is over when it has been said. With each
    /// thing said: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// What the voice is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    Resting,
    Listening,
    Thinking,
    Speaking,
}

/// How the voice's health message begins while it waits with its
/// microphones off, by the privacy switch or a mute (#1371): `pai-health
/// show` says it on its first line, so a muted lamp never reads as a quiet
/// one.
pub const MICROPHONES_OFF: &str = "the microphones are off";

/// What the voice is doing now (`voice/state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceState {
    pub state: Voice,
}

impl VoiceState {
    pub const TYPE: &str = "pai_msgs/VoiceState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/state";

    /// The state now replaces the one before. When it changes, and once a
    /// second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_secs(1))
    }
}

/// Whether the voice's provider can be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Ready,
    Unavailable,
}

/// Why the provider cannot be reached, as a kind of trouble and never as
/// the provider's own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkFault {
    /// Something took longer than it is given: connecting, setting up, an
    /// answer.
    Timeout,
    /// The provider does not accept the lamp's credentials.
    Authentication,
    /// The provider is refusing for now: a rate or a quota.
    Limited,
    /// The provider answered that it cannot serve.
    Server,
    /// The connection failed or was closed.
    Transport,
    /// The provider sent something the lamp does not accept.
    Protocol,
    /// The trouble is in the lamp's own process.
    Local,
}

/// Whether the voice's provider can be reached now (`voice/link`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLink {
    pub state: Link,
    /// Why not, when it cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<LinkFault>,
}

impl VoiceLink {
    pub const TYPE: &str = "pai_msgs/VoiceLink";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/link";

    /// The link now replaces what it was. When it changes, and once a
    /// second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_secs(1))
    }

    pub fn ready() -> Self {
        Self {
            state: Link::Ready,
            reason: None,
        }
    }

    pub fn unavailable(reason: LinkFault) -> Self {
        Self {
            state: Link::Unavailable,
            reason: Some(reason),
        }
    }

    /// A link that is ready has no reason, and one that is not has one.
    pub fn check(&self) -> Result<(), Invalid> {
        match (self.state, self.reason) {
            (Link::Ready, None) | (Link::Unavailable, Some(_)) => Ok(()),
            (Link::Ready, Some(reason)) => invalid(format!(
                "a ready link has no reason, and this says {reason:?}"
            )),
            (Link::Unavailable, None) => invalid("an unavailable link says why".into()),
        }
    }
}

/// What the room sounds like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Room {
    /// Not judged yet, or not to be judged just now.
    Unknown,
    Quiet,
    Busy,
}

/// What the room is like now (`room/state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    pub state: Room,
    /// Whether the conversation has shown another person than the one it
    /// began with (a voice printed as another's, or two faces seen speaking
    /// a line): `Some(false)` is a tracker saying there was none, `Some(true)`
    /// that there was. Absent when nothing tracks it (the rule is off, or the
    /// publisher is the Live worker): no proof either way. Read by
    /// pai-voice's reply scope (`scope: owner`), which needs it present and
    /// false, aged as `state` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub another_voice: Option<bool>,
}

impl RoomState {
    pub const TYPE: &str = "pai_msgs/RoomState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "room/state";

    /// The state now replaces the one before. When it changes: no period
    /// is promised, so its publisher says that it is alive between changes.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// What the voice made of a turn: answered, or its answer held back as not
/// said to the lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnVerdict {
    /// Judged said to the lamp: its answer is let out.
    Answered,
    /// Judged not said to the lamp (the journal's "its answer is held
    /// back"): someone in the room talking, not to it.
    HeldBack,
}

/// The voice's verdict on a turn (`voice/turn`, #1155), once a turn, as it
/// is reached: whether the lamp answers it or holds its answer back. The
/// Policy's hello counts only turns to the lamp toward its quiet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceTurn {
    /// The turn's request, as `voice/heard` and `voice/said` number it.
    pub request: u64,
    pub verdict: TurnVerdict,
}

impl VoiceTurn {
    pub const TYPE: &str = "pai_msgs/VoiceTurn";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/turn";

    /// One a turn, as its verdict is reached: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// What the lamp decided on a turn (`voice/decision`, #7267): answered it
/// itself, handed work over, or held its answer back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Answered,
    Handed,
    HeldBack,
    /// The turn failed ([`VoiceDecision::error`] says why).
    Error,
}

/// Where a hand-over stands ([`VoiceDecision::stage`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandStage {
    /// The tasks part prepared it; it waits for the person's yes.
    Prepared,
    /// The yes was taken and the tasks part started it.
    Started,
    /// The person said no, or a corrected ask replaced it.
    Declined,
}

/// The most tool names one decision lists.
pub const DECISION_MOST_TOOLS: usize = 8;
/// The most bytes of one tool's name in a decision.
pub const DECISION_MOST_TOOL_BYTES: usize = 40;

/// What the lamp decided on a turn (`voice/decision`, #7267): answered it
/// with these tools, handed work over to an engine (prepared, started or
/// declined, with the task's number as `tasks/status` gives it), or held its
/// answer back. Names and numbers only, never words, so it is always
/// published. Beside `voice/turn`, whose `Copy` type Policy reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceDecision {
    /// The turn's request, as `voice/heard` and `voice/turn` number it.
    pub request: u64,
    pub kind: DecisionKind,
    /// The functions the turn called, by name, each once, in name order
    /// (not the order called): at most [`DECISION_MOST_TOOLS`], each at most
    /// [`DECISION_MOST_TOOL_BYTES`] lowercase letters, digits or `_`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// The task's number in the tasks part's store (`handed` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<u64>,
    /// Who has the work, as `tasks/status` names it: required on `handed`,
    /// 1..32 lowercase letters, digits or `_`, and on nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<HandStage>,
    /// Milliseconds from the words heard to the answer's first audio, as
    /// the journal's "first answer audio N ms after the words were heard"
    /// says it. It may come in a later decision for the same request: the
    /// latest decision of a request wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_reply_ms: Option<u32>,
    /// The earlier request this line steers or joins (or whose task it
    /// goes into), when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_request: Option<u64>,
    /// Why the turn failed (`error` only): a short code name, at most
    /// [`DECISION_MOST_TOOL_BYTES`] lowercase letters, digits or `_`; never
    /// a person's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `text` cut to at most `most` bytes, on a whole character.
pub fn cut_whole_chars(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

impl VoiceDecision {
    pub const TYPE: &str = "pai_msgs/VoiceDecision";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/decision";

    /// One a turn's decision, and one a hand-over's step: no period.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// A turn answered with `tools`: the first [`DECISION_MOST_TOOLS`]
    /// names, each cut to [`DECISION_MOST_TOOL_BYTES`].
    pub fn answered<'a>(request: u64, tools: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            tools: tools
                .into_iter()
                .take(DECISION_MOST_TOOLS)
                .map(|name| cut_whole_chars(name, DECISION_MOST_TOOL_BYTES).to_owned())
                .collect(),
            ..Self::of(request, DecisionKind::Answered)
        }
    }

    /// Task `task` handed to `engine` in `request`, at `stage`.
    pub fn handed(request: u64, task: u64, engine: Option<&str>, stage: HandStage) -> Self {
        Self {
            task: Some(task),
            engine: engine.map(|engine| engine.replace('-', "_")),
            stage: Some(stage),
            ..Self::of(request, DecisionKind::Handed)
        }
    }

    /// A turn whose answer was held back.
    pub fn held_back(request: u64) -> Self {
        Self::of(request, DecisionKind::HeldBack)
    }

    /// A turn that failed, for `code`, cut to [`DECISION_MOST_TOOL_BYTES`].
    pub fn failed(request: u64, code: &str) -> Self {
        Self {
            error: Some(cut_whole_chars(code, DECISION_MOST_TOOL_BYTES).to_owned()),
            ..Self::of(request, DecisionKind::Error)
        }
    }

    fn of(request: u64, kind: DecisionKind) -> Self {
        Self {
            request,
            kind,
            tools: Vec::new(),
            task: None,
            engine: None,
            stage: None,
            first_reply_ms: None,
            host_request: None,
            error: None,
        }
    }

    pub fn check(&self) -> Result<(), Invalid> {
        let code_named = |code: &String| {
            !code.is_empty()
                && code.len() <= DECISION_MOST_TOOL_BYTES
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        };
        if (self.kind == DecisionKind::Error) != self.error.as_ref().is_some_and(code_named) {
            return invalid(format!(
                "an error, and only an error, has a code of 1..{DECISION_MOST_TOOL_BYTES} lowercase letters, digits or _"
            ));
        }
        // Names only: a function's name, never words a caller put there.
        if self.tools.len() > DECISION_MOST_TOOLS || !self.tools.iter().all(code_named) {
            return invalid(format!(
                "at most {DECISION_MOST_TOOLS} tools, each 1..{DECISION_MOST_TOOL_BYTES} lowercase letters, digits or _"
            ));
        }
        let fits = if self.kind == DecisionKind::Handed {
            self.task.is_some()
                && self.stage.is_some()
                && self.engine.as_deref().is_some_and(tasks::engine_named)
        } else {
            self.task.is_none() && self.engine.is_none() && self.stage.is_none()
        };
        if !fits {
            return invalid(
                "a task, its engine (1..32 lowercase letters, digits or _) and its stage go with a hand-over, and only with one".into(),
            );
        }
        Ok(())
    }
}

/// A line the voice held as a remark about the lamp in a busy room
/// (`voice/remarked`, #4175, `PAI_REMARK_ABOUT_IT`): "That lamp is cute."
/// said between two people. It gets no words; Expression may answer it with
/// one small glance, as a living thing that heard itself mentioned would.
/// Only the request's number: never its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRemarked {
    /// The line's request, as `voice/heard` and `voice/turn` number it.
    pub request: u64,
}

impl VoiceRemarked {
    pub const TYPE: &str = "pai_msgs/VoiceRemarked";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/remarked";

    /// One a remark held, as it is held: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// Who had the lamp say a line (`voice/line`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineBy {
    /// The lamp's own words: its answers, its fixed phrases.
    Lamp,
    /// A paired computer's `say`, word for word.
    Computer,
    /// A skill's `say`.
    Skill,
}

/// Where a line's words came from (`voice/line`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSource {
    /// The model's answer: the provider's transcript of it.
    Reply,
    /// Words as sent, rendered straight through the speech service.
    Exact,
    /// A fixed line played from the speech cache.
    Cached,
    /// A line recorded at build time.
    Recording,
}

/// A line the lamp says (`voice/line`, #4209): once, when it begins to play
/// (a reply: when it has played to its end or been cut). The lamp's own words, or the
/// words a computer or a skill had it say, never a person's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaidLine {
    pub text: String,
    pub by: LineBy,
    pub source: LineSource,
    /// The computer's name (its pairing's) or the skill's, when `by` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The request this answers, as `voice/said` numbers it, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<u64>,
    /// A reply that was cut short (talked over, stopped, or the voice
    /// went on): `text` is what the model wrote, which the lamp may not
    /// have said in full. Absent when the line played to its end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// `owner` on a reply said while the owner was alone in view, every
    /// moment of it (`voice/src/said_scope.rs`): the only reply a computer
    /// may be told (pai-control's `lamp.said`). Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<LineScope>,
}

/// Whose a line is ([`SaidLine::scope`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineScope {
    Owner,
}

impl SaidLine {
    pub const TYPE: &str = "pai_msgs/SaidLine";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/line";

    /// One a line, as it begins: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// The lamp's lines (`voice/line`), apart from the first topics.
pub fn line_topics() -> Vec<(&'static str, Declaration)> {
    vec![(SaidLine::TOPIC, SaidLine::declaration())]
}

/// A hand in view (`humans/hands/tracked`, #4375's follow a hand): the
/// palm's centre from the picture's left and top and its width, each a share
/// of the picture's width or height, whether the hand is open, and how sure
/// the tracker is. Never the picture or its keypoints. One a look while a
/// hand is wanted and seen ([`HandsWanted`]); none while it isn't, and a
/// hand not heard of for a second is gone (pai-control, `watch::HAND_GONE`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandTrack {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub open: bool,
    pub confidence: f32,
}

impl HandTrack {
    pub const TYPE: &str = "pai_msgs/HandTrack";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/hands/tracked";

    /// One a look, no period promised: a hand seen, not a state kept.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// Every share is from 0 to 1.
    pub fn check(&self) -> Result<(), Invalid> {
        for (name, value) in [
            ("x", self.x),
            ("y", self.y),
            ("size", self.size),
            ("confidence", self.confidence),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return invalid(format!("hand {name} is {value}: from 0 to 1"));
            }
        }
        Ok(())
    }
}

/// Whether anyone wants a hand looked for (`humans/hands/wanted`): pai-control
/// says `true` while a computer's `look` at `hand` stands, `false` when it
/// ends. While it is true the eyes also look for a hand with no face near,
/// in the whole picture, and say `humans/hands/tracked`; with a near face
/// they look for hands in any case (`humans/gestures`). With nobody wanting
/// one and nobody near, nothing runs and nothing is published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandsWanted {
    pub wanted: bool,
}

impl HandsWanted {
    pub const TYPE: &str = "pai_msgs/HandsWanted";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/hands/wanted";
    /// The one unit the eyes take it from: pai-control's service, run as
    /// `pai` (`deploy/product/pai-control.service`), as the kernel names
    /// each message's sender (`pai_bus::Bus::subscribe_from`; bus.md,
    /// "Writers checked"). Any other process in the bus's group, which could
    /// otherwise make the eyes look for hands with nobody near, is refused.
    /// pai-control says a standing "wanted" again every 10 s, so eyes that
    /// start after it, which never read the kept file, learn it within that.
    pub const WRITERS: &'static [pai_bus::Writer] =
        &[pai_bus::Writer::new("pai-control.service", "pai")];

    /// The newest says it: a latecomer reads whether one is wanted now.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// A person's gesture's kind on `humans/gestures` (a hand on the lamp's
/// touch strip is [`Gesture`], not this).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanGestureKind {
    RaisedHand,
    /// Not said yet: for the thumbs-up's own rules to come.
    ThumbsUp,
    /// The index finger held up, the other fingers curled: a finger
    /// raised, not a point at something. Not said yet: for its own rules
    /// to come.
    IndexUp,
    /// Not said yet: for the wave to come, from the body's points.
    Wave,
}

/// What a gesture was seen by: a hand's landmarks, or the body's points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanGestureFrom {
    Hand,
    Body,
}

/// A gesture seen (`humans/gestures`): a person near the lamp raised a
/// hand. `kind`; `x` and `y`, the hand's centre as shares of the picture's
/// width and height from its left and top; `size`, the palm's length as a
/// share of the picture's width; `confidence`, 0 to 1; `from`, what showed it (a hand's landmarks). One
/// message when the gesture is first held long enough, never repeated
/// while it is held. Never the picture, the keypoints or who it is
/// (pai-eyes, docs/eyes.md, "Gestures"). `thumbs_up`, `index_up`, `wave` and
/// `body` are for what comes later (their own rules; the wave from the
/// body's points) and not said yet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HumanGesture {
    pub kind: HumanGestureKind,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub confidence: f32,
    pub from: HumanGestureFrom,
}

impl HumanGesture {
    pub const TYPE: &str = "pai_msgs/HumanGesture";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/gestures";

    /// One a gesture, no period promised: something that happened, not a
    /// state kept.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// Every share is from 0 to 1.
    pub fn check(&self) -> Result<(), Invalid> {
        for (name, value) in [
            ("x", self.x),
            ("y", self.y),
            ("size", self.size),
            ("confidence", self.confidence),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return invalid(format!("gesture {name} is {value}: from 0 to 1"));
            }
        }
        Ok(())
    }
}

/// The hands' topics: the hand-follow's two and the gestures seen, apart
/// from the first topics.
pub fn hand_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (HandTrack::TOPIC, HandTrack::declaration()),
        (HandsWanted::TOPIC, HandsWanted::declaration()),
        (HumanGesture::TOPIC, HumanGesture::declaration()),
    ]
}

/// The voice's turns' verdicts (#1155), decisions (#7267) and exchanges
/// (#9211), apart from the first topics.
pub fn turn_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (VoiceTurn::TOPIC, VoiceTurn::declaration()),
        (VoiceDecision::TOPIC, VoiceDecision::declaration()),
        (VoiceExchange::TOPIC, VoiceExchange::declaration()),
    ]
}

/// Legacy `voice/tone` event. The voice no longer publishes this topic.
/// Arousal ranges from calm (-1) to lively (+1), from the line's
/// prosody, how sure that is, and its valence, down (-1) to glad (+1), from
/// its words when a word says it. Numbers only: never the words or the
/// sound.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoiceTone {
    /// The line's request, as `voice/heard` numbers it.
    pub request: u64,
    pub arousal: f32,
    pub sure: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valence: Option<f32>,
}

impl VoiceTone {
    pub const TYPE: &str = "pai_msgs/VoiceTone";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/tone";

    /// One a line, once its words are in: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// The memory requests whose answer names the exchanges they removed,
/// `"exchanges":{"<scope>":[turn ids]}` (#7771), each by
/// [`history_turn_id`], for the voice to delete the same turns from the
/// account's history. No other answer's `exchanges` is read.
pub const MEMORY_FORGETS_TELLING_EXCHANGES: [&str; 5] = [
    "forget",
    "forget_last",
    "forget_all",
    "forget_said",
    "exchanges_forget",
];

/// The memory request that pages the rest of the exchanges a forget
/// removed, when its answer said `"exchanges_more":true`, by the
/// `"exchanges_token"` that answer gave (`{"op":"forgot_exchanges",
/// "token":…}`; a token not kept is refused `rest_gone`, #7771).
pub const MEMORY_FORGOT_EXCHANGES_OP: &str = "forgot_exchanges";

/// The field a voice with `PAI_HISTORY_FORGET=on` adds, `true`, to each of
/// [`MEMORY_FORGETS_TELLING_EXCHANGES`]: the memory then keeps what the
/// forget removed on its disk, in the forget's own transaction, until the
/// voice says it is on its own queue ([`MEMORY_HISTORY_UNSENT_DONE_OP`]),
/// and the answer says the rows' range, `"unsent":[from,to]`. Without it,
/// nothing is kept (the first builder's switch-on condition on #8086).
pub const MEMORY_HISTORY_UNSENT_FIELD: &str = "history_unsent";

/// The memory request that pages what forgets asked with
/// [`MEMORY_HISTORY_UNSENT_FIELD`] removed and the voice has not yet said
/// done, oldest first: `{"op":"history_unsent","after":<seq>}` answered
/// `{"ok":true,"exchanges":{"<scope>":[turn ids]},"all":["p-…"],
/// "to":<last seq or null>,"more":…}`.
pub const MEMORY_HISTORY_UNSENT_OP: &str = "history_unsent";

/// The memory request that lets go of those rows once the voice has them on
/// its own queue: `{"op":"history_unsent_done","from":<seq>,"to":<seq>}`,
/// both included.
pub const MEMORY_HISTORY_UNSENT_DONE_OP: &str = "history_unsent_done";

/// The memory request that answers its store's epoch,
/// `{"ok":true,"epoch":"<8 hex>"}` (#7771): for [`history_turn_id`].
pub const MEMORY_HISTORY_EPOCH_OP: &str = "history_epoch";

/// A memory exchange's id on the account's history (#7771):
/// `<epoch>.<scope>:<id>`. The epoch is the memory store's own, 8 hex
/// characters minted when the store is made and again when it is wiped
/// whole, so an exchange id the memory gives again after a wipe (ids
/// start at 1 in a new store) never names a turn deleted before it. The
/// scope is a known person's `p-` id or `everyone`. The only maker of the
/// id: the memory's forget answers, and the voice's save of a turn, call
/// it.
pub fn history_turn_id(epoch: &str, scope: &str, id: u64) -> String {
    format!("{epoch}.{scope}:{id}")
}

/// A memory store's epoch as [`history_turn_id`] takes it: 8 lowercase
/// hex characters.
pub fn is_history_epoch(epoch: &str) -> bool {
    epoch.len() == 8
        && epoch
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The scope of a [`history_turn_id`], when `turn` is one: a well-formed
/// epoch, a scope and a number.
pub fn history_turn_scope(turn: &str) -> Option<&str> {
    let (epoch, rest) = turn.split_once('.')?;
    let (scope, id) = rest.rsplit_once(':')?;
    (is_history_epoch(epoch) && !scope.is_empty() && id.parse::<u64>().is_ok()).then_some(scope)
}

/// Memory has forgotten everything it kept under a person, asked by the
/// app or by voice (`memory/forgot`), so every other part lets its own go
/// too. The person's id only, or none
/// when every person's was forgotten. Never a name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryForgot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

impl MemoryForgot {
    pub const TYPE: &str = "pai_msgs/MemoryForgot";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "memory/forgot";

    /// Once a forget: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// A person is one of memory's own ids, never a name: a person's
    /// ([`known::is_person_id`]), its rules' twin (`r-` for `p-`), or the
    /// room's (`everyone`). Memory tells no other id it was asked to forget
    /// (the reviewer's P3 1 on #2488).
    pub fn check(&self) -> Result<(), &'static str> {
        match self.person.as_deref() {
            None | Some("everyone") => Ok(()),
            Some(person) if known::is_person_id(person) => Ok(()),
            Some(person)
                if person
                    .strip_prefix("r-")
                    .is_some_and(|rest| known::is_person_id(&format!("p-{rest}"))) =>
            {
                Ok(())
            }
            Some(_) => Err("a person is memory's own id: p-…, its r-… twin, or everyone"),
        }
    }
}

/// The voice's tone of each line, apart from the first topics.
pub fn tone_topics() -> Vec<(&'static str, Declaration)> {
    vec![(VoiceTone::TOPIC, VoiceTone::declaration())]
}

/// The lamp's own light: what is asked for (`light/command`) and what is
/// shown (`light/state`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Light {
    pub on: bool,
    /// One of [`Light::COLOURS`], by name.
    pub colour: String,
    /// How bright, from 1, the dimmest, to [`Light::BRIGHTEST`].
    pub level: u8,
}

impl Light {
    pub const TYPE: &str = "pai_msgs/Light";
    pub const VERSION: u32 = 1;
    /// What is asked for, and what is shown.
    pub const TOPICS: [&str; 2] = ["light/command", "light/state"];
    /// The ten colours a light may be.
    pub const COLOURS: [&str; 10] = [
        "yellow", "red", "green", "blue", "cyan", "purple", "orange", "pink", "white", "warm",
    ];
    pub const BRIGHTEST: u8 = 5;
    /// Each colour as the ring draws it, each channel a share of the
    /// brightest, in the order of [`Light::COLOURS`]. The ring's face and
    /// `pai-cloud`'s answers to the app (`docs/cloud.md`) both read it.
    /// `warm` is the amber the lamp has always rested in: no blue at all,
    /// because at two or three steps a little blue lands on some pixels and
    /// not on others, and the ring looks pink in places.
    pub const TINTS: [(&str, [f32; 3]); 10] = [
        ("yellow", [1.0, 0.80, 0.0]),
        ("red", [1.0, 0.0, 0.0]),
        ("green", [0.0, 1.0, 0.12]),
        ("blue", [0.0, 0.22, 1.0]),
        ("cyan", [0.0, 0.90, 1.0]),
        ("purple", [0.62, 0.0, 1.0]),
        ("orange", [1.0, 0.34, 0.0]),
        ("pink", [1.0, 0.22, 0.42]),
        ("white", [1.0, 0.88, 0.72]),
        ("warm", [1.0, 0.55, 0.0]),
    ];

    /// The light now replaces the one before. When it changes, and once a
    /// second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).every(Duration::from_secs(1))
    }

    /// A light of a colour and a level that there are, or why not.
    pub fn new(on: bool, colour: &str, level: u8) -> Result<Self, Invalid> {
        let light = Self {
            on,
            colour: colour.into(),
            level,
        };
        light.check().map(|()| light)
    }

    pub fn is_colour(name: &str) -> bool {
        Self::COLOURS.contains(&name)
    }

    /// The colour is one of the ten and the level from 1 to 5, whether the
    /// light is on or off: a light that is off still has the colour it
    /// would be.
    pub fn check(&self) -> Result<(), Invalid> {
        if !Self::is_colour(&self.colour) {
            return invalid(format!(
                "{:?} is not a colour of the light: {}",
                self.colour,
                Self::COLOURS.join(", ")
            ));
        }
        if !(1..=Self::BRIGHTEST).contains(&self.level) {
            return invalid(format!(
                "level {} is not from 1 to {}",
                self.level,
                Self::BRIGHTEST
            ));
        }
        Ok(())
    }
}

/// How well a part is: one of `ok`, `warn`, `error` or `stale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Error,
    /// The part has not been heard from, said by whoever watches it.
    Stale,
}

/// One fact beside a part's health, both sides text as in ROS's
/// `diagnostic_msgs/KeyValue`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
}

/// One part's health (`diagnostics`): ROS's
/// `diagnostic_msgs/DiagnosticStatus` without `hardware_id`, of which one
/// lamp has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub level: Level,
    /// The part this is about.
    pub name: String,
    /// What is the matter, for a person. Empty when nothing is.
    pub message: String,
    /// A few facts that explain the level.
    pub values: Vec<KeyValue>,
}

impl Diagnostic {
    pub const TYPE: &str = "pai_msgs/Diagnostic";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "diagnostics";

    /// `name` is well: nothing is the matter and there is nothing to say.
    pub fn ok(name: &str) -> Self {
        Self::new(Level::Ok, name, "")
    }

    /// `name` is at `level`, and `message` says why, for a person.
    pub fn new(level: Level, name: &str, message: &str) -> Self {
        Self {
            level,
            name: name.to_owned(),
            message: message.to_owned(),
            values: Vec::new(),
        }
    }

    /// The fact that says a part's state beside its level; with
    /// [`Self::STOPPING`] the part is stopping on purpose (#2415's P3).
    pub const STATE: &str = "state";
    /// [`Self::STATE`]'s value of a part that stops on purpose.
    pub const STOPPING: &str = "stopping";

    /// `name` is stopping on purpose, not failing: an `ok` report with
    /// `state` = `stopping`. pai-health forgets the part rather than count
    /// its silence as a part that stopped working; it is tracked again once
    /// it reports again. A fact, not a field or a level, so a reader a
    /// version behind takes it as one more well report (#1505's rule).
    pub fn stopping(name: &str) -> Self {
        Self::new(Level::Ok, name, "stopped on purpose").with(Self::STATE, Self::STOPPING)
    }

    /// Whether this report says its part is stopping on purpose. One at
    /// `error` is not, whatever its facts say: the body's last report when
    /// it stops on a fault (too warm, pushed against) says `state` =
    /// `stopping` too, and is why it stopped, so pai-health keeps it.
    pub fn is_stopping(&self) -> bool {
        self.level != Level::Error
            && self
                .values
                .iter()
                .any(|value| value.key == Self::STATE && value.value == Self::STOPPING)
    }

    /// The same with one more fact beside it.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl ToString) -> Self {
        self.values.push(KeyValue {
            key: key.to_owned(),
            value: value.to_string(),
        });
        self
    }

    /// A stream every part publishes to: one part's report does not
    /// replace another's. Once a second.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event).every(Duration::from_secs(1))
    }
}

impl Level {
    /// How bad, for putting the worst first: ok, stale, warn, error. A
    /// part that has gone quiet is worse than one that is well and not as
    /// bad as one that says something is wrong.
    pub fn rank(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Stale => 1,
            Self::Warn => 2,
            Self::Error => 3,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Stale => "stale",
        }
    }
}

/// One part's place in the lamp's health.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthItem {
    /// The part, as it named itself on `diagnostics`.
    pub name: String,
    pub level: Level,
    /// What is the matter, for a person. Empty when nothing is.
    pub message: String,
    /// How long ago it last reported, in milliseconds.
    pub age_ms: u64,
}

/// How the whole lamp is (`robot/health`): every part's newest report put
/// together in one snapshot.
///
/// A part says how it is on `diagnostics` and never says of itself that
/// it is stale. Whoever writes this does: a part not heard from for five
/// seconds is `stale`, and a part that is expected and has never reported
/// is in `missing`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    /// The worst level among the items; `stale` at least if a part is
    /// missing.
    pub level: Level,
    /// The worst item's name and message, for a person: `body: yaw is
    /// hot`. Empty when all is well.
    pub message: String,
    /// Every part that has reported, the worst first.
    pub items: Vec<HealthItem>,
    /// Parts that are expected and have never reported.
    pub missing: Vec<String>,
    /// How long, in milliseconds, the longest-quiet part has gone
    /// unheard (its item's `age_ms`), counting only a part that has said
    /// `ok` at least once since whoever writes this started and is now
    /// past the stale time: a part that came up well and then stopped,
    /// not one that never came up (#1681). A part whose last word was
    /// `error` is left out: it keeps that level while quiet, and `level`
    /// says it already. 0 when there is none, and then
    /// left out, so a lamp with no such part sends what it sent before and
    /// a reader that does not know the field is untouched.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quiet_ms: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

impl Health {
    pub const TYPE: &str = "pai_msgs/Health";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "robot/health";

    /// How the lamp is now replaces how it was. When it changes and every
    /// five seconds, and it means nothing after fifteen: a health that
    /// nobody renews is not a healthy lamp.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(5))
            .lasting(Duration::from_secs(15))
    }

    /// The level is the worst there is, and the items are worst first.
    pub fn check(&self) -> Result<(), Invalid> {
        let worst = self
            .items
            .iter()
            .map(|item| item.level)
            .chain((!self.missing.is_empty()).then_some(Level::Stale))
            .max_by_key(|level| level.rank())
            .unwrap_or(Level::Ok);
        if self.level != worst {
            return invalid(format!(
                "the level is {} and the worst of its parts is {}",
                self.level.as_str(),
                worst.as_str()
            ));
        }
        if self
            .items
            .windows(2)
            .any(|pair| pair[0].level.rank() < pair[1].level.rank())
        {
            return invalid("the items are not worst first".into());
        }
        Ok(())
    }
}

/// The computer the lamp runs on (`board/state`): the numbers, for
/// programs and plots. Whether a number is too high is not said here but
/// on `diagnostics`, by whoever publishes this.
///
/// What could not be measured is left out, never written as nothing: a
/// board with no Wi-Fi has no `wifi_dbm`, not one of 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardState {
    /// Each temperature the board reports, by its sensor's name, in
    /// degrees Celsius.
    pub temperature_c: BTreeMap<String, f32>,
    /// The load over the last minute for each processor: 1.0 is every
    /// processor busy.
    pub cpu_load: f32,
    /// How much of the memory is in use, from 0 to 1.
    pub memory_used: f32,
    /// How much of the disk the system is on is free, from 0 to 1.
    pub disk_free: f32,
    /// Seconds since the board started.
    pub uptime_s: u64,
    /// The Wi-Fi signal, in dBm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wifi_dbm: Option<i32>,
    /// Whether the clock is set from the network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_synced: Option<bool>,
}

impl BoardState {
    pub const TYPE: &str = "pai_msgs/BoardState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "board/state";

    /// The board now replaces the board before. Every five seconds, and
    /// it means nothing after fifteen.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(5))
            .lasting(Duration::from_secs(15))
    }

    /// The fractions are fractions and nothing is not a number.
    pub fn check(&self) -> Result<(), Invalid> {
        for (name, value) in [
            ("memory_used", self.memory_used),
            ("disk_free", self.disk_free),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return invalid(format!("{name} is {value}: from 0 to 1"));
            }
        }
        if !self.cpu_load.is_finite() || self.cpu_load < 0.0 {
            return invalid(format!("cpu_load is {}", self.cpu_load));
        }
        if let Some((name, value)) = self
            .temperature_c
            .iter()
            .find(|(_, value)| !value.is_finite())
        {
            return invalid(format!("temperature {name} is {value}"));
        }
        Ok(())
    }
}

/// The lamp's name was heard in what its microphone hears (`name/heard`):
/// "Hey Lamp" or "Lamp ơi", as a sound, by a part that listens for
/// nothing else. It is a sign that the lamp was called and never proof:
/// a name like the lamp's sets it off, and a call can be missed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NameHeard {
    /// How sure the listener was, from 0 to 1: the highest it reached
    /// while the name was being said.
    pub score: f32,
    /// How long before this was sent the name began to be heard, in
    /// milliseconds.
    pub ago_ms: u32,
}

impl NameHeard {
    pub const TYPE: &str = "pai_msgs/NameHeard";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "name/heard";
    /// The same hearing's first sign (#782): said as soon as the score
    /// reaches the listener's bar, while the name is still being said,
    /// with the score so far, and `ago_ms` from when it reached it. Its
    /// final word is still on [`Self::TOPIC`], with the highest score. A
    /// first sign with no final word was a near miss.
    pub const RISING_TOPIC: &str = "name/rising";
    /// A hearing that reached a lower bar than the listener's own
    /// (`pai-name --near`): said when it is over, with
    /// the highest score it reached and `ago_ms` from when it reached that
    /// bar, so its window is from then to the message's time. One that
    /// reached the listener's bar is said here too. Nothing reads it as
    /// the name alone.
    pub const NEAR_TOPIC: &str = "name/near";
    /// One step's score of the listener, at `pai-name --steps`' score or
    /// over (#9697): said as it comes, about every 80 ms while the score is
    /// up, with `ago_ms` from the step's own sound. No hearing: the voice's
    /// words rule (`PAI_NAME_WORDS`) reads a line's highest step so far and
    /// where the score first rose from these. Nothing reads one as the name.
    /// In no list of topics ([`name_topics`]): it is declared by its
    /// publisher and off unless `--steps` is given.
    pub const STEP_TOPIC: &str = "name/step";
    /// A hearing in no line the voice took that the voice's quiet path
    /// rules a call (`PAI_NAME_QUIET`, #9697): said by the voice's
    /// coordinator, which alone has the measure of how bright the
    /// hearing's sound was, with the hearing's top score and `ago_ms` from
    /// its first step at 0.5. Its second route reads it and lets that
    /// hearing be a call as pai-name's own hearing in no line is without
    /// the words rule. In no list of topics ([`name_topics`]): declared by
    /// its publisher, and never said unless that switch is on.
    pub const QUIET_TOPIC: &str = "name/quiet";

    /// Each hearing is over when it has been sent. None is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// The score is a share.
    pub fn check(&self) -> Result<(), Invalid> {
        if !(0.0..=1.0).contains(&self.score) {
            return invalid(format!("score is {}: from 0 to 1", self.score));
        }
        Ok(())
    }
}

/// "Stop", "wait" or "hold on" was heard in what the microphone hears
/// (`stop/heard`, #828): by `pai-name`'s fourth model, `stop.onnx`, on the
/// numbers it already makes for the name. A sign, never proof: talk sets
/// it off now and then, and a word under a louder voice is missed. Said at
/// the step the score first reaches the listener's bar, since a stop is
/// wanted at once.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StopHeard {
    /// How sure the listener was, from 0 to 1, at that step.
    pub score: f32,
    /// How long before this was sent the score reached the bar, in
    /// milliseconds.
    pub ago_ms: u32,
}

impl StopHeard {
    pub const TYPE: &str = "pai_msgs/StopHeard";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "stop/heard";

    /// Each hearing is over when it has been sent. None is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// The score is a share.
    pub fn check(&self) -> Result<(), Invalid> {
        if !(0.0..=1.0).contains(&self.score) {
            return invalid(format!("score is {}: from 0 to 1", self.score));
        }
        Ok(())
    }
}

/// Whether the lamp is paused (`robot/pause`), as the keeper was last told
/// (`docs/keeper.md`, "Named states and the pause"). A paused part does no
/// new work and holds what it has; it is still running and ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pause {
    pub paused: bool,
}

impl Pause {
    pub const TYPE: &str = "pai_msgs/Pause";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "robot/pause";

    /// Said when it changes and kept until the next: a lamp is paused until
    /// it is resumed, or until the bus is made again at power-up.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// The stand a person asked for by voice (`body/stand_asked`, #4135): a
/// share of the lamp's own factory stand in percent, 1 to 100 (the stand as
/// made), as pai-body's `--stand-share`. Never 0: a lamp that folds is
/// resting, not standing low. Kept until the next one, or until the bus is made
/// again at power-up, as [`Pause`]; pai-body takes it in place of its
/// `--stand-share`. Published by `pai-skills` for the pose skill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandAsked {
    pub share: u8,
}

impl StandAsked {
    pub const TYPE: &str = "pai_msgs/StandAsked";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "body/stand_asked";
    /// The most a share may be: the stand as made.
    pub const MOST: u8 = 100;
    /// The least: a stand, not a fold.
    pub const LEAST: u8 = 1;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    /// A share outside [`Self::LEAST`]..=[`Self::MOST`] is no stand asked.
    pub fn check(&self) -> Result<(), &'static str> {
        if !(Self::LEAST..=Self::MOST).contains(&self.share) {
            return Err("share not 1 to 100");
        }
        Ok(())
    }
}

/// Installation attempts for a target put back after a failed start.
/// The original cause survives a successful second attempt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRetry {
    pub sequence: u64,
    pub cause: String,
    pub attempts: u8,
}

/// What lamp-update is doing and last did (`update/status`, #2194), for the
/// app's Lamp 2 page through pai-cloud. Read from lamp-update's own records
/// and where its round is, never kept anywhere else: `running` is the build
/// the lamp runs, `now` one of [`UpdateStatus::NOW`], `last` the last round's
/// outcome by its name (`up-to-date`, `switched`, `refused`, ...), the build
/// it was about where it names one, and when. No reason text, which may
/// carry paths. Said at each phase and again every minute, and stale three
/// minutes after the last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub running: Option<UpdateBuild>,
    pub now: String,
    pub last: Option<UpdateResult>,
    /// Harness put on the lamp before its sign-in (#5197): only with
    /// `PAI_HARNESS_AT_ONBOARDING=on` (on a product lamp, also with it
    /// unset: the build's default), else absent, so the app shows no
    /// Harness step. An older reader passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<HarnessInstall>,
    /// The round under way (#5473), for the app's Software update screen:
    /// only while `now` is not `idle`, else absent. An older reader passes
    /// over it, and a status without it reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<UpdateRound>,
    /// The agents (engines) the lamp's Harness has, by name (#6240): only
    /// said by lamp-update. `hermes` and
    /// `openclaw` always, from their install records, and every other
    /// engine Harness says the lamp's own machine has (the lead's rule of
    /// 12 Nov: no fixed list). An older reader passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines: Option<BTreeMap<String, EngineInstall>>,
    /// The newest build the lamp refused (put back and not tried again) that is
    /// newer than the one it runs (#6266), so the app can say that an update is
    /// blocked, and why, and offer a retry. Absent when none is. An older
    /// reader passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<UpdateRefused>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<UpdateRetry>,
}

/// A refused build, for the app (#6266): `reason` one of
/// [`UpdateRefused::REASONS`], a fixed name and never the refusal's own text,
/// which names paths and parts. The owner's retry (`update.check` with
/// `retry` set to `sequence`) drops it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRefused {
    pub sequence: u64,
    pub reason: String,
    pub at_unix_ms: u64,
}

impl UpdateRefused {
    /// `cut_short`: switches cut short (power lost, a reboot) three times in a
    /// row; `held`: a part held still by a passing local state (a kept unplug
    /// request) right after the switch; `part_unwell`: a part not well after
    /// it; `other`: anything else (the switch's own steps, the quiet moment).
    pub const REASONS: [&str; 4] = ["cut_short", "held", "part_unwell", "other"];

    /// Whether the fields are ones lamp-update could have said.
    pub fn check(&self) -> bool {
        Self::REASONS.contains(&self.reason.as_str())
    }
}

/// One agent (engine) of the lamp's Harness, for the app (#6240): `state`
/// one of [`EngineInstall::STATES`], `version` with `installed` only,
/// `reason` with `failed` only and always with it, one of
/// [`EngineInstall::REASONS`], never free text. `at_unix_ms` is when the
/// install's record last changed, absent when there is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInstall {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_unix_ms: Option<u64>,
}

impl EngineInstall {
    /// Turned off on this lamp; missing; missing, and the app's tap waits
    /// for lamp-update's next round; being put there; being put there,
    /// frozen while someone speaks; there; the last try failed.
    pub const STATES: [&str; 7] = [
        "off",
        "not_installed",
        "waiting",
        "installing",
        "frozen",
        "installed",
        "failed",
    ];
    /// Why the last try failed, for the app: too little memory or disk,
    /// no user namespace for the agent, stopped as the voice was not quiet
    /// too long, stopped as the voice's privacy reading was lost, or any
    /// other failure.
    pub const REASONS: [&str; 6] = [
        "no_memory",
        "no_space",
        "no_userns",
        "interrupted",
        "privacy_lost",
        "failed",
    ];

    /// Whether every field is one lamp-update could have said: a known
    /// `state`, a `reason` only with `failed` (and always with it) and from
    /// the list, a `version` only with `installed`, of letters, digits and
    /// dots.
    pub fn check(&self) -> bool {
        Self::STATES.contains(&self.state.as_str())
            && match &self.reason {
                None => self.state != "failed",
                Some(reason) => self.state == "failed" && Self::REASONS.contains(&reason.as_str()),
            }
            && self.version.as_ref().is_none_or(|version| {
                self.state == "installed"
                    && !version.is_empty()
                    && version.len() <= 64
                    && version
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.')
            })
    }
}

/// The app's install of a missing agent (`update/engine_install`, #6240):
/// pai-cloud asks `lamp-update serve` to install `engine` at its next
/// round, past the install's own quiet-stretch and clock windows; the
/// round's other rules and the install's own floors, freeze and privacy
/// stop stay. Said once for each ask pai-cloud takes, at most one a
/// minute. Only a `serve` subscribes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInstallAsk {
    pub engine: String,
}

impl EngineInstallAsk {
    pub const TYPE: &str = "pai_msgs/EngineInstallAsk";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "update/engine_install";
    /// The least time between two asks taken, on either side: pai-cloud
    /// refuses an ask sooner, and `serve` drops one.
    pub const AGAIN_AFTER: Duration = Duration::from_secs(60);

    /// A stream with no period, as [`UpdateCheck`]: nothing is kept, so a
    /// lamp-update that starts later never takes an old ask for a new one.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

impl UpdateStatus {
    /// Whether the round under way goes to a build newer than the one the
    /// lamp runs (#6284): said from the moment the round has read and
    /// checked the channel's build, before anything is fetched, and through
    /// every phase after. A round that only checks and finds the lamp
    /// current never says it.
    pub fn brings_a_build(&self) -> bool {
        if self.now == "idle" {
            return false;
        }
        if self.now != "checking" {
            return true;
        }
        self.round
            .as_ref()
            .and_then(|round| round.target.as_ref())
            .is_some_and(|target| {
                self.running
                    .as_ref()
                    .is_none_or(|running| target.sequence > running.sequence)
            })
    }
}

/// The owner's Auto update turned off (#8769): setup's change helper writes
/// it (`update.auto` off from the app) and removes it (on); lamp-update reads
/// it each round, and pai-cloud says it to the app. Absent, on a new lamp
/// and after a reset, Auto update is on. Keep this single updater-owned
/// path across upgrades and rollback so either setup can re-enable updates.
pub const AUTO_UPDATE_OFF: &str = "/etc/lampOS/setup/auto-update-off";

/// While Loudness boost is on, setup's change helper keeps
/// [`speaker_boost::DROPIN`] on the
/// image's `pai-cmedia-speaker.service`, which pins the C-Media card's
/// hardware "Speaker" at each boot and each return of the card; absent (a
/// new lamp, a reset, or off), the pin is the image's or the factory's, as
/// before.
pub mod speaker_boost {
    /// The unit whose pin the drop-in raises.
    pub const UNIT: &str = "pai-cmedia-speaker.service";
    /// The drop-in. Named to sort after the factory's
    /// `zz-factory-speaker.conf`, whose `ExecStart=` would clear a pin
    /// before it: its pin runs last on every lamp, the factory's too, and
    /// at the card's top it never makes a lamp quieter.
    pub const DROPIN: &str =
        "/etc/systemd/system/pai-cmedia-speaker.service.d/zzz-loudness-boost.conf";
    /// The hardware level while boosted: the card's top, 100 % (0 dB),
    /// against the image's step 9 (-28 dB) and the factory's 75 % (-9 dB):
    /// most lamps already carry the factory's, so anything less raises
    /// nothing there. To be heard on a lamp before it is a default.
    pub const LEVEL: &str = "100%";
    /// What the drop-in holds, exactly: one more `ExecStart`, run after the
    /// image's pin and its first open of the speaker.
    pub const DROPIN_TEXT: &str = "# The owner's Loudness boost (the app's Advanced): removed when it is off.\n[Service]\nExecStart=/usr/bin/amixer -q -c device_cmedia sset Speaker 100%\n";
}

/// A round under way (#5473): when it began (its `checking`), when the step
/// `now` names began, and the build it is going to, once the round has read
/// it from the channel and found it newer (absent before, and in a round
/// that ends before it does). A later check in `checking` may still refuse
/// it, and the round's end clears it; from `fetching` on it is the build
/// being installed, and in `restoring` still the build that was tried. Times are
/// the lamp's clock in Unix milliseconds; the step's is never before the
/// round's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRound {
    pub started_at_unix_ms: u64,
    pub step_started_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<UpdateBuild>,
    /// What the round waits for before it switches (#7517), with `now`
    /// `switching`: [`UpdateRound::WAITING_QUIET`] while it waits for a
    /// quiet moment with the new build installed beside, and
    /// [`UpdateRound::WAITING_GIVE_WAY`] while an Update now round gives the
    /// voice its moment to say so. Absent once it switches, and before.
    /// An older reader passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    /// [`UpdateRound::ASKED_NOW`] for a round the owner's Update now asked
    /// for, or took over while it waited (#7517), and
    /// [`UpdateRound::ASKED_AUTO`] for one the owner's Auto update switches
    /// (#8769); absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
}

impl UpdateRound {
    /// `waiting` while the round waits for a quiet moment (#7517).
    pub const WAITING_QUIET: &str = "quiet";
    /// `waiting` while an Update now round gives way to the voice (#7517).
    pub const WAITING_GIVE_WAY: &str = "give_way";
    /// `asked` for a round of the owner's Update now (#7517).
    pub const ASKED_NOW: &str = "now";
    /// `asked` for a round the owner's Auto update switches (#8769): it
    /// gives way to the voice as Update now does, unasked.
    pub const ASKED_AUTO: &str = "auto";

    /// Whether this round is one the owner's Update now asked for.
    pub fn asked_now(&self) -> bool {
        self.asked.as_deref() == Some(Self::ASKED_NOW)
    }

    /// Whether this round is one the owner's Auto update switches (#8769).
    pub fn asked_auto(&self) -> bool {
        self.asked.as_deref() == Some(Self::ASKED_AUTO)
    }

    /// Whether this round is giving way to the voice before its switch.
    pub fn giving_way(&self) -> bool {
        self.waiting.as_deref() == Some(Self::WAITING_GIVE_WAY)
    }
}

/// Where Harness's install on the lamp is (#5197), as lamp-update's
/// records keep it, in the app's snapshot form: `install` one of
/// [`HarnessInstall::INSTALL`], `error` (with `failed` only) one of
/// [`HarnessInstall::ERRORS`], `message` the plain words the app shows as
/// they are, fixed by `install` and `error` ([`HarnessInstall::message_for`]),
/// never free text. `revision` goes up by one at each change of this
/// object and never on a read. `version` is `harness version`'s `a.b.c`,
/// with `installed` only; `pinned` says whether the install went through
/// the pinned manifest. `from_version` (#5957) is the older Harness a
/// newer pin is moving the lamp from: with `installing` while it moves
/// (its message then says Harness is being updated), and with `failed` and
/// `upgrade` when the move failed and that version was put back. Absent
/// otherwise, and in a record written before it, which reads as before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessInstall {
    pub install: String,
    pub revision: u64,
    pub at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_version: Option<String>,
    pub message: String,
}

impl HarnessInstall {
    /// Missing and not yet tried (the lamp's network not reached yet);
    /// being put there; there; the last try failed.
    pub const INSTALL: [&str; 4] = ["absent", "installing", "installed", "failed"];
    /// Why the last try failed: the pin set wrongly, the pinned manifest
    /// not fetched, its sha256 not the pinned one, past its bound,
    /// Harness's installer failed or left no `harness`, no `lampos` user,
    /// the one-shot unit not started, the pinned files not handed to the
    /// installer (no listener on 127.0.0.1, or no file for its script),
    /// a pinned install's `harness version` not the pinned one, a move to
    /// a newer pinned Harness that failed, the older one put back (#5957).
    pub const ERRORS: [&str; 10] = [
        "pin_unreadable",
        "pin_fetch",
        "pin_mismatch",
        "timeout",
        "installer",
        "no_user",
        "not_started",
        "serve",
        "version",
        "upgrade",
    ];

    /// The words the app shows for `install` and `error`, as they are.
    pub fn message_for(install: &str, error: Option<&str>) -> &'static str {
        Self::message_of(install, error, false)
    }

    /// [`Self::message_for`], and for an `installing` that moves an older
    /// Harness to a newer pin (`from_version` set, #5957) its own words.
    pub fn message_of(install: &str, error: Option<&str>, upgrading: bool) -> &'static str {
        match (install, error) {
            ("installing", _) if upgrading => "Updating Harness on the lamp.",
            ("absent", _) => "Harness will be installed once the lamp is online.",
            ("installing", _) => "Installing Harness on the lamp.",
            ("installed", _) => "Harness is installed. Sign in to hand tasks over.",
            (_, Some("pin_mismatch")) => {
                "Harness's download didn't match what this lamp expects, so it wasn't installed."
            }
            (_, Some("pin_fetch" | "installer")) => {
                "Harness couldn't be downloaded. Check the lamp's internet and try again."
            }
            (_, Some("timeout")) => "Installing Harness took too long. Try again.",
            (_, Some("version")) => {
                "Harness was installed, but not at the version this lamp expects."
            }
            (_, Some("upgrade")) => {
                "Harness couldn't be updated, so the lamp keeps the version it had."
            }
            _ => "Harness couldn't be installed on the lamp. Try again.",
        }
    }

    /// A new one, its message as [`Self::message_for`] has it, at revision 0.
    pub fn new(install: &str, error: Option<&str>, at_unix_ms: u64) -> Self {
        Self {
            install: install.to_owned(),
            revision: 0,
            at_unix_ms,
            version: None,
            pinned: None,
            error: error.map(str::to_owned),
            from_version: None,
            message: Self::message_for(install, error).to_owned(),
        }
    }

    /// `installing`, moving the Harness at `from_version` to a newer pin
    /// (#5957), pinned, at revision 0.
    pub fn upgrading(from_version: &str, at_unix_ms: u64) -> Self {
        Self {
            pinned: Some(true),
            from_version: Some(from_version.to_owned()),
            message: Self::message_of("installing", None, true).to_owned(),
            ..Self::new("installing", None, at_unix_ms)
        }
    }

    /// `failed` with `upgrade`: the move from `from_version` failed, and
    /// that version was put back (#5957), pinned, at revision 0.
    pub fn upgrade_failed(from_version: &str, at_unix_ms: u64) -> Self {
        Self {
            pinned: Some(true),
            from_version: Some(from_version.to_owned()),
            ..Self::new("failed", Some("upgrade"), at_unix_ms)
        }
    }

    /// Whether every field is one lamp-update could have said: a known
    /// `install`, an `error` only with `failed` (and always with it) and
    /// from the list, the message for them, a version only with
    /// `installed` and only digits and dots, a `from_version` only with
    /// `installing` or a `failed` `upgrade` (#5957), digits and dots too.
    pub fn check(&self) -> bool {
        let plain = |version: &str| {
            !version.is_empty()
                && version.len() <= 32
                && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        };
        Self::INSTALL.contains(&self.install.as_str())
            && match &self.error {
                None => self.install != "failed",
                Some(error) => self.install == "failed" && Self::ERRORS.contains(&error.as_str()),
            }
            && self.message
                == Self::message_of(
                    &self.install,
                    self.error.as_deref(),
                    self.from_version.is_some(),
                )
            && match &self.version {
                None => true,
                Some(version) => self.install == "installed" && plain(version),
            }
            && match &self.from_version {
                None => true,
                Some(version) => {
                    (self.install == "installing" || self.error.as_deref() == Some("upgrade"))
                        && plain(version)
                }
            }
    }
}

/// A build, by its sequence on the channel and its commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateBuild {
    pub sequence: u64,
    pub commit: String,
}

/// Only these fixed decision codes may cross the update boundary. The local
/// explanation can include file names, skill names and journal output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCause {
    SkillIncompatible,
    PartUnwell,
    CutShort,
    SelfUnconfirmed,
    #[default]
    #[serde(other)]
    Other,
}

impl UpdateCause {
    pub fn name(self) -> &'static str {
        match self {
            Self::SkillIncompatible => "skill_incompatible",
            Self::PartUnwell => "part_unwell",
            Self::CutShort => "cut_short",
            Self::SelfUnconfirmed => "self_unconfirmed",
            Self::Other => "other",
        }
    }
}

/// One round's end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateResult {
    /// Why the attempt stopped, independent of the phase in `reason`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<UpdateCause>,
    pub outcome: String,
    pub sequence: Option<u64>,
    pub at_unix_ms: u64,
    /// For a round that refused, failed, rolled back, was unreachable or
    /// found no quiet moment, a fixed name for where it stopped, one of
    /// [`UpdateResult::REASONS`]: never the reason's text, which may carry
    /// paths. None for a round that switched or had nothing to do, for one
    /// that ended before its first phase, and for legacy records without a phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When the round began, its `checking`, in Unix milliseconds. None for
    /// one that ended before its first phase (its lock taken), and for one
    /// read back from the records at start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_unix_ms: Option<u64>,
}

impl UpdateResult {
    /// The phase of [`UpdateStatus::NOW`] the round was in when it ended,
    /// or `models` for a build whose models differ from the lamp's while
    /// the updater is not switched to apply models (`LAMP_UPDATE_MODELS`).
    pub const REASONS: [&str; 6] = [
        "checking",
        "fetching",
        "switching",
        "watching",
        "restoring",
        "models",
    ];
}

impl UpdateStatus {
    pub const TYPE: &str = "pai_msgs/UpdateStatus";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "update/status";
    /// Between rounds; reading the channel; fetching and checking the new
    /// build's files beside the old; waiting for a quiet moment and
    /// restarting the parts; watching them for a minute after; putting the
    /// previous build back and watching it (a rollback).
    pub const NOW: [&str; 6] = [
        "idle",
        "checking",
        "fetching",
        "switching",
        "watching",
        "restoring",
    ];
    /// Said again at least this often while lamp-update runs.
    pub const EVERY: Duration = Duration::from_secs(60);
    /// A value older than this is stale: lamp-update stopped saying it (it
    /// died mid-round, or stopped), and its `now` is not to be believed.
    pub const LASTING: Duration = Duration::from_secs(180);

    /// Said at each phase and kept, and said again every [`Self::EVERY`]:
    /// a reader that comes late reads where the round is, and one that
    /// finds it older than [`Self::LASTING`] knows it is stale.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTING)
    }
}

/// The app's Check for update (`update/check`, #4153): pai-cloud asks
/// `lamp-update serve` for its next round now instead of after its wait.
/// It carries nothing: the round keeps its own rules (the same lock, a
/// quiet moment before any switch, `--apply` as set). Said once for each
/// ask pai-cloud takes; `serve` reads it only between rounds, drops one
/// that came while a round ran, and takes at most one a minute. An older
/// lamp-update never subscribes, so it never hears one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheck {
    /// The owner's retry of a refused build (#6266, `update.check` with `retry`
    /// set to its sequence): lamp-update drops that refusal, if it is one,
    /// before the round. Absent for a plain check; an older lamp-update that
    /// does not know it reads a plain check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<u64>,
    /// The owner's Update now (#7517, `update.now`): the round switches
    /// without waiting for a quiet moment. lamp-update takes it as now only
    /// with pai-cloud's own mark beside it ([`UPDATE_NOW_FILE`], at most
    /// [`UpdateCheck::NOW_WITHIN`] old); any other is a plain check. Absent
    /// for a plain check; an older lamp-update reads a plain check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<bool>,
}

/// pai-cloud's mark of the owner's Update now (#7517): `{"at_unix_ms": <ms>}`,
/// written in pai-cloud's own state folder (0700, which no other part may
/// write) just before it says `update/check` with `now`. lamp-update takes a
/// `now` check only while this is at most [`UpdateCheck::NOW_WITHIN`] old,
/// since the bus has no list of who may say a topic.
pub const UPDATE_NOW_FILE: &str = "/var/lib/pai-cloud/update-now";

impl UpdateCheck {
    pub const TYPE: &str = "pai_msgs/UpdateCheck";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "update/check";
    /// The least time between two checks that start a round, on either
    /// side: pai-cloud refuses an ask sooner, and `serve` drops one.
    pub const AGAIN_AFTER: Duration = Duration::from_secs(60);
    /// How old pai-cloud's mark ([`UPDATE_NOW_FILE`]) may be for a `now`
    /// check to count as the owner's Update now (#7517).
    pub const NOW_WITHIN: Duration = Duration::from_secs(5);

    /// A stream with no period: nothing is kept, so a lamp-update that
    /// starts later never takes an old ask for a new one.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// Whether a hand is pushing the lamp now (`body/hand`), as the body feels
/// it: a head or base joint that met resistance and is held where it gave
/// way, for as long as it is held. `since_us` is the body's own clock
/// (microseconds since it started) when the push began, 0 when not pushed.
/// Said each time it changes and at least every 100 ms while the body runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand {
    pub pushed: bool,
    pub since_us: u64,
}

impl Hand {
    pub const TYPE: &str = "pai_msgs/Hand";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "body/hand";

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// What became of a gesture (`body/gesture`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureState {
    /// The body began playing it.
    Began,
    /// It ended: played out, or let go as it played.
    Over,
    /// Asked of the body and dropped before it began (paused, held by a
    /// hand, busy, another playing, ...), or ended for a higher ask before
    /// it played out: no `over` follows.
    Dropped,
}

/// A gesture of the body's began, ended or was dropped (`body/gesture`),
/// said where pai-body's journal says `gesture NAME`, `gesture over` and
/// `gesture NAME dropped: ...`. Read-only: nothing on the bus asks for a
/// gesture here. `name` is the clip's (`nod`, `dance_groove`, the body's
/// own `idle` and its shifts).
///
/// Under `pai-body --arbitration on`, a gesture dropped or ended also says
/// whose it was, why, and who holds the body, so the asker that lost is
/// told (#940); each is left out when not known, and with the switch off
/// the message is as before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyGesture {
    pub name: String,
    pub state: GestureState,
    /// Who asked for it, as its datagram's `source` said (`skill:dance`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Why it was dropped or ended, as pai-body's journal says it
    /// (`dropped: busy, skill`, `ended: by conversation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Who holds the body instead, when an asker that named itself does: a
    /// skill or the conversation, never a hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// For a move refused as it was read, its datagram's mark
    /// (`pai_body::moves::mark`), so its sender knows which send it was
    /// (#8999).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
}

impl BodyGesture {
    pub const TYPE: &str = "pai_msgs/BodyGesture";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "body/gesture";

    /// Each one is news once.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// Why the voice switched its microphones off (#711). None is the mute as it
/// always was: the restart guard's, or an older build's hold; a short press, a tap or a replug clears it (#9036).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuteReason {
    /// A hand kept three seconds on the head put the lamp to sleep; a tap on
    /// the head wakes it, as the usual unmute does.
    Sleep,
}

/// Who or what muted the voice, for the app to tell them apart (`mic.get`'s
/// `muted_by`, #4332): a mute the restart guard put on after a fault is not
/// one the person chose. Carried beside [`MuteReason`], not in it: a reason
/// an older reader of `voice/mute` does not know would fail its parse, and a
/// field it does not know is skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutedBy {
    /// A hold (the head's, the button's or the base's, #9036) or a spoken
    /// "go to sleep" put the lamp to sleep ([`MuteReason::Sleep`]).
    Sleep,
    /// A mute with no reason that is not the restart guard's: an older
    /// build's hold of the button or the base, kept in its record. Since
    /// #9036 no hold mutes; a press, a tap or a replug clears it.
    Button,
    /// The restart guard, after a fault (#960): not the person's choice.
    RestartGuard,
    /// A mute record the voice could not trust, read as muted: one written
    /// by a newer build (#1505) or a write a cut left unfinished (#4378).
    Unreadable,
}

/// The voice's software mute (`voice/mute`, #711): whether its microphones
/// are switched off, and why. With `PAI_HEAD_TOUCH=on` and
/// `--controls-mute`, the voice says it when it changes and every second, in
/// a conversation and in the wait while muted. Expression shows sleep from
/// it. The physical slide is not in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMute {
    pub muted: bool,
    /// Only while muted; absent is the mute's present meaning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<MuteReason>,
    /// Only while muted: who or what muted it (#4332). Absent from a voice
    /// before it; a reader that does not know the field skips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted_by: Option<MutedBy>,
    /// Only while muted: a paired computer holds a mute through
    /// pai-control (`listen.set false`, `docs/control.md`), alone or under
    /// the person's. Its own field, not a [`MutedBy`]: `MutedBy` is closed,
    /// so a value an older reader does not know would fail its parse of the
    /// whole message, and a field it does not know is skipped. With only a
    /// computer's mute, `muted_by` is absent: an older reader takes it as
    /// the mute as it always was. Written only when true; absent from a
    /// voice before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub control: bool,
    /// Legacy sleep status. Older voices set this while listening for the
    /// lamp's name during sleep. The current voice omits it (false).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hears_name: bool,
}

impl VoiceMute {
    pub const TYPE: &str = "pai_msgs/VoiceMute";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/mute";

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(1))
            .lasting(Duration::from_secs(3))
    }

    /// A reason belongs only to a mute.
    pub fn check(&self) -> Result<(), Invalid> {
        if !self.muted && (self.reason.is_some() || self.muted_by.is_some() || self.control) {
            return Err(Invalid("an unmuted voice has no mute reason".into()));
        }
        if self.muted_by.is_some()
            && (self.reason == Some(MuteReason::Sleep)) != (self.muted_by == Some(MutedBy::Sleep))
        {
            return Err(Invalid("a sleep's mute is muted by sleep".into()));
        }
        // Hearing its name is a sleep's alone (migrate-P2): never a lamp
        // listening as usual, a person's mute or the restart guard's.
        if self.hears_name && !self.asleep() {
            return Err(Invalid("only a sleeping lamp hears its name alone".into()));
        }
        Ok(())
    }

    /// Muted because the lamp was put to sleep.
    pub fn asleep(&self) -> bool {
        self.muted && self.reason == Some(MuteReason::Sleep)
    }
}

/// What the people at the lamp asked it about speaking up, as typed facts
/// for the policy (`memory/rules`, `docs/memory-days.md`, "Rules"). The
/// voice says it when a session opens for someone and when one of their
/// rules is kept or forgotten; it is kept until the next. Only booleans
/// and a count: never the words of a rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    /// Whose rules, beside the room's: the memory's person id (`p-` and
    /// 16 hex digits) of the known person at the lamp, or `everyone` when
    /// nobody was known.
    pub person: String,
    /// Asked never to speak first, unprompted.
    pub quiet: bool,
    /// Asked not to speak first, unprompted, in the mornings (before noon,
    /// the lamp's local time).
    pub quiet_mornings: bool,
    /// How many rules, of every kind, the room's and theirs.
    pub rules: u32,
    /// The greeting on arrival (#883), from rules about it. Absent from a
    /// message of before #813's typed rules: nothing held.
    #[serde(default)]
    pub hello: Unprompted,
    /// News the lamp brings unasked: progress and results of work (#765).
    #[serde(default)]
    pub news: Unprompted,
    /// Asked to keep the light on (#1677): the light does not go out when
    /// nobody is there. The room's, whoever asked. Absent from an older
    /// voice's message: not asked. Written only when true, so a message
    /// that holds nothing about the light is as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_light_on: bool,
}

/// When the lamp was asked not to say one kind of thing unprompted, every
/// such rule merged, the strictest winning. `quiet` and `quiet_mornings`
/// are not copied in: they stand for both kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unprompted {
    /// Not at all.
    pub never: bool,
    /// Not before this minute of the day, local time (540 = 09:00).
    pub not_before_minute: Option<u16>,
    /// Not from this minute of the day on, local time (1320 = 22:00).
    pub not_from_minute: Option<u16>,
    /// Not while the person is talking: on a call, or with someone.
    pub not_while_talking: bool,
}

impl Rules {
    pub const TYPE: &str = "pai_msgs/Rules";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "memory/rules";

    /// Said when it changes and kept until the next, like the pause.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
}

/// The bridge and the body agree on both latest-target headers even when
/// the first publisher is a developer client.
pub mod body_command {
    use super::{Declaration, Kind};
    use std::time::Duration;

    pub const MAX_AGE_MS: u64 = 250;
    pub const GAZE_TOPIC: &str = "body/gaze_command";
    pub const MOOD_TOPIC: &str = "body/mood_command";
    pub const GAZE_TYPE: &str = "pai_msgs/BodyGazeCommand";
    pub const MOOD_TYPE: &str = "pai_msgs/BodyMoodCommand";

    pub fn gaze() -> Declaration {
        Declaration::new(GAZE_TYPE, 1, Kind::Latest).lasting(Duration::from_millis(MAX_AGE_MS))
    }

    pub fn mood() -> Declaration {
        Declaration::new(MOOD_TYPE, 1, Kind::Latest).lasting(Duration::from_millis(MAX_AGE_MS))
    }
}

/// The body's topics beside the first ones.
pub fn body_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (Hand::TOPIC, Hand::declaration()),
        (BodyGesture::TOPIC, BodyGesture::declaration()),
        (body_command::GAZE_TOPIC, body_command::gaze()),
        (body_command::MOOD_TOPIC, body_command::mood()),
        (StandAsked::TOPIC, StandAsked::declaration()),
        (BodyLimits::TOPIC, BodyLimits::declaration()),
    ]
}

/// The voice's mute and its reason (#711), beside the first topics.
pub fn mute_topics() -> Vec<(&'static str, Declaration)> {
    vec![(VoiceMute::TOPIC, VoiceMute::declaration())]
}

/// One thing the policy decided (`policy/decisions`): what the question
/// was about, what was chosen, how likely the policy held it to be right,
/// and what each judgement behind it was.
///
/// The policy is the one part that chooses what the lamp does. It asks a
/// decision model questions that are answered with probabilities, combines
/// the answers, and says here what it chose (`docs/policy.md`). What was
/// heard is not in this message: it says what was decided, not about what
/// words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    /// Which decision this is, by name: `attention` is "is this said to
    /// the lamp?", `progress` "say this progress now?", `hello` "say hello
    /// now?".
    pub about: String,
    /// What was chosen, by the decision's own names: for `attention`,
    /// `answer`, `look_up` or `stay_quiet`; for `progress` and `hello`,
    /// `say_now` or `wait`.
    pub choice: String,
    /// How likely the policy holds it that the lamp should act, from 0 to
    /// 1: what the choice was made from.
    pub probability: f32,
    /// What the decision model answered to each question, by the
    /// question's name: the probability of yes, from 0 to 1. Empty when no
    /// model answered and a rule decided.
    pub answers: BTreeMap<String, f32>,
    /// Who decided: the decision model's name as its service reported it,
    /// or `rule` when no model answered.
    pub by: String,
    /// How long the asking took, in milliseconds, whether it was answered
    /// or not.
    pub took_ms: u32,
    /// True while nothing acts on the decision: it is made and written
    /// down so that it can be compared with what the lamp did.
    pub shadow: bool,
    /// The number of the request this is about, if it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<u64>,
    /// The work this is about, for `progress` ("say this progress now?"):
    /// `<store>:<task>:<change>@<run>`, the tasks part's store, the task's
    /// number in it, the count of changes of its progress line that was
    /// judged, and the run of the tasks part that counted it
    /// (`tasks/status`): counts begin again at each run. Not there for any
    /// other decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The arrival this is about, for `hello` ("say hello now?"): the
    /// number `voice/arrival` gave it (`VoiceArrival::arrival`). Not there
    /// for any other decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<u64>,
    /// The skill's ask this answers (#939): the number `skills/ask` gave it
    /// (`SkillAsk::ask`). Not there for any other decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<u64>,
    /// The add-on's say this answers (#2530 part 2): the number
    /// `addon/ask` gave it (`AddonAsk::proposal`), with `about` `addon`.
    /// Not there for any other decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<u64>,
}

impl Decision {
    pub const TYPE: &str = "pai_msgs/Decision";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "policy/decisions";

    /// A stream: a decision is over when it has been made. With each thing
    /// decided: no period is promised, so its publisher says that it is
    /// alive between decisions.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// The probability and every answer are probabilities, and the work
    /// named is `<store>:<task>:<change>@<run>`.
    pub fn check(&self) -> Result<(), Invalid> {
        let unit = |value: f32| (0.0..=1.0).contains(&value);
        if !unit(self.probability) {
            return invalid(format!(
                "a decision's probability is {}: from 0 to 1",
                self.probability
            ));
        }
        if let Some(task) = &self.task {
            let parts: Vec<&str> = task.split(':').collect();
            let number = |part: &str| {
                !part.is_empty() && part.len() <= 20 && part.bytes().all(|b| b.is_ascii_digit())
            };
            let store = |part: &str| {
                part.len() == 32
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            };
            let change_of_run = parts
                .get(2)
                .and_then(|part| part.split_once('@'))
                .is_some_and(|(change, run)| number(change) && number(run));
            if parts.len() != 3 || !store(parts[0]) || !number(parts[1]) || !change_of_run {
                return invalid(
                    "a decision's task is <32 hexadecimal characters>:<task>:<change>@<run>".into(),
                );
            }
        }
        match self.answers.iter().find(|(_, answer)| !unit(**answer)) {
            Some((question, answer)) => {
                invalid(format!("the answer to {question} is {answer}: from 0 to 1"))
            }
            None => Ok(()),
        }
    }
}

/// Every topic that has a type here, with its declaration, by name: what
/// `docs/bus.md` lists under "The first topics", and the topics added
/// since, which are in the table of `docs/msgs.md`.
pub fn first_topics() -> Vec<(&'static str, Declaration)> {
    let mut topics = vec![
        (ImageRef::TOPIC, ImageRef::declaration()),
        (JointState::TOPIC, JointState::declaration()),
        (Faces::TOPIC, Faces::declaration()),
        (VoiceState::TOPIC, VoiceState::declaration()),
        (VoiceLink::TOPIC, VoiceLink::declaration()),
        (RoomState::TOPIC, RoomState::declaration()),
        (Diagnostic::TOPIC, Diagnostic::declaration()),
        (Health::TOPIC, Health::declaration()),
        (BoardState::TOPIC, BoardState::declaration()),
        (NameHeard::TOPIC, NameHeard::declaration()),
        (Decision::TOPIC, Decision::declaration()),
    ];
    topics.extend(Audio::TOPICS.map(|topic| (topic, Audio::declaration())));
    topics.extend(Speech::TOPICS.map(|topic| (topic, Speech::declaration())));
    topics.extend(Light::TOPICS.map(|topic| (topic, Light::declaration())));
    topics.sort_by_key(|(topic, _)| *topic);
    topics
}

/// How `topic` is declared, if it is one of the first topics.
/// The keeper's topic, separate from the original seventeen.
pub fn keeper_topics() -> Vec<(&'static str, Declaration)> {
    vec![(Pause::TOPIC, Pause::declaration())]
}

/// The memory's typed rules (#813), separate from the original seventeen.
pub fn memory_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (Rules::TOPIC, Rules::declaration()),
        (MemoryForgot::TOPIC, MemoryForgot::declaration()),
        (ServiceCall::MEMORY_FORGET, ServiceCall::declaration()),
    ]
}

/// The first sign of each hearing of the lamp's name (`name/rising`, #782),
/// separate from the original seventeen, where its final word is.
pub fn name_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (NameHeard::RISING_TOPIC, NameHeard::declaration()),
        (NameHeard::NEAR_TOPIC, NameHeard::declaration()),
    ]
}

/// A stop word heard (`stop/heard`, #828), separate from the original
/// seventeen.
pub fn stop_topics() -> Vec<(&'static str, Declaration)> {
    vec![(StopHeard::TOPIC, StopHeard::declaration())]
}

/// Legacy sleep audio declaration retained for clients.
pub fn sleep_audio_topics() -> Vec<(&'static str, Declaration)> {
    vec![(Audio::SLEEP_TOPIC, Audio::declaration())]
}

/// Sound a computer plays through the lamp's speaker (`speaker/audio`),
/// separate from the original seventeen: pai-control publishes it and the
/// voice reads it only while it holds that computer's open stream.
pub fn speaker_audio_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (Audio::SPEAKER_TOPIC, Audio::speaker_declaration()),
        (Audio::PLAY_TOPIC, Audio::speaker_declaration()),
    ]
}

/// Semantic room sound is separate from the original topics and level/onset.
pub fn sound_class_topics() -> Vec<(&'static str, Declaration)> {
    vec![(SoundClasses::TOPIC, SoundClasses::declaration())]
}

pub fn declaration_of(topic: &str) -> Option<Declaration> {
    first_topics()
        .into_iter()
        .chain(expression_topics())
        .chain(output_caps_topics())
        .chain(controls_topics())
        .chain(touch_topics())
        .chain(schedule_topics())
        .chain(keeper_topics())
        .chain(shutdown_topics())
        .chain(body_topics())
        .chain(arbitration_topics())
        .chain(name_topics())
        .chain(stop_topics())
        .chain(sleep_audio_topics())
        .chain(speaker_audio_topics())
        .chain(mute_topics())
        .chain(tasks_topics())
        .chain(brain_mirror_topics())
        .chain(logging_topics())
        .chain(action_done_topics())
        .chain(memory_topics())
        .chain(skills_topics())
        .chain(onboarding_topics())
        .chain(online_topics())
        .chain(arrival_topics())
        .chain(doctor::turn_record_topics())
        .chain(turn_topics())
        .chain(hand_topics())
        .chain(tone_topics())
        .chain(line_topics())
        .chain(skill_ask_topics())
        .chain(goals_topics())
        .chain(addon_topics())
        .chain(privacy_topics())
        .chain(sound_class_topics())
        .chain(body_sound_topics())
        .chain(lamp_did_topics())
        .chain(app_trigger_topics())
        .chain(app_tool_topics())
        .chain(app_fact::app_fact_topics())
        .chain(app_help_topics())
        .chain(app_installed_topics())
        .chain(chat_topics())
        .chain(presence_topics())
        .chain(heat_topics())
        .chain(reports_topics())
        .chain(account_topics())
        .chain(peek_monitor_topics())
        .chain(eyes_near_topics())
        .chain(eyes_light_topics())
        .chain(bodies_topics())
        .chain(energy_topics())
        .chain(familiar_topics())
        .chain(activity_topics())
        .chain(seems_topics())
        .chain(doing_topics())
        .chain(doing_now_topics())
        .chain(devices_topics())
        .chain(attachments_topics())
        .chain(speaker_state_topics())
        .chain(world_topics())
        .find_map(|(name, declaration)| (name == topic).then_some(declaration))
}

/// Optional operational logs; the original first-topic inventory stays intact.
pub fn logging_topics() -> Vec<(&'static str, Declaration)> {
    vec![(Log::TOPIC, Log::declaration())]
}

#[cfg(test)]
mod tests {
    #[test]
    fn reset_clears_the_same_auto_update_choice_on_either_side_of_rollback() {
        let plan: serde_json::Value =
            serde_json::from_str(include_str!("../../setup/fixtures/reset-plan-product.json"))
                .unwrap();
        assert_eq!(super::AUTO_UPDATE_OFF, "/etc/lampOS/setup/auto-update-off");
        let wipe = plan["wipe"].as_array().unwrap();
        assert!(wipe.iter().any(|path| path == super::AUTO_UPDATE_OFF));
        assert!(
            !wipe
                .iter()
                .any(|path| path == "/etc/pai/setup/auto-update-off")
        );
    }

    /// The boost's drop-in adds one pin at its level, after the image's,
    /// and sorts after the factory's drop-in, so its pin runs last.
    #[test]
    fn the_loudness_boost_adds_one_pin_at_its_level_before_the_factorys() {
        use super::speaker_boost::{DROPIN, DROPIN_TEXT, LEVEL, UNIT};
        let pins: Vec<&str> = DROPIN_TEXT
            .lines()
            .filter(|line| line.starts_with("ExecStart"))
            .collect();
        assert_eq!(
            pins,
            [
                format!("ExecStart=/usr/bin/amixer -q -c device_cmedia sset Speaker {LEVEL}")
                    .as_str()
            ]
        );
        assert!(DROPIN.starts_with(&format!("/etc/systemd/system/{UNIT}.d/")));
        let name = DROPIN.rsplit('/').next().unwrap();
        assert!(name > "zz-factory-speaker.conf");
    }

    #[test]
    fn what_stays_on_the_lamp_is_the_body_sounds_what_the_lamp_did_and_the_face_and_activity_reads()
    {
        assert_eq!(
            super::STAYS_ON_THE_LAMP,
            [
                super::BodySound::TOPIC,
                super::LampDid::TOPIC,
                super::HumanSeems::TOPIC,
                super::HumanDoingNow::TOPIC
            ]
        );
        assert_eq!(super::HumanSeems::TOPIC, "humans/seems");
        assert_eq!(super::HumanDoingNow::TOPIC, "humans/doing_now");
    }

    /// What Mood felt never leaves the lamp, though the rest of its state
    /// does (#1671): `felt` is taken out, every other field kept; a state
    /// with no feeling, and every other topic, leave byte for byte; a state
    /// that isn't a JSON object leaves as `{}`.
    #[test]
    fn what_mood_felt_stays_on_the_lamp_and_the_rest_of_its_state_leaves() {
        assert_eq!(super::FIELDS_STAY_ON_THE_LAMP, [("mood/state", "felt")]);
        let felt = br#"{"energy":0.4,"felt":{"kind":"low","until_us":9},"warmth":0.6}"#;
        let left: Value =
            serde_json::from_slice(&super::leaving_the_lamp("mood/state", felt)).unwrap();
        assert_eq!(left, json!({"energy": 0.4, "warmth": 0.6}));
        let plain = br#"{"warmth":0.6,  "energy":0.4}"#;
        assert_eq!(&*super::leaving_the_lamp("mood/state", plain), plain);
        assert_eq!(&*super::leaving_the_lamp("ears/level", felt), felt);
        for odd in [&b"not json"[..], b"[1,2]", br#""felt""#] {
            assert_eq!(&*super::leaving_the_lamp("mood/state", odd), b"{}");
        }
    }

    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    /// #7771: a turn id is `<epoch>.<scope>:<id>`, and only such an id
    /// gives its scope.
    #[test]
    fn a_history_turn_id_carries_the_epoch_scope_and_id() {
        let turn = history_turn_id("0a1b2c3d", "p-0123456789abcdef", 12);
        assert_eq!(turn, "0a1b2c3d.p-0123456789abcdef:12");
        assert_eq!(history_turn_scope(&turn), Some("p-0123456789abcdef"));
        assert_eq!(
            history_turn_scope(&history_turn_id("ffffffff", "everyone", 7)),
            Some("everyone")
        );
        for bad in [
            "everyone:7",
            "0A1B2C3D.everyone:7",
            "0a1b2c.everyone:7",
            "0a1b2c3d.:7",
            "0a1b2c3d.everyone:x",
        ] {
            assert_eq!(history_turn_scope(bad), None, "{bad}");
        }
    }

    /// `value` is written as exactly `text`, reads back as itself, and
    /// reads the same with a field no version yet knows beside the others.
    fn round_trip<T>(value: &T, text: &str)
    where
        T: Serialize + DeserializeOwned + PartialEq + fmt::Debug,
    {
        assert_eq!(serde_json::to_string(value).unwrap(), text);
        assert_eq!(&serde_json::from_str::<T>(text).unwrap(), value);
        let mut later: Value = serde_json::from_str(text).unwrap();
        later["added_later"] = json!({"by": "a newer publisher", "n": [1, 2]});
        assert_eq!(&serde_json::from_value::<T>(later).unwrap(), value);
    }

    /// `text` with one field taken out is not a `T`.
    fn needs<T: DeserializeOwned>(text: &str, field: &str) {
        let mut without: Value = serde_json::from_str(text).unwrap();
        assert!(without.as_object_mut().unwrap().remove(field).is_some());
        let error = serde_json::from_value::<T>(without).err().expect("refused");
        assert!(error.to_string().contains(field), "{error}");
    }

    #[test]
    fn audio_is_a_header_line_and_then_the_samples_as_they_are() {
        let audio = Audio {
            sample_rate: 16_000,
            channels: 1,
            sample_format: Audio::S16LE.into(),
            sequence: 412,
        };
        let text = "{\"sample_rate\":16000,\"channels\":1,\"sample_format\":\"S16LE\",\
                    \"sequence\":412}";
        round_trip(&audio, text);
        needs::<Audio>(text, "sequence");
        // Twenty milliseconds of sound, every byte value in it, line ends
        // and zeros too.
        let samples: Vec<u8> = (0..640u32).map(|index| (index * 7) as u8).collect();
        let payload = audio.block(&samples).unwrap();
        assert!(payload.starts_with(text.as_bytes()));
        assert_eq!(payload.len(), text.len() + 1 + 640);
        let (header, rest) = Audio::split(&payload).unwrap();
        assert_eq!((header, rest), (audio.clone(), &samples[..]));
        // No samples at all is a block too. No line end is not one.
        let bare = audio.block(&[]).unwrap();
        assert!(Audio::split(&bare).unwrap().1.is_empty());
        assert!(Audio::split(text.as_bytes()).is_err());
        assert!(Audio::split(b"{}\nxx").is_err());
    }

    #[test]
    fn an_image_reference_names_a_file_every_process_can_find() {
        let image = ImageRef {
            path: "/run/pai-eyes-image/camera.jpg".into(),
            width: 640,
            height: 480,
            encoding: "jpeg".into(),
            stamp: 1_791_878_400.125,
        };
        let text = "{\"path\":\"/run/pai-eyes-image/camera.jpg\",\"width\":640,\"height\":480,\
                    \"encoding\":\"jpeg\",\"stamp\":1791878400.125}";
        round_trip(&image, text);
        needs::<ImageRef>(text, "stamp");
        assert_eq!(image.check(), Ok(()));
        let relative = ImageRef {
            path: "camera.jpg".into(),
            ..image.clone()
        };
        assert!(relative.check().unwrap_err().0.contains("not absolute"));
        let empty = ImageRef { width: 0, ..image };
        assert!(empty.check().unwrap_err().0.contains("no pixels"));
    }

    #[test]
    fn a_joint_state_has_ros_lists_and_what_was_commanded() {
        let joints = JointState {
            name: vec!["yaw".into(), "pitch".into()],
            position: vec![0.125, -0.5],
            velocity: vec![0.0, 0.25],
            effort: vec![],
            commanded: vec![0.15, -0.5],
        };
        let text = "{\"name\":[\"yaw\",\"pitch\"],\"position\":[0.125,-0.5],\
                    \"velocity\":[0.0,0.25],\"effort\":[],\"commanded\":[0.15,-0.5]}";
        round_trip(&joints, text);
        needs::<JointState>(text, "commanded");
        assert_eq!(joints.check(), Ok(()));
        // Each list is as long as the names, or empty.
        let short = JointState {
            velocity: vec![0.0],
            ..joints.clone()
        };
        let why = short.check().unwrap_err();
        assert!(
            why.0.contains("velocity has 1 values for 2 joints"),
            "{why}"
        );
        let none = JointState {
            name: vec![],
            position: vec![],
            velocity: vec![],
            effort: vec![],
            commanded: vec![],
        };
        assert_eq!(none.check(), Ok(()));
    }

    #[test]
    fn a_face_judged_for_speaking_says_its_state_and_score() {
        let speaking = Speaking {
            state: SpeakingState::Unknown,
            score: 0.0,
            from: None,
        };
        assert_eq!(
            serde_json::to_string(&speaking).unwrap(),
            "{\"state\":\"unknown\",\"score\":0.0}"
        );
        let meshed = Speaking {
            state: SpeakingState::Yes,
            score: 0.02,
            from: Some(SpeakingFrom::Mesh),
        };
        assert_eq!(
            serde_json::to_string(&meshed).unwrap(),
            "{\"state\":\"yes\",\"score\":0.02,\"from\":\"mesh\"}"
        );
        let read: Face = serde_json::from_str(
            "{\"id\":\"f1\",\"xmin\":0.1,\"ymin\":0.1,\"xmax\":0.2,\"ymax\":0.2,\"confidence\":0.9,\
             \"speaking\":{\"state\":\"yes\",\"score\":0.05}}",
        )
        .unwrap();
        assert_eq!(
            read.speaking,
            Some(Speaking {
                state: SpeakingState::Yes,
                score: 0.05,
                from: None,
            })
        );
    }

    #[test]
    fn faces_are_a_list_of_boxes_in_fractions_of_the_picture() {
        let seen = Face {
            speaking: None,
            id: "f7".into(),
            xmin: 0.25,
            ymin: 0.125,
            xmax: 0.5,
            ymax: 0.625,
            confidence: 0.875,
            yaw: Some(-0.25),
            facing: Some(true),
            pitch: Some(0.5),
            looking: Some(false),
            follows: None,
        };
        let unjudged = Face {
            id: "f8".into(),
            yaw: None,
            facing: None,
            pitch: None,
            looking: None,
            ..seen.clone()
        };
        let faces = Faces {
            faces: vec![seen.clone(), unjudged],
        };
        // What was not estimated is left out, not written as nothing.
        let text = "{\"faces\":[{\"id\":\"f7\",\"xmin\":0.25,\"ymin\":0.125,\"xmax\":0.5,\
                    \"ymax\":0.625,\"confidence\":0.875,\"yaw\":-0.25,\"facing\":true,\
                    \"pitch\":0.5,\"looking\":false},\
                    {\"id\":\"f8\",\"xmin\":0.25,\"ymin\":0.125,\"xmax\":0.5,\"ymax\":0.625,\
                    \"confidence\":0.875}]}";
        round_trip(&faces, text);
        round_trip(&Faces { faces: vec![] }, "{\"faces\":[]}");
        needs::<Faces>(text, "faces");
        assert_eq!(faces.check(), Ok(()));
        // A field a later version adds to one face is passed over as well.
        let later = "{\"faces\":[{\"id\":\"f7\",\"xmin\":0.25,\"ymin\":0.125,\"xmax\":0.5,\
                     \"ymax\":0.625,\"confidence\":0.875,\"age\":31}]}";
        assert_eq!(
            serde_json::from_str::<Faces>(later).unwrap().faces[0].yaw,
            None
        );
        for wrong in [
            Face {
                xmax: 1.5,
                ..seen.clone()
            },
            Face {
                xmin: 0.75,
                ..seen.clone()
            },
            Face {
                ymin: -0.1,
                ..seen.clone()
            },
            Face {
                confidence: 1.25,
                ..seen.clone()
            },
            Face {
                xmin: f32::NAN,
                ..seen.clone()
            },
        ] {
            let faces = Faces { faces: vec![wrong] };
            assert!(faces.check().unwrap_err().0.contains("face \"f7\""));
        }
    }

    /// #7442: skills see no `pitch` or `looking` without the face-expressions
    /// yes (missing, a "no" or unreadable all count as none); with it, the
    /// payload passes whole. Other topics and payloads without them pass too.
    #[test]
    fn skills_see_where_a_face_looks_only_with_the_expressions_yes() {
        let folder = std::env::temp_dir().join(format!("msgs-gaze-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let yes = consent::file_in(&folder, consent::FACE_EXPRESSIONS).unwrap();
        let gaze = br#"{"faces":[{"id":"f1","xmin":0.2,"ymin":0.2,"xmax":0.4,"ymax":0.5,"confidence":0.9,"facing":true,"pitch":0.6,"looking":false}]}"#;
        let seen = |payload: &[u8]| {
            serde_json::from_slice::<Faces>(&Faces::for_skills(Faces::TOPIC, payload, &yes, false))
                .unwrap()
                .faces
                .remove(0)
        };
        for kept in [None, Some(r#"{"face_expressions":"no"}"#), Some("not json")] {
            match kept {
                Some(text) => std::fs::write(&yes, text).unwrap(),
                None => drop(std::fs::remove_file(&yes)),
            }
            let face = seen(gaze);
            assert_eq!((face.pitch, face.looking), (None, None), "{kept:?}");
            assert_eq!(face.facing, Some(true), "{kept:?}");
        }
        std::fs::write(
            &yes,
            consent::bytes(consent::FACE_EXPRESSIONS, 1, consent::BY_VOICE),
        )
        .unwrap();
        assert!(matches!(
            Faces::for_skills(Faces::TOPIC, gaze, &yes, false),
            std::borrow::Cow::Borrowed(_)
        ));
        let face = seen(gaze);
        assert_eq!((face.pitch, face.looking), (Some(0.6), Some(false)));
        std::fs::remove_file(&yes).unwrap();
        let plain = br#"{"faces":[{"id":"f1","pitch":0.6}]}"#;
        assert_eq!(
            &*Faces::for_skills("room/activity", plain, &yes, false),
            plain
        );
        assert_eq!(
            &*Faces::for_skills(Faces::TOPIC, b"[1]", &yes, false),
            b"[1]"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// #7767: with `PAI_NOTICING_BY_DEFAULT` on, a missing face-expressions
    /// file lets skills see where a face looks; a kept no or a file that
    /// can't be read still takes both out. Off, a missing file takes them
    /// out, as before.
    #[test]
    fn skills_see_where_a_face_looks_by_default_only_with_the_switch() {
        let folder = std::env::temp_dir().join(format!("msgs-gaze-default-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let yes = consent::file_in(&folder, consent::FACE_EXPRESSIONS).unwrap();
        let gaze = br#"{"faces":[{"id":"f1","pitch":0.6,"looking":false}]}"#;
        let passes = |by_default| {
            matches!(
                Faces::for_skills(Faces::TOPIC, gaze, &yes, by_default),
                std::borrow::Cow::Borrowed(_)
            )
        };
        assert!(!passes(false), "missing, off");
        assert!(!passes(true), "missing, on, before the old nos are done");
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"{}").unwrap();
        assert!(!passes(false), "missing, off");
        assert!(passes(true), "missing, on");
        let no = consent::no_bytes(consent::FACE_EXPRESSIONS, 1, consent::BY_VOICE);
        for text in [no.as_slice(), b"not json"] {
            std::fs::write(&yes, text).unwrap();
            assert!(!passes(true), "{}", String::from_utf8_lossy(text));
            assert!(!passes(false), "{}", String::from_utf8_lossy(text));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A skill sees what Mood felt only with the face-expressions yes, as it
    /// sees where a face looks (#1671): a skill can send what it reads off
    /// the lamp, and a smile or someone low starts the feeling. Without the
    /// yes `felt` is taken out and the rest of the state kept; with it, or a
    /// state with no feeling, or another topic, the message is as it came.
    #[test]
    fn skills_see_what_mood_felt_only_with_the_expressions_yes() {
        let folder = std::env::temp_dir().join(format!("msgs-felt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let yes = consent::file_in(&folder, consent::FACE_EXPRESSIONS).unwrap();
        let felt = br#"{"energy":0.4,"felt":{"kind":"low","until_us":9},"warmth":0.6}"#;
        let seen = |by_default| {
            serde_json::from_slice::<Value>(&MoodState::for_skills(
                MoodState::TOPIC,
                felt,
                &yes,
                by_default,
            ))
            .unwrap()
        };
        assert_eq!(
            seen(false),
            json!({"energy": 0.4, "warmth": 0.6}),
            "missing"
        );
        assert_eq!(
            seen(true),
            json!({"energy": 0.4, "warmth": 0.6}),
            "missing, before the old nos"
        );
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"{}").unwrap();
        assert!(seen(true).get("felt").is_some(), "missing, on by default");
        let no = consent::no_bytes(consent::FACE_EXPRESSIONS, 1, consent::BY_VOICE);
        for text in [no.as_slice(), b"not json"] {
            std::fs::write(&yes, text).unwrap();
            assert!(
                seen(true).get("felt").is_none(),
                "{}",
                String::from_utf8_lossy(text)
            );
        }
        std::fs::write(&yes, br#"{"face_expressions":"yes"}"#).unwrap();
        assert_eq!(
            &*MoodState::for_skills(MoodState::TOPIC, felt, &yes, false),
            felt,
            "a yes: as it came"
        );
        std::fs::remove_file(&yes).unwrap();
        let plain = br#"{"energy":0.4,"warmth":0.6}"#;
        assert_eq!(
            &*MoodState::for_skills(MoodState::TOPIC, plain, &yes, false),
            plain
        );
        assert_eq!(
            &*MoodState::for_skills("room/activity", felt, &yes, false),
            felt
        );
        assert_eq!(
            &*MoodState::for_skills(MoodState::TOPIC, b"[1]", &yes, false),
            b"[1]"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn speech_is_text_that_is_finished_or_still_coming() {
        let whole = Speech {
            text: "lamp, dim a little".into(),
            finished: true,
            locale: Some("en_GB".into()),
            request: Some(7),
        };
        let text = "{\"text\":\"lamp, dim a little\",\"finished\":true,\"locale\":\"en_GB\",\
                    \"request\":7}";
        round_trip(&whole, text);
        needs::<Speech>(text, "finished");
        let coming = Speech {
            text: "lamp, d".into(),
            finished: false,
            locale: None,
            request: None,
        };
        round_trip(&coming, "{\"text\":\"lamp, d\",\"finished\":false}");
    }

    #[test]
    fn the_voice_says_which_of_four_things_it_is_doing() {
        for (state, word) in [
            (Voice::Resting, "resting"),
            (Voice::Listening, "listening"),
            (Voice::Thinking, "thinking"),
            (Voice::Speaking, "speaking"),
        ] {
            round_trip(&VoiceState { state }, &format!("{{\"state\":\"{word}\"}}"));
        }
        needs::<VoiceState>("{\"state\":\"resting\"}", "state");
        // A state this version does not know is not guessed at.
        assert!(serde_json::from_str::<VoiceState>("{\"state\":\"dreaming\"}").is_err());
        assert!(serde_json::from_str::<VoiceState>("{\"state\":\"Resting\"}").is_err());
    }

    #[test]
    fn the_link_is_ready_or_says_why_it_is_not() {
        round_trip(&VoiceLink::ready(), "{\"state\":\"ready\"}");
        for (reason, word) in [
            (LinkFault::Timeout, "timeout"),
            (LinkFault::Authentication, "authentication"),
            (LinkFault::Limited, "limited"),
            (LinkFault::Server, "server"),
            (LinkFault::Transport, "transport"),
            (LinkFault::Protocol, "protocol"),
            (LinkFault::Local, "local"),
        ] {
            let link = VoiceLink::unavailable(reason);
            round_trip(
                &link,
                &format!("{{\"state\":\"unavailable\",\"reason\":\"{word}\"}}"),
            );
            assert_eq!(link.check(), Ok(()));
        }
        assert_eq!(VoiceLink::ready().check(), Ok(()));
        let unexplained = VoiceLink {
            state: Link::Unavailable,
            reason: None,
        };
        assert!(unexplained.check().unwrap_err().0.contains("says why"));
        let both = VoiceLink {
            state: Link::Ready,
            reason: Some(LinkFault::Timeout),
        };
        assert!(both.check().unwrap_err().0.contains("no reason"));
        assert!(
            serde_json::from_str::<VoiceLink>("{\"state\":\"unavailable\",\"reason\":\"moon\"}")
                .is_err()
        );
    }

    #[test]
    fn the_room_is_unknown_quiet_or_busy() {
        for (state, word) in [
            (Room::Unknown, "unknown"),
            (Room::Quiet, "quiet"),
            (Room::Busy, "busy"),
        ] {
            round_trip(
                &RoomState {
                    state,
                    another_voice: None,
                },
                &format!("{{\"state\":\"{word}\"}}"),
            );
        }
        assert!(serde_json::from_str::<RoomState>("{\"state\":\"loud\"}").is_err());
        // The tracker's word is optional and only said when there is one.
        round_trip(
            &RoomState {
                state: Room::Quiet,
                another_voice: Some(false),
            },
            "{\"state\":\"quiet\",\"another_voice\":false}",
        );
    }

    /// #4175: a remark held, as Expression's glance reads it.
    #[test]
    fn a_remark_held_carries_its_request_alone() {
        round_trip(&VoiceRemarked { request: 7 }, "{\"request\":7}");
        assert_eq!(VoiceRemarked::declaration().kind, Kind::Event);
        assert_eq!(VoiceRemarked::TOPIC, "voice/remarked");
    }

    /// #1155: a turn's verdict, as the Policy's hello reads it.
    #[test]
    fn a_turn_is_answered_or_held_back() {
        for (verdict, word) in [
            (TurnVerdict::Answered, "answered"),
            (TurnVerdict::HeldBack, "held_back"),
        ] {
            round_trip(
                &VoiceTurn {
                    request: 7,
                    verdict,
                },
                &format!("{{\"request\":7,\"verdict\":\"{word}\"}}"),
            );
        }
        assert!(
            serde_json::from_str::<VoiceTurn>("{\"request\":7,\"verdict\":\"ignored\"}").is_err()
        );
        assert_eq!(VoiceTurn::declaration().kind, Kind::Event);
        // Its own topic, apart from the first, and known by name.
        assert_eq!(
            turn_topics()[0],
            (VoiceTurn::TOPIC, VoiceTurn::declaration())
        );
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| *topic != VoiceTurn::TOPIC)
        );
        assert_eq!(
            declaration_of(VoiceTurn::TOPIC),
            Some(VoiceTurn::declaration())
        );
    }

    /// #7267: a turn's decision, names and numbers only, on its own topic.
    #[test]
    fn a_decision_is_answered_with_tools_handed_with_a_task_or_held_back() {
        round_trip(
            &VoiceDecision::answered(7, ["weather"]),
            "{\"request\":7,\"kind\":\"answered\",\"tools\":[\"weather\"]}",
        );
        round_trip(
            &VoiceDecision::handed(8, 2, Some("devin-cloud"), HandStage::Started),
            "{\"request\":8,\"kind\":\"handed\",\"task\":2,\"engine\":\"devin_cloud\",\"stage\":\"started\"}",
        );
        round_trip(
            &VoiceDecision::held_back(9),
            "{\"request\":9,\"kind\":\"held_back\"}",
        );
        for stage in [HandStage::Prepared, HandStage::Started, HandStage::Declined] {
            VoiceDecision::handed(1, 1, Some("openclaw"), stage)
                .check()
                .unwrap();
            // A hand-over names its engine, a name only.
            assert!(VoiceDecision::handed(1, 1, None, stage).check().is_err());
            assert!(
                VoiceDecision::handed(1, 1, Some(""), stage)
                    .check()
                    .is_err()
            );
            assert!(
                VoiceDecision::handed(1, 1, Some("Open Claw"), stage)
                    .check()
                    .is_err()
            );
            assert!(
                VoiceDecision::handed(1, 1, Some(&"a".repeat(33)), stage)
                    .check()
                    .is_err()
            );
        }
        // A tool is a function's name, never words.
        assert!(VoiceDecision::answered(1, ["it is sunny"]).check().is_err());
        // At most 8 names, each cut to 40 bytes on a whole character.
        let long = format!("{}\u{e9}", "a".repeat(39));
        let names: Vec<String> = (0..10).map(|n| format!("tool_{n}")).collect();
        let capped =
            VoiceDecision::answered(1, names.iter().map(String::as_str).chain([long.as_str()]));
        assert_eq!(capped.tools.len(), DECISION_MOST_TOOLS);
        capped.check().unwrap();
        let cut = VoiceDecision::answered(1, [long.as_str()]);
        assert_eq!(cut.tools, ["a".repeat(39)]);
        let mut wrong = VoiceDecision::answered(1, ["weather"]);
        wrong.tools = vec!["x".repeat(41)];
        assert!(wrong.check().is_err());
        wrong.tools = vec!["x".into(); 9];
        assert!(wrong.check().is_err());
        let mut wrong = VoiceDecision::answered(1, ["weather"]);
        wrong.task = Some(3);
        assert!(wrong.check().is_err());
        // An error carries a short code name, never words; nothing else does.
        let failed = VoiceDecision::failed(4, "provider_error");
        round_trip(
            &failed,
            "{\"request\":4,\"kind\":\"error\",\"error\":\"provider_error\"}",
        );
        failed.check().unwrap();
        assert!(VoiceDecision::failed(4, "It broke!").check().is_err());
        let mut wrong = VoiceDecision::answered(1, ["weather"]);
        wrong.error = Some("provider_error".into());
        assert!(wrong.check().is_err());
        // Timing and the request steered: on any kind.
        let timed = VoiceDecision {
            first_reply_ms: Some(840),
            host_request: Some(3),
            ..VoiceDecision::answered(5, ["weather"])
        };
        round_trip(
            &timed,
            "{\"request\":5,\"kind\":\"answered\",\"tools\":[\"weather\"],\"first_reply_ms\":840,\"host_request\":3}",
        );
        timed.check().unwrap();
        assert_eq!(VoiceDecision::declaration().kind, Kind::Event);
        assert!(turn_topics().contains(&(VoiceDecision::TOPIC, VoiceDecision::declaration())));
        assert_eq!(
            declaration_of("voice/decision"),
            Some(VoiceDecision::declaration())
        );
    }

    /// A line the lamp says (`voice/line`, #4209): its words, who had it say
    /// them, and where they came from. The lamp's own words only: never a
    /// person's. Its own topic, known by name.
    #[test]
    fn a_line_the_lamp_says_names_who_had_it_say_them() {
        round_trip(
            &SaidLine {
                text: "Good morning.".into(),
                by: LineBy::Lamp,
                source: LineSource::Reply,
                app: None,
                request: Some(7),
                cut: false,
                scope: None,
            },
            "{\"text\":\"Good morning.\",\"by\":\"lamp\",\"source\":\"reply\",\"request\":7}",
        );
        round_trip(
            &SaidLine {
                text: "It is a long".into(),
                by: LineBy::Lamp,
                source: LineSource::Reply,
                app: None,
                request: Some(8),
                cut: true,
                scope: None,
            },
            "{\"text\":\"It is a long\",\"by\":\"lamp\",\"source\":\"reply\",\"request\":8,\"cut\":true}",
        );
        round_trip(
            &SaidLine {
                text: "Build passed.".into(),
                by: LineBy::Computer,
                source: LineSource::Exact,
                app: Some("desk-wave".into()),
                request: None,
                cut: false,
                scope: None,
            },
            "{\"text\":\"Build passed.\",\"by\":\"computer\",\"source\":\"exact\",\"app\":\"desk-wave\"}",
        );
        for (source, word) in [
            (LineSource::Reply, "reply"),
            (LineSource::Exact, "exact"),
            (LineSource::Cached, "cached"),
            (LineSource::Recording, "recording"),
        ] {
            round_trip(
                &SaidLine {
                    text: "x".into(),
                    by: LineBy::Skill,
                    source,
                    app: Some("reminder".into()),
                    request: None,
                    cut: false,
                    scope: None,
                },
                &format!(
                    "{{\"text\":\"x\",\"by\":\"skill\",\"source\":\"{word}\",\"app\":\"reminder\"}}"
                ),
            );
        }
        assert!(
            serde_json::from_str::<SaidLine>(
                "{\"text\":\"x\",\"by\":\"person\",\"source\":\"reply\"}"
            )
            .is_err(),
            "a person is never who had the lamp say a line"
        );
        assert_eq!(SaidLine::declaration().kind, Kind::Event);
        assert_eq!(line_topics(), [(SaidLine::TOPIC, SaidLine::declaration())]);
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| *topic != SaidLine::TOPIC)
        );
        assert_eq!(
            declaration_of(SaidLine::TOPIC),
            Some(SaidLine::declaration())
        );
    }

    /// A hand in view and whether one is wanted (`humans/hands/tracked`,
    /// `humans/hands/wanted`): shares from 0 to 1, its own topics, known by
    /// name; the JSON is what pai-control's `Hand::of` reads.
    #[test]
    fn a_hand_in_view_and_whether_one_is_wanted() {
        round_trip(
            &HandTrack {
                x: 0.5,
                y: 0.25,
                size: 0.125,
                open: true,
                confidence: 0.75,
            },
            "{\"x\":0.5,\"y\":0.25,\"size\":0.125,\"open\":true,\"confidence\":0.75}",
        );
        round_trip(&HandsWanted { wanted: true }, "{\"wanted\":true}");
        let hand = |x, y, size, confidence| HandTrack {
            x,
            y,
            size,
            open: false,
            confidence,
        };
        assert!(hand(0.0, 1.0, 0.5, 1.0).check().is_ok());
        for bad in [
            hand(-0.01, 0.5, 0.5, 0.5),
            hand(0.5, 1.01, 0.5, 0.5),
            hand(0.5, 0.5, f32::NAN, 0.5),
            hand(0.5, 0.5, 0.5, 2.0),
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
        assert_eq!(HandTrack::declaration().kind, Kind::Event);
        assert_eq!(HandsWanted::declaration().kind, Kind::Latest);
        assert_eq!(
            declaration_of(HandTrack::TOPIC),
            Some(HandTrack::declaration())
        );
        assert_eq!(
            declaration_of(HandsWanted::TOPIC),
            Some(HandsWanted::declaration())
        );
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| { *topic != HandTrack::TOPIC && *topic != HandsWanted::TOPIC })
        );
    }

    /// A gesture seen (`humans/gestures`): its kind and source as words,
    /// shares from 0 to 1, an event of its own topic, known by name.
    #[test]
    fn a_gesture_seen() {
        round_trip(
            &HumanGesture {
                kind: HumanGestureKind::ThumbsUp,
                x: 0.5,
                y: 0.25,
                size: 0.125,
                confidence: 0.75,
                from: HumanGestureFrom::Hand,
            },
            "{\"kind\":\"thumbs_up\",\"x\":0.5,\"y\":0.25,\"size\":0.125,\"confidence\":0.75,\"from\":\"hand\"}",
        );
        for (kind, word) in [
            (HumanGestureKind::Wave, "\"wave\""),
            (HumanGestureKind::IndexUp, "\"index_up\""),
            (HumanGestureKind::RaisedHand, "\"raised_hand\""),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), word);
        }
        assert_eq!(
            serde_json::to_string(&HumanGestureFrom::Body).unwrap(),
            "\"body\""
        );
        let gesture = |x, size| HumanGesture {
            kind: HumanGestureKind::Wave,
            x,
            y: 0.5,
            size,
            confidence: 0.5,
            from: HumanGestureFrom::Body,
        };
        assert!(gesture(1.0, 0.0).check().is_ok());
        assert!(gesture(1.01, 0.1).check().is_err());
        assert!(gesture(0.5, f32::NAN).check().is_err());
        assert_eq!(HumanGesture::declaration().kind, Kind::Event);
        assert_eq!(
            declaration_of(HumanGesture::TOPIC),
            Some(HumanGesture::declaration())
        );
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| *topic != HumanGesture::TOPIC)
        );
    }

    /// A line's tone (`voice/tone`): numbers only, the valence left out
    /// when no word said it; its own topic, known by name.
    #[test]
    fn a_lines_tone_is_its_arousal_how_sure_and_its_words_valence() {
        round_trip(
            &VoiceTone {
                request: 7,
                arousal: 0.5,
                sure: 1.0,
                valence: Some(-0.5),
            },
            "{\"request\":7,\"arousal\":0.5,\"sure\":1.0,\"valence\":-0.5}",
        );
        round_trip(
            &VoiceTone {
                request: 7,
                arousal: -0.25,
                sure: 0.5,
                valence: None,
            },
            "{\"request\":7,\"arousal\":-0.25,\"sure\":0.5}",
        );
        assert_eq!(VoiceTone::declaration().kind, Kind::Event);
        assert_eq!(
            tone_topics(),
            [(VoiceTone::TOPIC, VoiceTone::declaration())]
        );
        assert_eq!(
            declaration_of(VoiceTone::TOPIC),
            Some(VoiceTone::declaration())
        );
    }

    #[test]
    fn a_forget_names_one_of_memorys_ids_or_every_person() {
        round_trip(
            &MemoryForgot {
                person: Some("p-0123456789abcdef".into()),
            },
            "{\"person\":\"p-0123456789abcdef\"}",
        );
        round_trip(&MemoryForgot { person: None }, "{}");
        assert_eq!(MemoryForgot::declaration().kind, Kind::Event);
        assert_eq!(
            declaration_of(MemoryForgot::TOPIC),
            Some(MemoryForgot::declaration())
        );
        for person in [
            "p-0123456789abcdef",
            "p-0123456789abcdef-2",
            "r-0123456789abcdef",
            "everyone",
        ] {
            let told = MemoryForgot {
                person: Some(person.into()),
            };
            assert!(told.check().is_ok(), "{person}");
        }
        for person in ["", "P-ABC", "a name", "mai", "p-0123", &"x".repeat(33)] {
            let told = MemoryForgot {
                person: Some(person.into()),
            };
            assert!(told.check().is_err(), "{person:?}");
        }
        assert!(MemoryForgot { person: None }.check().is_ok());
    }

    #[test]
    fn a_light_is_on_or_off_in_one_of_ten_colours_at_one_of_five_levels() {
        let light = Light::new(true, "warm", 3).unwrap();
        let text = "{\"on\":true,\"colour\":\"warm\",\"level\":3}";
        round_trip(&light, text);
        needs::<Light>(text, "colour");
        assert_eq!(Light::COLOURS.len(), 10);
        assert_eq!(Light::TINTS.map(|(name, _)| name), Light::COLOURS);
        for colour in Light::COLOURS {
            for level in 1..=5 {
                assert!(Light::new(false, colour, level).is_ok(), "{colour} {level}");
            }
            assert!(Light::is_colour(colour));
        }
        for colour in ["violet", "Warm", "", "warm white", "#ffdcb4"] {
            let why = Light::new(true, colour, 3).unwrap_err();
            assert!(why.0.contains("is not a colour of the light"), "{why}");
            assert!(!Light::is_colour(colour));
        }
        for level in [0, 6, 255] {
            let why = Light::new(true, "red", level).unwrap_err();
            assert!(why.0.contains("is not from 1 to 5"), "{why}");
        }
        // Read from the bus it is whatever was sent: the check is asked for.
        let read: Light = serde_json::from_str("{\"on\":true,\"colour\":\"teal\",\"level\":9}")
            .expect("the shape of a light");
        assert!(read.check().is_err());
        assert!(
            serde_json::from_str::<Light>("{\"on\":true,\"colour\":\"red\",\"level\":300}")
                .is_err()
        );
    }

    /// #2415's P3: a part that stops on purpose says so with one more fact,
    /// `state` = `stopping`, on an `ok` report: no new field and no new
    /// level, so a reader a version behind takes it as a well report and a
    /// reader a version ahead reads an old report as not stopping.
    #[test]
    fn a_part_stopping_on_purpose_says_so_in_a_fact_an_older_reader_takes() {
        let stopping = Diagnostic::stopping("voice-keys");
        assert!(stopping.is_stopping());
        assert_eq!(stopping.level, Level::Ok);
        let text = "{\"level\":\"ok\",\"name\":\"voice-keys\",\"message\":\"stopped on purpose\",\
                    \"values\":[{\"key\":\"state\",\"value\":\"stopping\"}]}";
        round_trip(&stopping, text);
        // The old shape, and any other fact, is not a stop.
        let old: Diagnostic = serde_json::from_str(
            "{\"level\":\"ok\",\"name\":\"voice-keys\",\"message\":\"\",\
             \"values\":[{\"key\":\"uses\",\"value\":\"own\"}]}",
        )
        .unwrap();
        assert!(!old.is_stopping());
        assert!(!Diagnostic::ok("voice-keys").is_stopping());
        assert!(
            !Diagnostic::ok("voice-keys")
                .with(Diagnostic::STATE, "running")
                .is_stopping()
        );
        // A part that stops on a fault is not stopping on purpose, though
        // it says `stopping`: the body's last report, too warm.
        let fault = Diagnostic::new(Level::Error, "body", "stopped: elbow is too warm")
            .with(Diagnostic::STATE, Diagnostic::STOPPING);
        assert!(!fault.is_stopping());
        // Asked to stop is a warning and still on purpose.
        let asked = Diagnostic::new(Level::Warn, "body", "stopped, as it was asked to")
            .with(Diagnostic::STATE, Diagnostic::STOPPING);
        assert!(asked.is_stopping());
    }

    #[test]
    fn a_diagnostic_is_a_level_a_name_a_message_and_a_few_facts() {
        let report = Diagnostic {
            level: Level::Warn,
            name: "body".into(),
            message: "yaw is hot".into(),
            values: vec![KeyValue {
                key: "yaw_celsius".into(),
                value: "61".into(),
            }],
        };
        let text = "{\"level\":\"warn\",\"name\":\"body\",\"message\":\"yaw is hot\",\
                    \"values\":[{\"key\":\"yaw_celsius\",\"value\":\"61\"}]}";
        round_trip(&report, text);
        needs::<Diagnostic>(text, "message");
        for (level, word) in [
            (Level::Ok, "ok"),
            (Level::Warn, "warn"),
            (Level::Error, "error"),
            (Level::Stale, "stale"),
        ] {
            let well = Diagnostic {
                level,
                name: "voice".into(),
                message: String::new(),
                values: vec![],
            };
            round_trip(
                &well,
                &format!(
                    "{{\"level\":\"{word}\",\"name\":\"voice\",\"message\":\"\",\"values\":[]}}"
                ),
            );
        }
        // Said the short way, it is the same report.
        assert_eq!(
            Diagnostic::new(Level::Warn, "body", "yaw is hot").with("yaw_celsius", 61),
            report
        );
        assert_eq!(
            Diagnostic::ok("voice"),
            Diagnostic {
                level: Level::Ok,
                name: "voice".into(),
                message: String::new(),
                values: vec![],
            }
        );
        // The wire format requires named levels, not numeric codes.
        assert!(
            serde_json::from_str::<Diagnostic>(
                "{\"level\":1,\"name\":\"body\",\"message\":\"\",\"values\":[]}"
            )
            .is_err()
        );
    }

    #[test]
    fn the_lamps_health_is_its_parts_worst_first_and_the_worst_is_its_level() {
        let item = |name: &str, level, message: &str, age_ms| HealthItem {
            name: name.into(),
            level,
            message: message.into(),
            age_ms,
        };
        let health = Health {
            level: Level::Error,
            message: "voice: the link to the service is down".into(),
            items: vec![
                item(
                    "voice",
                    Level::Error,
                    "the link to the service is down",
                    300,
                ),
                item("body", Level::Warn, "yaw is hot", 420),
                item("eyes", Level::Stale, "", 7_300),
                item("memory", Level::Ok, "", 610),
            ],
            missing: vec!["board".into()],
            quiet_ms: 0,
        };
        let text = "{\"level\":\"error\",\"message\":\"voice: the link to the service is down\",\
                    \"items\":[{\"name\":\"voice\",\"level\":\"error\",\
                    \"message\":\"the link to the service is down\",\"age_ms\":300},\
                    {\"name\":\"body\",\"level\":\"warn\",\"message\":\"yaw is hot\",\"age_ms\":420},\
                    {\"name\":\"eyes\",\"level\":\"stale\",\"message\":\"\",\"age_ms\":7300},\
                    {\"name\":\"memory\",\"level\":\"ok\",\"message\":\"\",\"age_ms\":610}],\
                    \"missing\":[\"board\"]}";
        round_trip(&health, text);
        needs::<Health>(text, "missing");
        assert_eq!(health.check(), Ok(()));
        // The order a reader is given: ok, then quiet, then warned, then
        // wrong.
        let ranks = [Level::Ok, Level::Stale, Level::Warn, Level::Error].map(Level::rank);
        assert!(ranks.windows(2).all(|pair| pair[0] < pair[1]));
        // A level that is not the worst, and items out of order.
        let mut milder = health.clone();
        milder.level = Level::Warn;
        assert!(milder.check().unwrap_err().0.contains("worst"));
        let mut shuffled = health.clone();
        shuffled.items.swap(0, 3);
        assert!(shuffled.check().unwrap_err().0.contains("worst first"));
        // All well, and a part that never reported makes it stale.
        let mut well = Health {
            level: Level::Ok,
            message: String::new(),
            items: vec![item("voice", Level::Ok, "", 100)],
            missing: vec![],
            quiet_ms: 0,
        };
        assert_eq!(well.check(), Ok(()));
        well.missing.push("eyes".into());
        assert!(well.check().is_err());
        well.level = Level::Stale;
        assert_eq!(well.check(), Ok(()));
        let declared = Health::declaration();
        assert_eq!(declared.period(), Some(Duration::from_secs(5)));
        assert_eq!(declared.lifespan(), Some(Duration::from_secs(15)));
    }

    /// `quiet_ms` (#1681) is left out at 0, read as 0 when absent, and
    /// written when a part that was well has gone quiet.
    #[test]
    fn the_lamps_health_says_how_long_a_part_that_was_well_has_been_quiet() {
        let well = "{\"level\":\"ok\",\"message\":\"\",\"items\":[],\"missing\":[]}";
        let read: Health = serde_json::from_str(well).unwrap();
        assert_eq!(read.quiet_ms, 0);
        round_trip(&read, well);
        let quiet = Health {
            level: Level::Stale,
            message: "eyes: not heard from for 312 s".into(),
            items: vec![HealthItem {
                name: "eyes".into(),
                level: Level::Stale,
                message: "not heard from for 312 s".into(),
                age_ms: 312_400,
            }],
            missing: vec![],
            quiet_ms: 312_400,
        };
        round_trip(
            &quiet,
            "{\"level\":\"stale\",\"message\":\"eyes: not heard from for 312 s\",\
             \"items\":[{\"name\":\"eyes\",\"level\":\"stale\",\
             \"message\":\"not heard from for 312 s\",\"age_ms\":312400}],\
             \"missing\":[],\"quiet_ms\":312400}",
        );
        assert_eq!(quiet.check(), Ok(()));
    }

    #[test]
    fn the_board_says_numbers_and_leaves_out_what_it_cannot_measure() {
        let board = BoardState {
            temperature_c: [("cpu".to_string(), 52.5)].into(),
            cpu_load: 0.25,
            memory_used: 0.5,
            disk_free: 0.125,
            uptime_s: 86_400,
            wifi_dbm: Some(-58),
            clock_synced: Some(true),
        };
        let text = "{\"temperature_c\":{\"cpu\":52.5},\"cpu_load\":0.25,\"memory_used\":0.5,\
                    \"disk_free\":0.125,\"uptime_s\":86400,\"wifi_dbm\":-58,\"clock_synced\":true}";
        round_trip(&board, text);
        needs::<BoardState>(text, "disk_free");
        assert_eq!(board.check(), Ok(()));
        // A board on a wire, whose clock nobody could ask about.
        let wired = BoardState {
            wifi_dbm: None,
            clock_synced: None,
            ..board.clone()
        };
        round_trip(
            &wired,
            "{\"temperature_c\":{\"cpu\":52.5},\"cpu_load\":0.25,\"memory_used\":0.5,\
             \"disk_free\":0.125,\"uptime_s\":86400}",
        );
        let mut full = board.clone();
        full.memory_used = 1.2;
        assert!(full.check().unwrap_err().0.contains("memory_used"));
        let mut odd = board.clone();
        odd.temperature_c.insert("gpu".into(), f32::NAN);
        assert!(odd.check().unwrap_err().0.contains("gpu"));
        let mut loaded = board;
        loaded.cpu_load = 3.5;
        assert_eq!(loaded.check(), Ok(()));
    }

    #[test]
    fn a_stop_heard_is_a_score_and_how_long_ago_it_reached_the_bar() {
        let heard = StopHeard {
            score: 0.93,
            ago_ms: 0,
        };
        let text = "{\"score\":0.93,\"ago_ms\":0}";
        round_trip(&heard, text);
        needs::<StopHeard>(text, "ago_ms");
        assert_eq!(heard.check(), Ok(()));
        assert!(
            StopHeard {
                score: -0.1,
                ..heard
            }
            .check()
            .unwrap_err()
            .0
            .contains("score")
        );
        let declared = StopHeard::declaration();
        assert_eq!((declared.kind, declared.period()), (Kind::Event, None));
        assert_eq!(declaration_of(StopHeard::TOPIC), Some(declared));
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| *topic != StopHeard::TOPIC)
        );
    }

    #[test]
    fn the_name_heard_is_a_score_and_how_long_ago_it_began() {
        let heard = NameHeard {
            score: 0.75,
            ago_ms: 640,
        };
        let text = "{\"score\":0.75,\"ago_ms\":640}";
        round_trip(&heard, text);
        needs::<NameHeard>(text, "ago_ms");
        assert_eq!(heard.check(), Ok(()));
        let odd = NameHeard {
            score: 1.5,
            ..heard
        };
        assert!(odd.check().unwrap_err().0.contains("score"));
        let declared = NameHeard::declaration();
        assert_eq!((declared.kind, declared.period()), (Kind::Event, None));
        // Its first sign is the same message on a topic of its own, not one
        // of the original seventeen.
        assert_eq!(
            declaration_of(NameHeard::RISING_TOPIC),
            Some(declared.clone())
        );
        assert_eq!(declaration_of(NameHeard::NEAR_TOPIC), Some(declared));
        // `name/step` (#9697) is in no list: only `pai-name --steps` says
        // it, declared by its publisher, for the voice's words rule alone.
        assert_eq!(declaration_of(NameHeard::STEP_TOPIC), None);
        assert_eq!(declaration_of(NameHeard::QUIET_TOPIC), None);
        assert!(
            first_topics()
                .iter()
                .all(|(topic, _)| *topic != NameHeard::RISING_TOPIC
                    && *topic != NameHeard::NEAR_TOPIC)
        );
    }

    #[test]
    fn a_decision_says_what_was_chosen_how_likely_by_whom_and_from_which_answers() {
        let decided = Decision {
            about: "attention".into(),
            choice: "look_up".into(),
            probability: 0.655,
            answers: BTreeMap::from([("others_business".into(), 0.33), ("calls_lamp".into(), 0.1)]),
            by: "typesafe/jev-1.13-20260917".into(),
            took_ms: 612,
            shadow: true,
            request: Some(7),
            task: None,
            arrival: None,
            ask: None,
            proposal: None,
        };
        // The answers are written by the question's name, in the order of
        // the names.
        let text = "{\"about\":\"attention\",\"choice\":\"look_up\",\"probability\":0.655,\
                    \"answers\":{\"calls_lamp\":0.1,\"others_business\":0.33},\
                    \"by\":\"typesafe/jev-1.13-20260917\",\"took_ms\":612,\"shadow\":true,\
                    \"request\":7}";
        round_trip(&decided, text);
        for field in [
            "about",
            "choice",
            "probability",
            "answers",
            "by",
            "took_ms",
            "shadow",
        ] {
            needs::<Decision>(text, field);
        }
        assert_eq!(decided.check(), Ok(()));
        // No model answered: a rule decided, from no answers, and nothing
        // says which request it was about.
        let ruled = Decision {
            choice: "stay_quiet".into(),
            probability: 0.26,
            answers: BTreeMap::new(),
            by: "rule".into(),
            took_ms: 3_000,
            request: None,
            ..decided.clone()
        };
        round_trip(
            &ruled,
            "{\"about\":\"attention\",\"choice\":\"stay_quiet\",\"probability\":0.26,\
             \"answers\":{},\"by\":\"rule\",\"took_ms\":3000,\"shadow\":true}",
        );
        assert_eq!(ruled.check(), Ok(()));
        // Both ends of a probability are one.
        for probability in [0.0, 1.0] {
            let edge = Decision {
                probability,
                answers: BTreeMap::from([("calls_lamp".into(), probability)]),
                ..decided.clone()
            };
            assert_eq!(edge.check(), Ok(()));
        }
        for probability in [1.5, -0.01, f32::NAN] {
            let wrong = Decision {
                probability,
                ..decided.clone()
            };
            let why = wrong.check().unwrap_err();
            assert!(why.0.contains("a decision's probability is"), "{why}");
            let wrong = Decision {
                answers: BTreeMap::from([("calls_lamp".into(), probability)]),
                ..decided.clone()
            };
            let why = wrong.check().unwrap_err();
            assert!(why.0.contains("the answer to calls_lamp is"), "{why}");
        }
        // Read from the bus it is whatever was sent: the check is asked for.
        assert!(
            serde_json::from_str::<Decision>(
                "{\"about\":\"attention\",\"choice\":\"answer\",\"probability\":\"high\",\
                 \"answers\":{},\"by\":\"rule\",\"took_ms\":0,\"shadow\":true}"
            )
            .is_err()
        );
    }

    #[test]
    fn routine_topics_are_discoverable_without_changing_the_original_catalogue() {
        for (topic, type_name, kind, period_ms, lifespan_ms) in [
            (
                "expression/rest_request",
                ExpressionRestRequest::TYPE,
                Kind::Event,
                1_000,
                500,
            ),
            (
                "expression/rest_state",
                ExpressionRestState::TYPE,
                Kind::Latest,
                200,
                500,
            ),
            ("output/caps", OutputCaps::TYPE, Kind::Latest, 1_000, 3_000),
            (
                "expression/sleep_claim",
                ExpressionSleepClaim::TYPE,
                Kind::Latest,
                60_000,
                180_000,
            ),
        ] {
            let declared = declaration_of(topic).unwrap();
            assert_eq!(declared.type_name, type_name);
            assert_eq!(declared.version, 1);
            assert_eq!(declared.kind, kind);
            assert_eq!(declared.period_ms, Some(period_ms));
            assert_eq!(declared.lifespan_ms, Some(lifespan_ms));
            assert!(!first_topics().iter().any(|(name, _)| *name == topic));
        }
        assert_eq!(first_topics().len(), 17);
        assert_eq!(
            output_caps_topics(),
            vec![(OutputCaps::TOPIC, OutputCaps::declaration())]
        );
    }

    #[test]
    fn the_hand_is_kept_apart_from_the_first_topics_and_still_recognised() {
        assert!(!first_topics().iter().any(|(name, _)| *name == Hand::TOPIC));
        let declared = declaration_of(Hand::TOPIC).unwrap();
        assert_eq!(
            (declared.type_name.as_str(), declared.kind),
            (Hand::TYPE, Kind::Latest)
        );
    }

    #[test]
    fn a_body_gesture_says_its_name_and_what_became_of_it() {
        for (state, word) in [
            (GestureState::Began, "began"),
            (GestureState::Over, "over"),
            (GestureState::Dropped, "dropped"),
        ] {
            round_trip(
                &BodyGesture {
                    name: "nod".into(),
                    state,
                    source: None,
                    why: None,
                    by: None,
                    mark: None,
                },
                &format!("{{\"name\":\"nod\",\"state\":\"{word}\"}}"),
            );
        }
        // #940: under arbitration a drop names its asker, why and who holds
        // the body; each is left out when not known.
        round_trip(
            &BodyGesture {
                name: "dance_groove".into(),
                state: GestureState::Dropped,
                source: Some("skill:dance".into()),
                why: Some("dropped: busy, skill".into()),
                by: Some("skill:stretch-break".into()),
                mark: None,
            },
            "{\"name\":\"dance_groove\",\"state\":\"dropped\",\"source\":\"skill:dance\",\
             \"why\":\"dropped: busy, skill\",\"by\":\"skill:stretch-break\"}",
        );
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == BodyGesture::TOPIC)
        );
        let declared = declaration_of(BodyGesture::TOPIC).unwrap();
        assert_eq!(
            (declared.type_name.as_str(), declared.kind),
            (BodyGesture::TYPE, Kind::Event)
        );
    }

    #[test]
    fn the_voice_mute_says_why_only_while_muted() {
        let asleep = VoiceMute {
            muted: true,
            reason: Some(MuteReason::Sleep),
            muted_by: None,
            control: false,
            hears_name: false,
        };
        round_trip(&asleep, "{\"muted\":true,\"reason\":\"sleep\"}");
        assert!(asleep.check().is_ok() && asleep.asleep());
        // The mute as it always was writes no reason.
        let muted = VoiceMute {
            muted: true,
            reason: None,
            muted_by: None,
            control: false,
            hears_name: false,
        };
        round_trip(&muted, "{\"muted\":true}");
        assert!(muted.check().is_ok() && !muted.asleep());
        needs::<VoiceMute>("{\"muted\":true}", "muted");
        let wrong = VoiceMute {
            muted: false,
            reason: Some(MuteReason::Sleep),
            muted_by: None,
            control: false,
            hears_name: false,
        };
        assert!(wrong.check().is_err() && !wrong.asleep());
        assert!(serde_json::from_str::<VoiceMute>("{\"muted\":true,\"reason\":\"nap\"}").is_err());
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == VoiceMute::TOPIC)
        );
        let declared = declaration_of(VoiceMute::TOPIC).unwrap();
        assert_eq!(
            (
                declared.type_name.as_str(),
                declared.kind,
                declared.period_ms
            ),
            (VoiceMute::TYPE, Kind::Latest, Some(1_000))
        );
    }

    /// `hears_name` (migrate-P2) is written only when true, read as false
    /// when absent, and belongs to a sleep alone: never a lamp listening as
    /// usual, a person's mute or the restart guard's. A reader before it
    /// skips it, and the sleep it rides on reads as before.
    #[test]
    fn the_voice_mute_says_a_sleep_hears_its_name_only_while_asleep() {
        let asleep = VoiceMute {
            muted: true,
            reason: Some(MuteReason::Sleep),
            muted_by: Some(MutedBy::Sleep),
            control: false,
            hears_name: false,
        };
        round_trip(
            &asleep,
            "{\"muted\":true,\"reason\":\"sleep\",\"muted_by\":\"sleep\"}",
        );
        let hearing = VoiceMute {
            hears_name: true,
            ..asleep
        };
        round_trip(
            &hearing,
            "{\"muted\":true,\"reason\":\"sleep\",\"muted_by\":\"sleep\",\"hears_name\":true}",
        );
        assert!(hearing.check().is_ok() && hearing.asleep());
        for wrong in [
            VoiceMute {
                muted: false,
                reason: None,
                muted_by: None,
                control: false,
                hears_name: true,
            },
            VoiceMute {
                muted: true,
                reason: None,
                muted_by: Some(MutedBy::Button),
                control: false,
                hears_name: true,
            },
            VoiceMute {
                muted: true,
                reason: None,
                muted_by: Some(MutedBy::RestartGuard),
                control: false,
                hears_name: true,
            },
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
        #[derive(Deserialize)]
        struct Before {
            muted: bool,
            reason: Option<MuteReason>,
        }
        let before: Before =
            serde_json::from_str(&serde_json::to_string(&hearing).unwrap()).unwrap();
        assert!(before.muted && before.reason == Some(MuteReason::Sleep));
        let declared = declaration_of(Audio::SLEEP_TOPIC).unwrap();
        assert_eq!(
            (
                declared.type_name.as_str(),
                declared.kind,
                declared.period_ms
            ),
            (Audio::TYPE, Kind::Event, Some(20))
        );
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == Audio::SLEEP_TOPIC)
        );
    }

    /// `speaker1/play`: the voice's own sound put on the bus for a simulator, a
    /// microphone's block the other way round, declared as the speaker's
    /// stream, and not one of the original topics nor `speaker/audio`.
    #[test]
    fn the_play_topic_is_the_voices_sound_to_a_simulator() {
        let declared = declaration_of(Audio::PLAY_TOPIC).unwrap();
        assert_eq!(
            (
                declared.type_name.as_str(),
                declared.kind,
                declared.period_ms
            ),
            (Audio::TYPE, Kind::Event, Some(100))
        );
        assert_ne!(Audio::PLAY_TOPIC, Audio::SPEAKER_TOPIC);
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == Audio::PLAY_TOPIC)
        );
        assert!(!Audio::TOPICS.contains(&Audio::PLAY_TOPIC));
    }

    /// `speaker/audio`: a computer's sound to the speaker, the microphone's
    /// block under another topic and a longer period (blocks of up to 100 ms),
    /// a payload the same `json+pcm` as a microphone's, and not one of the
    /// original topics.
    #[test]
    fn the_speaker_audio_topic_is_a_microphone_block_to_the_speaker() {
        let declared = declaration_of(Audio::SPEAKER_TOPIC).unwrap();
        assert_eq!(
            (
                declared.type_name.as_str(),
                declared.kind,
                declared.period_ms
            ),
            (Audio::TYPE, Kind::Event, Some(100))
        );
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == Audio::SPEAKER_TOPIC)
        );
        assert!(!Audio::TOPICS.contains(&Audio::SPEAKER_TOPIC));
        let header = Audio {
            sample_rate: Audio::SPEAKER_SAMPLE_RATE,
            channels: 1,
            sample_format: Audio::S16LE.into(),
            sequence: 7,
        };
        let samples = [1u8, 2, 3, 4];
        let payload = header.block(&samples).unwrap();
        let (back, got) = Audio::split(&payload).unwrap();
        assert_eq!((back, got), (header, &samples[..]));
    }

    /// `muted_by` (#4332) is said in snake_case, only while muted, and
    /// agrees with a sleep's reason. A voice before it, without the field,
    /// still parses, and a reader that knows only `muted` and `reason`
    /// (every reader of `voice/mute` before it) skips the field.
    #[test]
    fn the_voice_mute_says_who_muted_it_and_old_readers_skip_it() {
        for (by, word) in [
            (MutedBy::Button, "button"),
            (MutedBy::RestartGuard, "restart_guard"),
            (MutedBy::Unreadable, "unreadable"),
        ] {
            let said = VoiceMute {
                muted: true,
                reason: None,
                muted_by: Some(by),
                control: false,
                hears_name: false,
            };
            round_trip(
                &said,
                &format!("{{\"muted\":true,\"muted_by\":\"{word}\"}}"),
            );
            assert!(said.check().is_ok() && !said.asleep());
        }
        let asleep = VoiceMute {
            muted: true,
            reason: Some(MuteReason::Sleep),
            muted_by: Some(MutedBy::Sleep),
            control: false,
            hears_name: false,
        };
        round_trip(
            &asleep,
            "{\"muted\":true,\"reason\":\"sleep\",\"muted_by\":\"sleep\"}",
        );
        assert!(asleep.check().is_ok() && asleep.asleep());
        for wrong in [
            VoiceMute {
                muted: false,
                reason: None,
                muted_by: Some(MutedBy::Button),
                control: false,
                hears_name: false,
            },
            VoiceMute {
                muted: true,
                reason: Some(MuteReason::Sleep),
                muted_by: Some(MutedBy::Button),
                control: false,
                hears_name: false,
            },
            VoiceMute {
                muted: true,
                reason: None,
                muted_by: Some(MutedBy::Sleep),
                control: false,
                hears_name: false,
            },
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
        // The old shape, from a voice before the field.
        let old: VoiceMute = serde_json::from_str("{\"muted\":true}").unwrap();
        assert_eq!(old.muted_by, None);
        assert!(old.check().is_ok());
        // An older reader: `VoiceMute` as it was, with no `muted_by`.
        #[derive(Deserialize)]
        struct Before {
            muted: bool,
            reason: Option<MuteReason>,
        }
        for new in [
            "{\"muted\":true,\"muted_by\":\"restart_guard\"}",
            "{\"muted\":true,\"reason\":\"sleep\",\"muted_by\":\"sleep\"}",
        ] {
            let read: Before = serde_json::from_str(new).unwrap();
            assert!(read.muted, "{new}");
            assert_eq!(read.reason.is_some(), new.contains("\"reason\""), "{new}");
        }
    }

    /// A computer's mute (`control`, pai-control's `listen.set false`) is
    /// its own field, said only while muted and only when true. An older
    /// reader, whose `MutedBy` is closed, still parses the message: it
    /// skips the field, and with only a computer's mute it reads the mute
    /// as it always was. A voice before the field still parses here.
    #[test]
    fn a_computers_mute_is_its_own_field_that_old_readers_skip() {
        let alone = VoiceMute {
            muted: true,
            reason: None,
            muted_by: None,
            control: true,
            hears_name: false,
        };
        round_trip(&alone, "{\"muted\":true,\"control\":true}");
        assert!(alone.check().is_ok() && !alone.asleep());
        let under_the_persons = VoiceMute {
            muted: true,
            reason: None,
            muted_by: Some(MutedBy::Button),
            control: true,
            hears_name: false,
        };
        round_trip(
            &under_the_persons,
            "{\"muted\":true,\"muted_by\":\"button\",\"control\":true}",
        );
        assert!(under_the_persons.check().is_ok());
        let unmuted = VoiceMute {
            muted: false,
            reason: None,
            muted_by: None,
            control: true,
            hears_name: false,
        };
        assert!(unmuted.check().is_err());
        // A voice before the field.
        let old: VoiceMute =
            serde_json::from_str("{\"muted\":true,\"muted_by\":\"button\"}").unwrap();
        assert!(!old.control && old.check().is_ok());
        // An older reader: `VoiceMute` as #4332 left it, its `MutedBy` closed.
        #[derive(Deserialize)]
        struct Before {
            muted: bool,
            reason: Option<MuteReason>,
            #[serde(default)]
            muted_by: Option<MutedBy>,
        }
        for (new, by) in [
            ("{\"muted\":true,\"control\":true}", None),
            (
                "{\"muted\":true,\"muted_by\":\"button\",\"control\":true}",
                Some(MutedBy::Button),
            ),
            (
                "{\"muted\":true,\"reason\":\"sleep\",\"muted_by\":\"sleep\",\"control\":true}",
                Some(MutedBy::Sleep),
            ),
        ] {
            let read: Before = serde_json::from_str(new).unwrap();
            assert!(read.muted, "{new}");
            assert_eq!(read.muted_by, by, "{new}");
            assert_eq!(read.reason.is_some(), new.contains("\"reason\""), "{new}");
        }
        // A `muted_by` it does not know would fail the old reader's parse:
        // why the computer's mute is not one.
        assert!(
            serde_json::from_str::<Before>("{\"muted\":true,\"muted_by\":\"control\"}").is_err()
        );
    }

    #[test]
    fn the_pause_is_kept_apart_from_the_first_topics_and_still_recognised() {
        assert!(!first_topics().iter().any(|(name, _)| *name == Pause::TOPIC));
        let declared = declaration_of(Pause::TOPIC).unwrap();
        assert_eq!(
            (
                declared.type_name.as_str(),
                declared.kind,
                declared.period_ms
            ),
            (Pause::TYPE, Kind::Latest, None)
        );
    }

    #[test]
    fn rules_are_booleans_and_a_count_kept_apart_from_the_first_topics() {
        round_trip(
            &Rules {
                person: "p-be9688998f085098".into(),
                quiet: false,
                quiet_mornings: true,
                rules: 2,
                hello: Unprompted {
                    not_before_minute: Some(540),
                    ..Unprompted::default()
                },
                news: Unprompted {
                    not_while_talking: true,
                    ..Unprompted::default()
                },
                keep_light_on: false,
            },
            "{\"person\":\"p-be9688998f085098\",\"quiet\":false,\"quiet_mornings\":true,\"rules\":2,\
             \"hello\":{\"never\":false,\"not_before_minute\":540,\"not_from_minute\":null,\"not_while_talking\":false},\
             \"news\":{\"never\":false,\"not_before_minute\":null,\"not_from_minute\":null,\"not_while_talking\":true}}",
        );
        // A message of before #813's typed rules still reads: nothing held.
        let old: Rules = serde_json::from_str(
            "{\"person\":\"everyone\",\"quiet\":true,\"quiet_mornings\":true,\"rules\":1}",
        )
        .unwrap();
        assert_eq!((old.hello, old.news), Default::default());
        assert!(!first_topics().iter().any(|(name, _)| *name == Rules::TOPIC));
        let declared = declaration_of(Rules::TOPIC).unwrap();
        assert_eq!(
            (declared.type_name.as_str(), declared.kind),
            (Rules::TYPE, Kind::Latest)
        );
    }

    #[test]
    fn speaker_state_is_recognised_without_becoming_a_baseline_topic() {
        assert!(
            !first_topics()
                .iter()
                .any(|(name, _)| *name == SpeakerState::TOPIC)
        );
        assert_eq!(
            declaration_of(SpeakerState::TOPIC),
            Some(SpeakerState::declaration())
        );
    }

    /// #4153: the app's check carries nothing and is a stream, kept by
    /// nobody, so a lamp-update that starts later reads no old one; a later
    /// field is read as before.
    #[test]
    fn an_update_check_is_an_empty_stream_and_nothing_is_kept() {
        round_trip(&UpdateCheck::default(), "{}");
        round_trip(
            &UpdateCheck {
                retry: Some(12226),
                now: None,
            },
            "{\"retry\":12226}",
        );
        let declared = UpdateCheck::declaration();
        assert_eq!(
            (declared.type_name.as_str(), declared.kind),
            (UpdateCheck::TYPE, Kind::Event)
        );
        assert_eq!(declared.period(), None);
        assert_ne!(UpdateCheck::TOPIC, UpdateStatus::TOPIC);
        assert_eq!(UpdateCheck::AGAIN_AFTER, Duration::from_secs(60));
    }

    /// #5473: `round` is absent between rounds, so an idle status reads and
    /// writes as before; during one it carries when the round and its step
    /// began and, once read, the build it is going to. An older reader
    /// passes over it.
    #[test]
    fn an_update_status_carries_the_round_under_way_only_when_set() {
        let idle = UpdateStatus {
            running: None,
            now: "idle".into(),
            last: None,
            harness: None,
            round: None,
            engines: None,
            retry: None,
            refused: None,
        };
        round_trip(&idle, r#"{"running":null,"now":"idle","last":null}"#);
        let fetching = UpdateStatus {
            now: "fetching".into(),
            round: Some(UpdateRound {
                started_at_unix_ms: 1_000,
                step_started_at_unix_ms: 4_000,
                target: Some(UpdateBuild {
                    sequence: 10_580,
                    commit: "e3b6593873".into(),
                }),
                waiting: None,
                asked: None,
            }),
            ..idle.clone()
        };
        let text = r#"{"running":null,"now":"fetching","last":null,"round":{"started_at_unix_ms":1000,"step_started_at_unix_ms":4000,"target":{"sequence":10580,"commit":"e3b6593873"}}}"#;
        round_trip(&fetching, text);
        let checking = UpdateStatus {
            now: "checking".into(),
            round: Some(UpdateRound {
                started_at_unix_ms: 1_000,
                step_started_at_unix_ms: 1_000,
                target: None,
                waiting: None,
                asked: None,
            }),
            ..idle
        };
        round_trip(
            &checking,
            r#"{"running":null,"now":"checking","last":null,"round":{"started_at_unix_ms":1000,"step_started_at_unix_ms":1000}}"#,
        );
        #[derive(serde::Deserialize)]
        struct Older {
            now: String,
        }
        assert_eq!(serde_json::from_str::<Older>(text).unwrap().now, "fetching");
    }

    /// #6240: `engines` is absent unless set, so a status without it reads
    /// and writes as before; with it, each engine by name, its optional
    /// fields left out when none, and only what lamp-update could say passes.
    #[test]
    fn an_update_status_carries_engines_only_when_set_and_checked() {
        let without = UpdateStatus {
            running: None,
            now: "idle".into(),
            last: None,
            harness: None,
            round: None,
            engines: None,
            retry: None,
            refused: None,
        };
        round_trip(&without, r#"{"running":null,"now":"idle","last":null}"#);
        let installed = EngineInstall {
            state: "installed".into(),
            version: Some("0.22.2".into()),
            reason: None,
            at_unix_ms: Some(7),
        };
        round_trip(
            &UpdateStatus {
                engines: Some(BTreeMap::from([("hermes".into(), installed.clone())])),
                retry: None,
                refused: None,
                ..without.clone()
            },
            r#"{"running":null,"now":"idle","last":null,"engines":{"hermes":{"state":"installed","version":"0.22.2","at_unix_ms":7}}}"#,
        );
        round_trip(
            &EngineInstall {
                state: "off".into(),
                version: None,
                reason: None,
                at_unix_ms: None,
            },
            r#"{"state":"off"}"#,
        );
        assert!(installed.check());
        for state in EngineInstall::STATES {
            let one = EngineInstall {
                state: state.into(),
                version: None,
                reason: (state == "failed").then(|| "no_memory".into()),
                at_unix_ms: None,
            };
            assert!(one.check(), "{state}");
        }
        let failed = EngineInstall {
            state: "failed".into(),
            version: None,
            reason: Some("failed".into()),
            at_unix_ms: Some(1),
        };
        for reason in EngineInstall::REASONS {
            assert!(
                EngineInstall {
                    reason: Some(reason.into()),
                    ..failed.clone()
                }
                .check(),
                "{reason}"
            );
        }
        for bad in [
            EngineInstall {
                state: "gone".into(),
                ..installed.clone()
            },
            EngineInstall {
                reason: None,
                ..failed.clone()
            },
            EngineInstall {
                reason: Some("/var/lib/x".into()),
                ..failed.clone()
            },
            EngineInstall {
                reason: Some("pin_mismatch".into()),
                ..failed.clone()
            },
            EngineInstall {
                reason: Some("failed".into()),
                ..installed.clone()
            },
            EngineInstall {
                version: Some("1.0".into()),
                ..failed.clone()
            },
            EngineInstall {
                version: Some("0.22.2 /x".into()),
                ..installed.clone()
            },
            EngineInstall {
                version: Some(String::new()),
                ..installed.clone()
            },
        ] {
            assert!(!bad.check(), "{bad:?}");
        }
    }

    /// #6240: the app's install ask is an event on its own topic, kept by
    /// nobody, at most one a minute.
    #[test]
    fn an_engine_install_ask_is_an_event_with_its_own_topic() {
        round_trip(
            &EngineInstallAsk {
                engine: "hermes".into(),
            },
            r#"{"engine":"hermes"}"#,
        );
        let declared = EngineInstallAsk::declaration();
        assert_eq!(
            (declared.type_name.as_str(), declared.kind),
            (EngineInstallAsk::TYPE, Kind::Event)
        );
        assert_eq!(declared.period(), None);
        assert_ne!(EngineInstallAsk::TOPIC, UpdateCheck::TOPIC);
        assert_eq!(EngineInstallAsk::AGAIN_AFTER, Duration::from_secs(60));
    }

    /// #5197: `harness` is absent unless set, so a status without it reads
    /// and writes as before; with it, only what lamp-update could say passes.
    #[test]
    fn an_update_status_carries_harness_only_when_set_and_checked() {
        let without = UpdateStatus {
            running: None,
            now: "idle".into(),
            last: None,
            harness: None,
            round: None,
            engines: None,
            retry: None,
            refused: None,
        };
        round_trip(&without, r#"{"running":null,"now":"idle","last":null}"#);
        let installed = HarnessInstall {
            revision: 3,
            version: Some("0.4.25".into()),
            pinned: Some(true),
            ..HarnessInstall::new("installed", None, 7)
        };
        round_trip(
            &UpdateStatus {
                harness: Some(installed.clone()),
                ..without
            },
            r#"{"running":null,"now":"idle","last":null,"harness":{"install":"installed","revision":3,"at_unix_ms":7,"version":"0.4.25","pinned":true,"message":"Harness is installed. Sign in to hand tasks over."}}"#,
        );
        assert!(installed.check());
        let failed = HarnessInstall {
            pinned: Some(false),
            ..HarnessInstall::new("failed", Some("pin_mismatch"), 7)
        };
        assert!(failed.check());
        for install in HarnessInstall::INSTALL {
            let error = (install == "failed").then_some("installer");
            assert!(HarnessInstall::new(install, error, 1).check(), "{install}");
        }
        for bad in [
            HarnessInstall {
                install: "gone".into(),
                ..failed.clone()
            },
            HarnessInstall {
                error: Some("/etc/x".into()),
                ..failed.clone()
            },
            HarnessInstall {
                error: None,
                ..failed.clone()
            },
            HarnessInstall {
                install: "installed".into(),
                ..failed.clone()
            },
            HarnessInstall {
                version: Some("1.2.3".into()),
                ..failed.clone()
            },
            HarnessInstall {
                message: "curl: /var/lib/x".into(),
                ..failed.clone()
            },
            HarnessInstall {
                version: Some("1.2.3 /x".into()),
                ..installed.clone()
            },
        ] {
            assert!(!bad.check(), "{bad:?}");
        }
    }

    /// #5957: a move to a newer pin says `from_version` with `installing`
    /// (its own words) and with a `failed` `upgrade`; nowhere else. A record
    /// written before the field reads as before.
    #[test]
    fn a_harness_upgrade_says_from_version_only_where_it_belongs() {
        let moving = HarnessInstall {
            revision: 5,
            ..HarnessInstall::upgrading("0.5.39", 9)
        };
        assert!(moving.check());
        round_trip(
            &moving,
            r#"{"install":"installing","revision":5,"at_unix_ms":9,"pinned":true,"from_version":"0.5.39","message":"Updating Harness on the lamp."}"#,
        );
        let failed = HarnessInstall::upgrade_failed("0.5.39", 9);
        assert!(failed.check());
        assert_eq!(
            failed.message,
            "Harness couldn't be updated, so the lamp keeps the version it had."
        );
        let old: HarnessInstall = serde_json::from_str(
            r#"{"install":"installed","revision":3,"at_unix_ms":7,"version":"0.5.39","pinned":true,"message":"Harness is installed. Sign in to hand tasks over."}"#,
        )
        .unwrap();
        assert!(old.check());
        assert_eq!(old.from_version, None);
        assert!(
            !serde_json::to_string(&old)
                .unwrap()
                .contains("from_version")
        );
        for bad in [
            HarnessInstall {
                from_version: Some("0.5.39".into()),
                ..old.clone()
            },
            HarnessInstall {
                from_version: Some("0.5.39".into()),
                ..HarnessInstall::new("failed", Some("installer"), 1)
            },
            HarnessInstall {
                from_version: Some("0.5 /x".into()),
                ..moving.clone()
            },
            // The upgrade's words without its `from_version`, and the
            // plain words with it.
            HarnessInstall {
                from_version: None,
                ..moving.clone()
            },
            HarnessInstall {
                from_version: Some("0.5.39".into()),
                ..HarnessInstall::new("installing", None, 1)
            },
        ] {
            assert!(!bad.check(), "{bad:?}");
        }
    }

    #[test]
    fn every_first_topic_is_declared_as_the_table_of_first_topics_has_it() {
        // docs/bus.md, "The first topics": a stream is an event, a latched
        // topic keeps its latest, and "how often" is the period promised,
        // the slower end where the table gives two. The policy's topic,
        // the lamp's health and the board were added since and are in the
        // table of docs/msgs.md.
        let table: [(&str, &str, Kind, Option<u64>); 17] = [
            (
                "board/state",
                "pai_msgs/BoardState",
                Kind::Latest,
                Some(5_000),
            ),
            (
                "body/joint_states",
                "pai_msgs/JointState",
                Kind::Latest,
                Some(100),
            ),
            ("camera/image", "pai_msgs/ImageRef", Kind::Latest, Some(500)),
            (
                "diagnostics",
                "pai_msgs/Diagnostic",
                Kind::Event,
                Some(1_000),
            ),
            ("humans/faces/tracked", "pai_msgs/Faces", Kind::Latest, None),
            ("light/command", "pai_msgs/Light", Kind::Latest, Some(1_000)),
            ("light/state", "pai_msgs/Light", Kind::Latest, Some(1_000)),
            ("mic1/audio", "pai_msgs/Audio", Kind::Event, Some(20)),
            ("mic2/audio", "pai_msgs/Audio", Kind::Event, Some(20)),
            ("name/heard", "pai_msgs/NameHeard", Kind::Event, None),
            ("policy/decisions", "pai_msgs/Decision", Kind::Event, None),
            ("robot/health", "pai_msgs/Health", Kind::Latest, Some(5_000)),
            ("room/state", "pai_msgs/RoomState", Kind::Latest, None),
            ("voice/heard", "pai_msgs/Speech", Kind::Event, None),
            (
                "voice/link",
                "pai_msgs/VoiceLink",
                Kind::Latest,
                Some(1_000),
            ),
            ("voice/said", "pai_msgs/Speech", Kind::Event, None),
            (
                "voice/state",
                "pai_msgs/VoiceState",
                Kind::Latest,
                Some(1_000),
            ),
        ];
        let declared = first_topics();
        assert_eq!(declared.len(), table.len());
        for ((topic, declaration), (name, type_name, kind, period_ms)) in declared.iter().zip(table)
        {
            assert_eq!(*topic, name);
            assert_eq!(declaration.type_name, type_name, "{topic}");
            assert_eq!(declaration.version, 1, "{topic}");
            assert_eq!(declaration.kind, kind, "{topic}");
            assert_eq!(declaration.period_ms, period_ms, "{topic}");
            // No lifespan is in the first table, and none is made up. The
            // two kept reports of how things are go stale by themselves.
            let lifespan = ["board/state", "robot/health"]
                .contains(topic)
                .then_some(15_000);
            assert_eq!(declaration.lifespan_ms, lifespan, "{topic}");
            assert_eq!(declaration_of(topic).as_ref(), Some(declaration));
        }
        assert_eq!(declaration_of("servos"), None);
        // Each type says the same of itself.
        for (type_name, version, declaration) in [
            (Audio::TYPE, Audio::VERSION, Audio::declaration()),
            (ImageRef::TYPE, ImageRef::VERSION, ImageRef::declaration()),
            (
                JointState::TYPE,
                JointState::VERSION,
                JointState::declaration(),
            ),
            (Faces::TYPE, Faces::VERSION, Faces::declaration()),
            (Speech::TYPE, Speech::VERSION, Speech::declaration()),
            (
                VoiceState::TYPE,
                VoiceState::VERSION,
                VoiceState::declaration(),
            ),
            (
                VoiceLink::TYPE,
                VoiceLink::VERSION,
                VoiceLink::declaration(),
            ),
            (
                RoomState::TYPE,
                RoomState::VERSION,
                RoomState::declaration(),
            ),
            (Light::TYPE, Light::VERSION, Light::declaration()),
            (
                Diagnostic::TYPE,
                Diagnostic::VERSION,
                Diagnostic::declaration(),
            ),
            (Health::TYPE, Health::VERSION, Health::declaration()),
            (
                BoardState::TYPE,
                BoardState::VERSION,
                BoardState::declaration(),
            ),
            (
                NameHeard::TYPE,
                NameHeard::VERSION,
                NameHeard::declaration(),
            ),
            (Decision::TYPE, Decision::VERSION, Decision::declaration()),
        ] {
            assert_eq!(declaration.type_name, type_name);
            assert_eq!(declaration.version, version);
            assert!(type_name.starts_with("pai_msgs/"));
        }
    }
}

#[cfg(test)]
mod update_status_tests {
    use super::*;

    fn status(now: &str, running: u64, target: Option<u64>) -> UpdateStatus {
        let build = |sequence| UpdateBuild {
            sequence,
            commit: "4a39f04".into(),
        };
        UpdateStatus {
            running: Some(build(running)),
            now: now.into(),
            last: None,
            harness: None,
            engines: None,
            retry: None,
            refused: None,
            round: (now != "idle").then(|| UpdateRound {
                started_at_unix_ms: 1,
                step_started_at_unix_ms: 1,
                target: target.map(build),
                waiting: None,
                asked: None,
            }),
        }
    }

    #[test]
    fn a_round_brings_a_build_once_its_newer_target_is_read() {
        assert!(!status("idle", 812, None).brings_a_build());
        assert!(!status("checking", 812, None).brings_a_build());
        assert!(!status("checking", 812, Some(812)).brings_a_build());
        assert!(status("checking", 812, Some(813)).brings_a_build());
        for now in ["fetching", "switching", "watching", "restoring"] {
            assert!(status(now, 812, None).brings_a_build(), "{now}");
        }
    }
}
