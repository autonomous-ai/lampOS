//! Runtime integration for a directed conversation qualification session.
//!
//! Speech activity is an observation, not evidence of who is being addressed.
//! The initial harness requires an explicitly opened, finite directed session;
//! this does not qualify open-desk addressee recognition or background restraint.

// The memory benchmark's probe (`remember::probe`, #4748) is built only for
// tests, or with `RUSTFLAGS="--cfg lamp_memory_probe"`, which no product
// build sets and no feature turns on. An optimised build with it is refused,
// so a product build can never carry it by mistake.
#[cfg(all(lamp_memory_probe, not(debug_assertions)))]
compile_error!(
    "the memory probe (--cfg lamp_memory_probe) is for tests and the memory benchmark only, never an optimised build"
);
/// A process-wide value the provider worker keeps, read through `$name()`.
///
/// In the service it is one static: the provider worker is one process.
/// Under test it is one per test thread (#882): many workers run in one
/// test process, each numbering its requests from 1, and one shared value
/// let one test's worker change what another test's worker reads. Each
/// worker test runs on its own thread (`#[tokio::test]` is current-thread)
/// and the worker reads and writes these only on its task.
// ponytail: keyed by thread, not by worker; a test that drives a worker
// from a multi-thread runtime needs the value passed to the worker instead.
macro_rules! worker_global {
    ($(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty = $init:expr;) => {
        $(#[$meta])*
        #[cfg(not(test))]
        $vis fn $name() -> &'static $ty {
            static VALUE: $ty = $init;
            &VALUE
        }
        $(#[$meta])*
        #[cfg(test)]
        $vis fn $name() -> &'static $ty {
            thread_local! {
                static VALUE: &'static $ty = Box::leak(Box::new($init));
            }
            VALUE.with(|value| *value)
        }
    };
}

pub mod action_claim;
mod action_evidence;
pub mod activity;
pub mod addressed;
pub mod admission;
pub mod agent_asks;
pub mod agent_switch_told;
pub mod agent_tasks;
pub mod air_told;
pub mod app_context;
pub mod app_help;
pub mod app_known;
pub mod app_make;
pub mod app_remember;
pub mod app_tools;
pub mod app_triggers;
pub mod asker_first;
pub mod at_desk;
pub mod attachments;
pub mod attention;
pub mod body_ask;
pub mod body_link;
pub mod body_motion;
pub mod bus_out;
pub mod did_history;
pub mod did_ring;
pub mod did_voice;
pub mod history_forget;
pub mod history_privacy;
pub mod watches;
// A watch mark far off the live price read at its plausible scale (#10046).
pub mod watch_mark;
// A developer's computer reads the microphone off the bus (`--microphone-device bus:mic1`).
#[cfg(unix)]
pub mod bus_capture;
pub mod called;
pub mod camera_config;
pub mod camera_inspect;
pub mod camera_worker;
pub mod capture_cores;
pub mod care_line;
pub mod choreography;
pub mod chosen_voice;
pub mod code_lock;
pub mod config;
pub mod control_mute;
pub mod control_turn;
pub mod conversation_summary;
pub mod cut_in_prompt_log;
pub mod cut_in_told;
pub mod cut_in_wordless;
pub mod day_shed;
pub mod day_tally;
pub mod desk_time;
pub mod diagnostic_control;
pub mod diagnostics;
pub mod doing_told;
pub mod dont_know;
pub mod early_words;
pub mod expression_out;
pub mod faint_named;
pub mod faq_now;
pub mod first_output;
pub mod fixture_provider;
pub mod follows_face;
pub mod follows_on;
pub mod going_on_asks;
pub mod going_on_same_one;
pub mod hand_controls;
pub mod hand_wait;
pub mod head_qualification;
pub mod health_told;
pub mod history_send;
pub(crate) mod holding_answer;
pub mod just_made;
pub mod keep_at_once;
pub mod keep_quietly;
pub mod known_faces;
pub mod lamp_lines_owner;
pub mod language;
pub mod light_told;
pub mod listen_gaps;
pub mod live_fact;
pub mod local_time;
pub mod long_make;
pub mod look_asked;
pub mod look_at_once;
pub mod look_first;
pub mod look_told;
pub mod made_change;
pub mod made_clash;
pub mod made_counts;
pub mod made_list;
pub mod made_not_on;
pub mod made_remove;
pub mod made_run;
pub mod made_skill;
pub mod made_turn;
pub mod make_core_offer;
pub mod make_no_asks;
pub mod make_no_cannot;
pub mod make_queue;
pub mod make_skill_agent;
pub mod make_skill_local;
pub mod marked;
pub mod memory_scope;
pub mod messages;
pub mod mic_holder;
pub mod misheard_hum;
pub mod motion_voice;
pub mod news_agent;
pub mod nightly;
pub mod nightly_prompt;
pub mod owner_link;
pub mod owner_place;
pub mod owner_voice;
pub mod pause_join;
pub mod person;
pub mod photo_faces;
pub mod policy_ask;
pub mod policy_goals;
pub mod remember_speaker;
pub mod scoped_session;
pub mod setup_journal;
pub mod sign_in;
pub mod turn_language;
pub mod world_told;
// A microphone that hears nothing, for `directed-fixture` alone (`--microphone-device silent`).
#[cfg(unix)]
pub mod silent_capture;
pub mod spoken_stop;
pub mod turned_away;
pub mod untied_going_on;
pub use lamp_ipc::log_relay;
pub use termination::{exits_clean, is_sigterm_stop};
pub mod head_cue;
pub mod name_bright;
pub mod name_or_follow_up;
pub mod not_speech;
pub mod offline_rings;
pub mod onboarding;
pub mod opens_further;
pub mod ring_clips;
// Used by the Linux audio workers, and by tests anywhere.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub(crate) mod open_at_start;
pub mod options;
pub mod others_answer;
// Used by the Linux audio workers, and by tests anywhere (#4332).
pub mod devices_tools;
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub(crate) mod peer_stop;
#[cfg(target_os = "linux")]
pub mod physical_privacy;
#[cfg(unix)]
mod playback;
pub mod policy_holds;
pub mod privacy;
pub mod privacy_bus;
pub mod privacy_gap;
// Built everywhere for its worker flags (#8696, `ring_arguments`), which the
// muted wait names on every target; the writer itself runs on Linux.
pub mod privacy_indicator;
pub mod process;
pub(crate) mod provider_flow;
pub mod provider_link;
pub mod provider_worker;
pub mod quiet_pace;
pub mod reference;
pub mod remark_about_it;
pub mod remarks;
pub mod remember;
pub mod reminder_waits;
pub mod reminders;
#[cfg(test)]
mod replay;
pub mod reports_stop;
pub mod requested_audio;
pub mod resend;
pub mod ring_asleep;
pub mod ring_caps;
pub mod ring_face;
pub mod ring_head;
pub mod ring_light;
pub mod ring_mark;
pub mod ring_mood;
pub mod ring_night;
pub mod ring_requests;
pub mod ring_sight;
pub mod ring_unplug;
pub mod ring_update;
pub mod ring_wire;
pub mod ring_worker;
pub mod room_floor;
pub mod room_told;
pub mod rules;
pub mod run_write_yes;
pub mod said_as_heard;
pub mod said_scope;
pub mod said_to_me;
pub mod same_voice;
pub mod say;
pub mod search_pushed;
pub mod second_config;
pub mod second_look;
pub mod second_provider;
pub mod seems_told;
pub mod seen_yes;
pub mod service_contacts;
pub mod service_read_ids;
pub mod service_records;
pub mod services;
pub mod services_told;
pub mod session_fact;
pub mod session_person;
pub mod session_tools;
pub mod short_turns;
pub mod sight;
pub mod skill_about;
pub mod skill_named;
pub mod skill_recurring;
pub mod skill_task_yes;
pub mod skill_words;
pub mod skill_write_yes;
pub mod skill_writes_told;
pub mod sleep_asked;
pub mod sleep_capture;
pub mod sleep_worker;
pub mod slide_wake;
pub mod speak_up;
pub mod speaker_check;
pub mod speaker_stream;
pub mod speaking_faces;
pub mod staff_note;
pub mod stage_cost;
pub mod stall_keeps_voice;
pub mod stalls;
pub mod stop_scope;
pub mod stop_words;
pub mod task_news;
pub mod task_stop;
mod termination;
#[cfg(test)]
mod test_words;
pub mod thread;
pub mod tiers_night;
pub mod told_when_asked;
pub mod tool_turns;
pub mod tools;
pub mod transport;
pub mod turn_ledger;
mod turn_taking;
pub mod turn_time_out;
pub mod turn_times;
pub mod unfinished_words;
pub mod unstarted_frames;
pub mod upload_agent;
pub mod upload_skill;
pub mod use_skill;
pub mod visual_context;
pub mod voice_tone;
pub mod wait_words;
pub mod wire;
pub mod without_a_tool;
pub mod worker_scheduling;

#[cfg(unix)]
pub mod audio_workers;
#[cfg(unix)]
pub mod bus_speaker;
pub mod coordinator;

mod receipt_history;
mod service_trace;
mod session_lifetime;
mod session_reader;
mod session_state;

#[cfg(test)]
mod scenario_clock;
mod service_privacy;
mod service_privacy_controls;
