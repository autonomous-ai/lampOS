//! `pai-services`: the person's linked services on the lamp (Queue #4710).
//! V1's token connectors (Gmail, Google Calendar and Drive, Figma, GitHub,
//! Linear, Asana, Ahrefs, a Facebook Page) and its MCP ones (Slack,
//! monday.com, HubSpot, Amplitude) and Notion's, through `mcp.rs`, their
//! tokens kept by this one root process in `/var/lib/pai-services`, never
//! in a log, the journal, the bus, the conversation or the model.
//!
//! Two sockets: the admin one, which only `pai-cloud.service` may ask
//! (`set`, `remove`, `wipe`, `list`), and a tools folder for the voice
//! (`tools.json` and `call.sock`), which only `pai-voice.service` may call
//! (and, with `PAI_SKILL_READS=on`, `pai-skills.service`, for reads alone).
//! Reads go through an allow-list per service; writes take
//! two phases: a full read-back first,
//! then the one send it names. Off unless `PAI_SERVICES=on` (or `--enable`).
//! With `PAI_SKILL_WRITES=on` too, `pai-skills.service` may make a made
//! skill's one fixed write, approved at install ([`skill_writes`]). `pai-control.service` may read, or prepare a
//! write, for a skill's run under its grants (#6432). With
//! `PAI_SKILL_SECRETS=on`, an uploaded skill's keys given in the app are
//! kept here too, and `pai-tasks.service` may ask for a run's
//! ([`skill_secrets`]).
pub mod catalog;
pub mod mail;
pub mod mcp;
pub mod mcp_server;
pub mod net;
pub mod reads;
pub mod refresh;
pub mod run_calls;
pub mod serve;
pub mod skill_secrets;
pub mod skill_writes;
pub mod spoken;
pub mod store;
pub mod task_no_yes;
pub mod tools;
pub mod writes;

/// The switch for the linked services, on the voice, pai-cloud and this
/// program: each is off unless `on` (this program also with `--enable`).
pub const ENVIRONMENT: &str = "PAI_SERVICES";
/// The switch for a made skill's reads (#5288), read by this program,
/// `pai-skills`, its manage helper and the voice: off unless `on`. On,
/// `pai-skills.service` may call the tools' socket too, for `service_read`
/// alone.
pub const SKILL_READS_ENVIRONMENT: &str = "PAI_SKILL_READS";
/// The skill name a live ask's run carries (pai-control's token, this
/// program's run calls and the skills' write bounds): no skill folder is
/// ever named so, and [`skill_writes::skill_name_ok`] takes it.
pub const VOICE_ASK_SKILL: &str = "voice-ask";

/// The switch for the lamp's agent's connectors (Hermes's MCP server
/// `pai-services mcp`, [`mcp_server`]), read by pai-tasks, which adds
/// the server to Hermes's `mcp_servers` with it on and takes it out with it
/// off: off unless `on`. The server opens no door: a skill's run reaches
/// the services only through pai-control with its one-run token's
/// `<code>-read` / `<code>-write` grants.
pub const AGENT_SERVICES_ENVIRONMENT: &str = "PAI_AGENT_SERVICES";

/// Whether a switch is on, as `var` gives it.
pub fn on(var: Option<&str>) -> bool {
    var == Some("on")
}

/// Seconds since the epoch, now.
pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}
