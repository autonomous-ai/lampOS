//! Optional durable work tracking through the provisioned Harness CLI.
//! Tasks never opens an output device or implements Harness authentication:
//! it only runs Harness's own sign-in, and passes the person's answer on
//! ([`sign_in`]).
pub mod direct;
pub mod egress;
pub mod engine;
pub mod follow;
pub mod gateway;
pub mod harness;
pub mod hermes_config;
pub mod hold;
pub mod make_try;
pub mod net_bridge;
pub mod now;
pub mod one_session;
pub mod openclaw_config;
pub mod progress;
pub mod protocol;
pub mod readiness;
pub mod run_cgroup;
pub mod run_token_file;
pub mod runtime;
pub mod session_index;
pub mod sign_in;
pub mod skill_call;
pub mod skill_keys;
pub mod skill_make;
pub mod skill_run;
pub mod skill_start;
pub mod skill_task;
pub mod start_check;
pub mod steps;
pub mod store;
pub mod think;
pub mod voice_ask;
pub mod watch_judge;
pub mod works;
