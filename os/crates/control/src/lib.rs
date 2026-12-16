//! `lamp-control`: the lamp's local programming door (#3504,
//! [docs/control.md](../../../docs/control.md)).
//!
//! A paired developer computer (and later a script skill on the lamp) speaks
//! one JSON protocol: it subscribes to events, reads state, takes a lease on
//! the parts it wants to drive, and asks for actions. Each action goes to the
//! part that already does it (the body's sockets, the ring's light requests,
//! the voice's say socket) and is held to that part's own limits; nothing
//! here can raise them.
//!
//! This first piece is the protocol's types and checks ([`protocol`]), who
//! holds which part and for how long ([`lease`]), and each client's rates
//! ([`rate`]). Nothing listens yet: the server, pairing and the routing to
//! the parts come in the pieces after it, off unless `LAMP_CONTROL=on`.

pub mod account_bridge;
mod action_reports;
pub mod agent;
pub mod agent_tasks;
pub mod app_account;
pub mod app_calls;
pub mod app_context;
pub mod app_facts_forget;
pub mod app_push;
pub mod app_remember;
pub mod app_report;
pub mod app_socket;
pub mod app_tools;
pub mod app_triggers;
pub mod app_turns;
pub mod app_yes;
pub mod apps_owed;
pub mod body_info;
pub mod body_lease;
pub mod body_state;
pub mod build;
pub mod camera;
pub mod camera_topic;
pub mod cert;
pub mod feelings;
pub mod hands;
pub mod journal;
pub mod language;
pub mod lease;
pub mod microphone;
pub mod motion_done;
pub mod notes;
pub mod npu;
pub mod paired_by;
pub mod pairing;
pub mod parts;
pub mod peer;
pub mod protocol;
pub mod push;
pub mod pushed_moves;
pub mod rate;
pub mod runs;
pub mod server;
pub mod services;
pub mod session;
pub mod sounds;
pub mod speaker;
pub mod task_yes;
pub mod watch;
