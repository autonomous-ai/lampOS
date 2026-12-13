//! Bounded, typed observations for a local mind host. No open text fields.
//! Times are boot-relative microseconds. A heartbeat cannot extend a fact.
use crate::{
    Activity, AirFeel, Doing, HeatLevel, Level, Link, Room, SlideState, SpokeKind, TalkingTo, Voice,
};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact<T> {
    pub observed_us: u64,
    pub valid_until_us: u64,
    pub value: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LampPosture {
    Folded,
    Standing,
    Between,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MindColour {
    Yellow,
    Red,
    Green,
    Blue,
    Cyan,
    Purple,
    Orange,
    Pink,
    White,
    Warm,
}

// Keep expiry, one-shot retractions and the wire schema in lockstep.
// A missing fact is unknown. No source timestamp or name is sent as prose.
macro_rules! fields {
    ($($field:ident: $ty:ty),+ $(,)?) => {
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct MindState {
            $(pub $field: Option<Fact<$ty>>,)+
        }

        impl MindState {
            /// Never carry an earlier observation inside a newer envelope.
            pub fn discard_before(&mut self, since_us: u64) {
                $(if self.$field.as_ref().is_some_and(|f| f.observed_us < since_us) {
                    self.$field = None;
                })+
            }

            pub fn expire(&mut self, now_us: u64) {
                $(if self.$field.as_ref().is_some_and(|f| f.observed_us > now_us || now_us >= f.valid_until_us) {
                    self.$field = None;
                })+
            }

            /// Compare consecutive dispatched views, including empty ones.
            pub fn lost_since(&self, previous: &Self) -> Vec<&'static str> {
                let mut lost = Vec::new();
                $(if self.$field.is_none() && previous.$field.is_some() {
                    lost.push(stringify!($field));
                })+
                lost
            }
        }
    }
}

fields! {
    // base yaw, shoulder, elbow, head roll, head pitch
    joint_deg: [i16;5], posture: LampPosture, asleep: bool, waking: bool,
    light_on: bool, colour: MindColour, level: u8, energy: u8,
    someone: bool, people_in_view: u8, facing_lamp: u8, room: Room,
    someone_talking: bool, talking_to: TalkingTo, voices_recent: u8,
    quiet_hours: bool, voice_state: Voice, link_state: Link, mic_muted: bool,
    slide: SlideState, speaker_muted: bool, volume_raw: u8,
    controls_ready: bool, touch_active: bool,
    conversation_open: bool, window_left_ms: u32,
    lamp_last_spoke_kind: SpokeKind, lamp_last_spoke_ms_ago: u64,
    level_db: f32, floor_db: f32, speech: bool, music: bool,
    co2_ppm: u16, feel: AirFeel, pm1_0: f32, pm2_5: f32, pm4_0: f32, pm10: f32,
    base_temperature_c: f32, base_humidity_pct: f32,
    tasks_running: u16, pending_notices: u32,
    heat_level: HeatLevel, cpu_temperature_c: f32, cpu_load: f32,
    memory_used: f32, disk_free: f32, health_level: Level, missing_count: u16,
    recognised: bool, activity: Activity, last_doing: Doing, drank_s_ago: u32, ate_s_ago: u32, break_s_ago: u32,
}

impl MindState {
    pub const TOPIC: &str = "world/mind";
    pub const TYPE: &str = "lamp_msgs/MindState";
    pub const VERSION: u32 = 1;
    pub const LASTS_US: u64 = 3_000_000;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(1))
            .lasting(Duration::from_micros(Self::LASTS_US))
    }
}
