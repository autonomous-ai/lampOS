//! The door on the network (docs/control.md, "The wire protocol"):
//! WebSocket over TLS at `/v1`, one JSON object per text frame, each frame
//! handed to the [`Door`] and its answers sent back in order. Lease changes
//! (a lapse, a conversation, a hand) go to every connection of the client
//! that held the lease.
//!
//! Frames are capped at [`FRAME_MAX`] (the Reviewer-lead's note on #3715:
//! `parse` itself has no cap), but a `pose` on the local door or an app's,
//! at [`POSE_FRAME_MAX`]. A connection says nothing within
//! [`HELLO_WITHIN`] of its welcome, or goes quiet for [`QUIET_MAX`], and it
//! is closed.
//!
//! The admin socket is the owner's side ([`admin`]): a pairing code with its
//! grants, a revoke, the list of paired computers. It is a Unix socket only
//! the door's own user may open; the app reaches it through the lamp's cloud
//! part (lamp-cloud's `control.code`, `control.clients` and `control.revoke`,
//! docs/cloud.md).

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, UnixListener};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use crate::action_reports::{self, Outgoing};
use lamp_ipc::actions_done::{Call, Reporter};
use lamp_msgs::{ActionCaller, ActionServer};

use crate::cert::Identity;
use crate::parts::Media;
use crate::protocol::{EventKind, Grant, Op};
use crate::session::{Door, Parts, SetGrantsRefused, event_of};
use crate::watch::{Out, Watch, phrases_in};

/// The largest frame a client may send, but a `pose` on a door that takes
/// one ([`POSE_FRAME_MAX`]).
pub const FRAME_MAX: usize = 64 * 1024;
/// The largest `pose` frame: room for its JPEG
/// (`protocol::POSE_JPEG_MAX_CHARS`, 200 KiB of base64) and its request.
/// Only from a computer that said hello on the lamp's own network, or an
/// app on the lamp: the remote door, the local agent's and the run sockets
/// take [`FRAME_MAX`] whole, and any other frame over [`FRAME_MAX`] closes
/// the connection (Heron's P2 on #7972: every op on every door was raised
/// to 256 KiB).
pub const POSE_FRAME_MAX: usize = 256 * 1024;

/// The largest frame a door's WebSocket reads: [`POSE_FRAME_MAX`] on a
/// door that takes a `pose` while poses are on (`LAMP_NPU=on`), else
/// [`FRAME_MAX`]: with the switch off every door stays at 64 KiB
/// (Fourteen's P3 on #7972).
pub fn transport_max(takes_pose: bool, poses_on: bool) -> usize {
    if takes_pose && poses_on {
        POSE_FRAME_MAX
    } else {
        FRAME_MAX
    }
}

/// Whether a text frame of `len` bytes is taken: any up to [`FRAME_MAX`];
/// past it, only a `pose` from a computer that said hello, on a door that
/// takes one, up to [`POSE_FRAME_MAX`].
pub fn frame_taken(len: usize, takes_pose: bool, said_hello: bool, text: &str) -> bool {
    if len <= FRAME_MAX {
        return true;
    }
    if !(takes_pose && said_hello && len <= POSE_FRAME_MAX) {
        return false;
    }
    #[derive(serde::Deserialize)]
    struct Named<'a> {
        #[serde(borrow)]
        op: Option<&'a str>,
    }
    serde_json::from_str::<Named>(text).is_ok_and(|named| named.op == Some("pose"))
}

/// What a frame over [`FRAME_MAX`] that is not a `pose` is told before
/// its connection closes.
pub const FRAME_TOO_BIG: &str = "frame over 64 KiB: only a pose may be larger (to 256 KiB), on the lamp's own network after hello";
/// What the close frame says when the app was removed.
pub const CLOSED_REMOVED: &str = "this app was removed";
/// What the close frame says when the owner revoked the computer.
pub const CLOSED_REVOKED: &str = "this computer was revoked by the owner";
/// What the close frame says when the owner changed the computer's grants (`set_grants`): it connects again
/// and reads its new grants at its next `hello`.
pub const CLOSED_GRANTS: &str = "grants changed by the owner";

/// Binary frames (camera frames, microphone blocks) queued for one
/// connection at most; past that one is dropped.
pub const FRAMES_QUEUED: usize = 4;
/// How long a new connection has to say `hello` (or `pair`).
pub const HELLO_WITHIN: Duration = Duration::from_secs(30);
/// How long a connection may say nothing before it is closed (an SDK's
/// lease renewals keep one open).
pub const QUIET_MAX: Duration = Duration::from_secs(120);
/// How long a new TCP connection has for its TLS and WebSocket handshakes
/// (the Reviewer-lead's P2 on #3778: a silent peer held a task and an fd for
/// good).
pub const HANDSHAKE_WITHIN: Duration = Duration::from_secs(10);
/// The most connections at once, from anyone. 128 (was 32, 3 Dec 2026) for
/// up to 128 paired computers ([`crate::pairing::CLIENTS_MAX`]): measured on
/// 3 Dec at idle, 128 TLS WebSocket connections held ~21.7 MB of lamp-control's
/// memory (about 170 kB each, one thread, nothing per connection but its
/// buffers).
pub const CONNECTIONS_MAX: usize = 128;
/// The most connections at once from one address. 16 (was 4, 3 Dec 2026,
/// the owner's decision): each OpenClaw run starts a `lamp-mcp` that stays
/// connected, and host apps reach the door as 127.0.0.1 through the
/// container's door relay, so a few runs held every place and a new SDK
/// connection failed its TLS with nothing logged.
pub const PER_PEER_MAX: usize = 16;
/// How often a refused address is said in the log: once a minute.
pub const REFUSED_LOG_EVERY: Duration = Duration::from_secs(60);
/// Whether `peer`'s refusal is logged now: the first one, and then once
/// every [`REFUSED_LOG_EVERY`], so a client that retries in a loop says one
/// line a minute, not thousands; the table keeps only the last minute's
/// addresses.
pub fn refusal_due(
    logged: &mut HashMap<std::net::IpAddr, Instant>,
    peer: std::net::IpAddr,
    now: Instant,
) -> bool {
    logged.retain(|_, at| now.saturating_duration_since(*at) < REFUSED_LOG_EVERY);
    match logged.get(&peer) {
        Some(_) => false,
        None => {
            logged.insert(peer, now);
            true
        }
    }
}
/// How long the door waits after an accept that failed (out of fds, say)
/// before it accepts again, never spinning.
pub const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// The door's bounds on connections, [`HANDSHAKE_WITHIN`],
/// [`CONNECTIONS_MAX`] and [`PER_PEER_MAX`] unless a test sets others.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub handshake: Duration,
    pub total: usize,
    pub per_peer: usize,
    /// [`QUIET_MAX`].
    pub quiet: Duration,
    /// [`HELLO_WITHIN`].
    pub hello: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            handshake: HANDSHAKE_WITHIN,
            total: CONNECTIONS_MAX,
            per_peer: PER_PEER_MAX,
            quiet: QUIET_MAX,
            hello: HELLO_WITHIN,
        }
    }
}

/// One connection's place in the door's count, given back when dropped.
struct Slot {
    shared: Arc<Shared>,
    peer: std::net::IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut peers = self.shared.peers.lock().expect("peers");
        if let Some(count) = peers.get_mut(&self.peer) {
            *count -= 1;
            if *count == 0 {
                peers.remove(&self.peer);
            }
        }
    }
}

/// How long the helper's change thread waits before asking again, after a
/// change the helper didn't answer: three tries in all, about a minute with
/// their waits, before the change is given up and journaled (Fourteen's P3
/// on #3910: a lost `off_pushed_by` would leave a revoked computer's skills
/// on).
pub const RETRY_AFTER: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(20)];

/// `request` told to the helper at `socket`, asked again after each of
/// [`RETRY_AFTER`] while it gives no answer; later changes wait, so the
/// order holds. An answer of any kind, a refusal included, is the helper's
/// word and is not asked again.
fn tell_until_answered(socket: &std::path::Path, request: &Value) -> bool {
    let mut waits = RETRY_AFTER.iter();
    loop {
        match crate::push::ask_helper(socket, request, crate::push::ASK_WAIT) {
            Ok(answer) => {
                eprintln!("lamp-control: told the helper {request}: {answer}");
                return true;
            }
            Err(error) => match waits.next() {
                Some(wait) => {
                    eprintln!(
                        "lamp-control: telling the helper {request}: {error}; again in {} s",
                        wait.as_secs()
                    );
                    std::thread::sleep(*wait);
                }
                // An unanswered ask may still have reached the helper (a
                // read that timed out after the write), so the journal says
                // it may be served; asking again is harmless, as each change
                // sets a computer's state (the Reviewer-lead's P3 on #4027).
                None => {
                    eprintln!(
                        "lamp-control: gave up telling the helper {request} after {} tries: {error}; it may still be served",
                        RETRY_AFTER.len() + 1
                    );
                    return false;
                }
            },
        }
    }
}

/// How often a ROS-style session looks whether its pairing or grants changed.
const ROS_WATCH: Duration = Duration::from_secs(1);
/// How often leases are checked for a lapse.
pub const LEASE_TICK: Duration = Duration::from_millis(250);

/// An open connection: its client, once hello'd, and its outbox.
struct Open {
    client: Option<String>,
    outbox: mpsc::UnboundedSender<Outgoing>,
    /// Its binary frames, camera pictures and microphone blocks, each with
    /// its kind, [`FRAMES_QUEUED`] at most: past that a frame is dropped,
    /// never queued, so a slow link never grows memory.
    frames: mpsc::Sender<(Media, Option<u64>, Vec<u8>)>,
    /// What it subscribed to, and its phrases, as its session says.
    events: BTreeSet<EventKind>,
    phrases: Vec<String>,
    /// Its client's grants, read at its hello.
    grants: BTreeSet<Grant>,
    /// Its newest `body.state` not yet sent, apart from the outbox: a
    /// newer one takes its place, so a stalled computer holds one, never a
    /// queue of 12.5 a second (the Reviewer-lead's P2 on #4564).
    body_state: watch::Sender<Option<Value>>,
}

/// What every connection shares.
pub struct Shared {
    /// One optional reporter for control.sock; other doors do not emit receipts.
    action_reporter: OnceLock<Reporter>,
    door: Mutex<Door>,
    parts: Mutex<Box<dyn Parts + Send>>,
    /// Each open connection's client (once hello'd) and its outbox.
    open: Mutex<HashMap<u64, Open>>,
    next: AtomicU64,
    /// The speaker, once the lamp has built it: each connection's binary
    /// messages go to it, never through the door's or the parts' locks.
    speaker: crate::speaker::Handle,
    started: Instant,
    /// How far tests have moved the door's clock on ([`Shared::move_clock_on`]).
    ahead_us: AtomicU64,
    pin: String,
    limits: Mutex<Limits>,
    /// Where the owner's yes for a skill is read, once the run socket is on:
    /// none, and no token is minted (`crate::runs`).
    yes: Mutex<Option<Arc<dyn crate::runs::SkillYes>>>,
    /// Open connections by address, handshakes included.
    peers: Mutex<HashMap<std::net::IpAddr, usize>>,
    /// When each address's refusal was last logged ([`refusal_due`]).
    refused_logged: Mutex<HashMap<std::net::IpAddr, Instant>>,
    /// The `ros` connections each pairing holds now (`crate::ros_door`).
    ros_places: crate::ros_door::Counts,
    /// What a ROS-style session runs on, set once at start (`set_ros_layer`):
    /// the feeds of the whole lamp, its bus and its service router.
    ros_layer: OnceLock<crate::ros_door::Layer>,
    /// The manage helper's socket, root's, which installs, lists and
    /// removes pushed skills (`crate::push`).
    manage: Mutex<Option<PathBuf>>,
    /// The apps' helper's socket, root's, which installs, lists and removes
    /// the apps computers pushed (`crate::app_push`).
    apps_manage: Mutex<Option<PathBuf>>,
    /// Where the owner's yeses to skills' tasks are kept (`--state-dir`,
    /// [`crate::task_yes`]): none, and the yes requests are refused.
    task_yes: Mutex<Option<PathBuf>>,
    /// The owner's yeses to apps and what lamp-control holds of them
    /// ([`crate::app_yes`]), in memory only.
    apps: Mutex<(crate::app_yes::Yeses, crate::app_yes::Live)>,
    /// Where the installed apps are (`crate::app_yes::APPS_DIR` unless the
    /// app socket was served from another place).
    apps_dir: Mutex<PathBuf>,
    /// Told when an app takes a turn the voice offered it (`apps/took`,
    /// [`crate::app_triggers`]): none until the bus side is started.
    took_sink: Mutex<Option<TookSink>>,
    /// Told when an app's tool call ends (`apps/called`,
    /// [`crate::app_calls`]): none unless `LAMP_APP_TOOLS` is on.
    called_sink: Mutex<Option<CalledSink>>,
    /// Whether apps are on, as the app socket reads it.
    apps_on: Mutex<fn() -> bool>,
    /// Whether `apps.remember` is on (`LAMP_APP_REMEMBER`), as the app
    /// socket reads it.
    remember_on: Mutex<fn() -> bool>,
    /// How an app's fact reaches the voice (`apps/remember`,
    /// [`crate::app_remember::start`]): none until the bus side is started.
    remember_sink: Mutex<Option<crate::app_remember::Sink>>,
    /// How an app's live context line reaches the voice (`apps/context`,
    /// [`crate::app_context::start`]): none until the bus side is started.
    context_sink: Mutex<Option<crate::app_context::Sink>>,
    /// Memory's forget socket, for a removed app's facts
    /// ([`crate::app_facts_forget::SOCKET`] unless a test says another).
    forget_socket: Mutex<PathBuf>,
    /// The kick of the thread that forgets removed apps' facts
    /// ([`crate::app_facts_forget::start`]): none until it is started.
    facts_forget: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    /// The `apps.remember` asks waiting for the voice's word
    /// (`apps/remembered`), by the door's own number for each.
    remember_waiting: Mutex<HashMap<u64, RememberWaiting>>,
    remember_next: AtomicU64,
    /// Whether the lamp is private, as an app's fact reads it: none set
    /// counts as private.
    private: Mutex<Option<crate::camera::Private>>,
    /// Whether computers beyond the lamp's own network may connect
    /// (`--remote on`): off unless given.
    remote: std::sync::atomic::AtomicBool,
    /// Whether a new pairing glows once on the ring (`LAMP_CONTROL_PAIR_CUE`):
    /// off unless the owner's unit sets it.
    pair_cue: std::sync::atomic::AtomicBool,
    /// Whether `pose` is on (`LAMP_NPU=on`): off, no door reads a frame
    /// over [`FRAME_MAX`].
    poses: std::sync::atomic::AtomicBool,
    /// Whether a cue is being shown right now: the one slot a cue takes, so a
    /// second pairing while one runs drops its cue and never queues it.
    cue_busy: std::sync::atomic::AtomicBool,
    /// Whether the door listens on the network: false while lamp-control serves only the owner's side
    /// and skill runs (`LAMP_CONTROL` not on, #6059). What `{"clients": true}` says as `listening`, so
    /// the app does not show "On" for a socket with no door behind it (#5299, the App Only E2E).
    listening: std::sync::atomic::AtomicBool,
    /// Why the lamp ended a connection (a revoke, a change of grants), by connection:
    /// said in the close frame, so the computer's SDK can log why it was cut off.
    close_reasons: Mutex<HashMap<u64, &'static str>>,
    /// Whether the camera's, the microphone's and the speaker's streams are usable on
    /// this lamp now (wired, and the owner's switch on): what `{"features": true}` says.
    features: Mutex<Features>,
    /// What the helper is told of pairings, one at a time in the door's
    /// order, by one thread started at the first (Reviewer-two on #3504: a
    /// late wider grant change must never be served after a newer narrower
    /// one).
    changes: Mutex<Option<std::sync::mpsc::Sender<Value>>>,
    /// The apps' helper's own queue of pairing changes, as `changes`.
    app_changes: Mutex<Option<std::sync::mpsc::Sender<Value>>>,
}

/// An `apps.remember` waiting for the voice's word: the app, the frame's id
/// and where its answer goes.
struct RememberWaiting {
    app: String,
    re: u64,
    outbox: mpsc::WeakUnboundedSender<Outgoing>,
}

/// What is told when an app takes a turn the voice offered it: the app and
/// the turn.
pub type TookSink = Arc<dyn Fn(&str, u64) + Send + Sync>;
/// How a call's end is told to the voice (`apps/called`, [`crate::app_calls`]).
pub type CalledSink = Arc<dyn Fn(&lamp_msgs::AppCalled) + Send + Sync>;

/// Whether the camera's, the microphone's and the speaker's streams are usable on
/// this lamp: wired to their parts, and for the microphone and the speaker the
/// owner's switch (`--microphone on`, `--speaker on`) is on. Not whether the ears
/// share their sound right now (they do on demand), so `true` means a stream is
/// allowed, not that one starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    pub camera: bool,
    pub microphone: bool,
    pub speaker: bool,
}

impl Shared {
    /// Inject the run door's reporter before serving it. False means its
    /// reporter was already chosen; no existing worker is replaced.
    pub fn set_action_reporter(&self, reporter: Reporter) -> bool {
        self.action_reporter.set(reporter).is_ok()
    }

    fn action_reporter(&self) -> &Reporter {
        self.action_reporter
            .get_or_init(|| Reporter::from_environment(ActionServer::Control))
    }

    /// The owner's yes for skills is read through `yes`: from now a one-run
    /// token can be minted (docs/control.md, "The run socket").
    pub fn set_skill_yes(&self, yes: Arc<dyn crate::runs::SkillYes>) {
        *self.yes.lock().expect("yes") = Some(yes);
    }

    /// `{"mint": {"skill", "run", "expires_in_ms"?}}` on the admin socket:
    /// lamp-control reads the owner's yes itself and names exactly its grants.
    /// A yes kept with no grant (a skill whose code uses nothing of the
    /// lamp's) mints a token that names none: its run may say hello and
    /// nothing that needs a grant. No yes, or one that no longer holds, is
    /// refused.
    ///
    /// A skill's mint with `"asked_aloud": true` (#8475, lamp-tasks' word
    /// from lamp-skills' hand-over of the voice's named call, on the admin
    /// socket no run reaches) marks the run so
    /// ([`crate::runs::Run::asked_aloud`]): its writes may then go with no
    /// yes, the voice's record naming the skill. Anything else marks none.
    ///
    /// `{"mint": {"ask": ["<code>-read", ...], "run", "expires_in_ms"?}}`
    /// instead: a live spoken ask lamp-tasks runs on the lamp's agent
    /// (`LAMP_SERVICES_TO_AGENT`), minted as the skill
    /// `lamp_services::VOICE_ASK_SKILL` for exactly the linked service
    /// grants asked ([`crate::runs::SkillYes::ask_grants`]), never another.
    ///
    /// `{"mint": {"try": ["speak", ...], "run", "expires_in_ms"?}}` instead
    /// (#8157): a make's tried run of a draft, minted as
    /// [`crate::task_yes::MAKE_TRY_SKILL`] for the draft's own grants
    /// ([`crate::runs::SkillYes::try_grants`]) and marked tried: its
    /// `service.write` is answered as if done and never sent.
    fn mint(&self, asked: &Value, now: u64) -> Value {
        if let Some(tried) = asked.get("try") {
            return self.mint_try(asked, tried, now);
        }
        let ask = match asked.get("ask") {
            None => None,
            Some(Value::Array(grants)) => {
                match grants.iter().map(Value::as_str).collect::<Option<Vec<_>>>() {
                    Some(grants) => Some(grants.into_iter().map(str::to_owned).collect::<Vec<_>>()),
                    None => return json!({"error": "mint: an ask's grants are text"}),
                }
            }
            Some(_) => return json!({"error": "mint: an ask is a list of grants"}),
        };
        let skill = match &ask {
            Some(_) if asked.get("skill").is_some() => {
                return json!({"error": "mint: an ask or a skill, not both"});
            }
            Some(_) => Some(crate::task_yes::VOICE_ASK_SKILL),
            None => asked["skill"].as_str(),
        };
        let (Some(skill), Some(run)) = (skill, asked["run"].as_str()) else {
            return json!({"error": "mint: a skill and a run, both text"});
        };
        if !crate::runs::plain(skill) || !crate::runs::plain(run) {
            return json!({"error": "mint: a skill and a run of plain characters, at most 64"});
        }
        let for_ms = match asked.get("expires_in_ms") {
            None | Some(Value::Null) => None,
            Some(value) => match value.as_u64() {
                Some(ms) if ms > 0 => Some(ms),
                _ => return json!({"error": "mint: expires_in_ms is a whole number above 0"}),
            },
        };
        let Some(yes) = self.yes.lock().expect("yes").clone() else {
            return json!({"error": "skill runs are off on this lamp"});
        };
        let grants = match &ask {
            Some(asked) => yes.ask_grants(asked),
            None => yes.grants(skill),
        };
        let grants = match grants {
            Ok(grants) => grants,
            Err(why) => return json!({"error": why}),
        };
        let fixed_write = if ask.is_some() {
            None
        } else {
            yes.fixed_write(skill)
        };
        let Some(token) = crate::runs::new_token(&ring::rand::SystemRandom::new()) else {
            return json!({"error": "no token could be made"});
        };
        // Minted for the owner's named ask (#8475): a skill's run alone.
        let asked_aloud = ask.is_none() && asked.get("asked_aloud") == Some(&json!(true));
        let minted = {
            let mut door = self.door.lock().expect("door");
            let minted = door.mint_run(&token, run, skill, grants, for_ms, now);
            if let (Some(write), true) = (&fixed_write, minted.is_ok()) {
                door.mark_fixed_write(run, write);
            }
            if asked_aloud && minted.is_ok() {
                door.mark_asked_aloud(run);
            }
            minted
        };
        let live = match minted {
            Ok(live) => live,
            Err(why) => {
                eprintln!("lamp-control: run {run} of skill {skill}: no token made: {why}");
                return json!({"error": why});
            }
        };
        // A token minted again for a run that had one: its old connections end.
        self.close_client(&live.client, crate::runs::CLOSED_AGAIN);
        let names = grant_names(&live.grants.iter().copied().collect::<Vec<_>>());
        let expires_in_ms = live.until_us.saturating_sub(now) / 1_000;
        eprintln!(
            "lamp-control: run {run} of skill {skill}: a token for [{names}], {} s{}",
            expires_in_ms / 1_000,
            if asked_aloud {
                ", the owner's named ask"
            } else {
                ""
            }
        );
        json!({"token": token, "run": run, "skill": skill, "grants": live.grants, "expires_in_ms": expires_in_ms})
    }

    /// [`Shared::mint`]'s tried run (#8157).
    fn mint_try(&self, asked: &Value, tried: &Value, now: u64) -> Value {
        if asked.get("skill").is_some() || asked.get("ask").is_some() {
            return json!({"error": "mint: a try alone, never with a skill or an ask"});
        }
        let Some(tried) = tried
            .as_array()
            .and_then(|grants| grants.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
        else {
            return json!({"error": "mint: a try is a list of grants, as text"});
        };
        let tried: Vec<String> = tried.into_iter().map(str::to_owned).collect();
        let Some(run) = asked["run"].as_str().filter(|run| crate::runs::plain(run)) else {
            return json!({"error": "mint: a run of plain characters, at most 64"});
        };
        let for_ms = match asked.get("expires_in_ms") {
            None | Some(Value::Null) => None,
            Some(value) => match value.as_u64() {
                Some(ms) if ms > 0 => Some(ms),
                _ => return json!({"error": "mint: expires_in_ms is a whole number above 0"}),
            },
        };
        let Some(yes) = self.yes.lock().expect("yes").clone() else {
            return json!({"error": "skill runs are off on this lamp"});
        };
        let grants = match yes.try_grants(&tried) {
            Ok(grants) => grants,
            Err(why) => return json!({"error": why}),
        };
        let Some(token) = crate::runs::new_token(&ring::rand::SystemRandom::new()) else {
            return json!({"error": "no token could be made"});
        };
        let skill = crate::task_yes::MAKE_TRY_SKILL;
        let minted = {
            let mut door = self.door.lock().expect("door");
            let minted = door.mint_run(&token, run, skill, grants, for_ms, now);
            if minted.is_ok() {
                door.mark_tried(run);
            }
            minted
        };
        let live = match minted {
            Ok(live) => live,
            Err(why) => return json!({"error": why}),
        };
        self.close_client(&live.client, crate::runs::CLOSED_AGAIN);
        let names = grant_names(&live.grants.iter().copied().collect::<Vec<_>>());
        let expires_in_ms = live.until_us.saturating_sub(now) / 1_000;
        eprintln!(
            "lamp-control: run {run}: a make's tried run, a token for [{names}], its writes stubbed"
        );
        json!({"token": token, "run": run, "skill": skill, "grants": live.grants, "expires_in_ms": expires_in_ms, "tried": true})
    }

    /// Ends a run: its connections close, what it asked for that still goes
    /// stops, as its `stop` would.
    fn end_run(&self, run: &str, serial: Option<u64>, now: u64, why: &str) -> bool {
        let ended = self.door.lock().expect("door").end_run(run, serial);
        let Some(ended) = ended else {
            return false;
        };
        self.parts.lock().expect("parts").gone(&ended.client, now);
        self.close_client(&ended.client, crate::runs::CLOSED_ENDED);
        eprintln!("lamp-control: run {run} of skill {}: {why}", ended.skill);
        true
    }

    /// Ends every run whose time has come.
    pub fn sweep_runs(&self) {
        let now = self.now_us();
        let ended = self.door.lock().expect("door").sweep_runs(now);
        for run in ended {
            let mut parts = self.parts.lock().expect("parts");
            parts.gone(&run.client, now);
            // Its said count is nobody's now.
            parts.said_take(&run.client);
            drop(parts);
            self.close_client(&run.client, crate::runs::CLOSED_ENDED);
            eprintln!(
                "lamp-control: run {} of skill {}: its time is up",
                run.run, run.skill
            );
        }
    }

    /// The local agent `user`'s record, made if the lamp had none; its id
    /// (`Door::ensure_local`).
    pub fn ensure_local(&self, user: &str, wall_s: u64) -> std::io::Result<String> {
        self.door.lock().expect("door").ensure_local(user, wall_s)
    }

    pub fn new(door: Door, parts: Box<dyn Parts + Send>, pin: String) -> Arc<Self> {
        Arc::new(Self {
            action_reporter: OnceLock::new(),
            door: Mutex::new(door),
            parts: Mutex::new(parts),
            open: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            speaker: Arc::default(),
            started: Instant::now(),
            ahead_us: AtomicU64::new(0),
            pin,
            limits: Mutex::new(Limits::default()),
            yes: Mutex::new(None),
            peers: Mutex::new(HashMap::new()),
            refused_logged: Mutex::new(HashMap::new()),
            ros_places: crate::ros_door::Counts::default(),
            ros_layer: OnceLock::new(),
            manage: Mutex::new(None),
            apps_manage: Mutex::new(None),
            task_yes: Mutex::new(None),
            apps: Mutex::default(),
            apps_dir: Mutex::new(PathBuf::from(crate::app_yes::APPS_DIR)),
            took_sink: Mutex::new(None),
            called_sink: Mutex::new(None),
            apps_on: Mutex::new(crate::app_yes::on),
            remember_on: Mutex::new(crate::app_remember::on),
            remember_sink: Mutex::new(None),
            context_sink: Mutex::new(None),
            forget_socket: Mutex::new(PathBuf::from(crate::app_facts_forget::SOCKET)),
            facts_forget: Mutex::new(None),
            remember_waiting: Mutex::new(HashMap::new()),
            remember_next: AtomicU64::new(1),
            private: Mutex::new(None),
            changes: Mutex::new(None),
            app_changes: Mutex::new(None),
            remote: std::sync::atomic::AtomicBool::new(false),
            pair_cue: std::sync::atomic::AtomicBool::new(false),
            poses: std::sync::atomic::AtomicBool::new(false),
            cue_busy: std::sync::atomic::AtomicBool::new(false),
            listening: std::sync::atomic::AtomicBool::new(false),
            close_reasons: Mutex::new(HashMap::new()),
            features: Mutex::new(Features::default()),
        })
    }

    /// The manage helper at `socket` for pushed skills.
    /// Lets computers beyond the lamp's own network connect too (`--remote
    /// on`), never to the camera or the microphone.
    pub fn set_remote(&self, remote: bool) {
        self.remote.store(remote, Ordering::Relaxed);
    }

    /// Lets a new pairing glow once on the ring (`LAMP_CONTROL_PAIR_CUE=on`).
    pub fn set_pair_cue(&self, on: bool) {
        self.pair_cue.store(on, Ordering::Relaxed);
    }

    /// Lets the local and app doors read a `pose`'s larger frame
    /// (`LAMP_NPU=on`); off, every door reads [`FRAME_MAX`] at most.
    pub fn set_poses(&self, on: bool) {
        self.poses.store(on, Ordering::Relaxed);
    }

    fn poses(&self) -> bool {
        self.poses.load(Ordering::Relaxed)
    }

    /// Shows the pairing cue, off the connection's task: never waited for, so a
    /// pairing's reply and the next frame never depend on the ring. One cue
    /// at a time: a pairing that comes while one is shown drops its own.
    fn show_pair_cue(self: &Arc<Self>) {
        if !self.pair_cue.load(Ordering::Relaxed) || self.cue_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let shared = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            shared.parts.lock().expect("parts").pair_cue();
            shared.cue_busy.store(false, Ordering::Release);
        });
    }

    /// That the door listens on the network (said once at start, when it is bound).
    pub fn set_listening(&self, listening: bool) {
        self.listening.store(listening, Ordering::Relaxed);
    }

    /// What streams this lamp can serve now, for the app's grants screen.
    pub fn set_features(&self, features: Features) {
        *self.features.lock().expect("features") = features;
    }

    pub fn set_manage_socket(&self, socket: PathBuf) {
        *self.manage.lock().expect("manage") = Some(socket);
    }

    /// The apps' helper's socket, for `app.push`, `app.list` and `app.remove`.
    pub fn set_apps_manage_socket(&self, socket: PathBuf) {
        *self.apps_manage.lock().expect("apps_manage") = Some(socket);
    }

    /// The folder the owner's yeses to skills' tasks are kept in
    /// ([`crate::task_yes`], lamp-control's `--state-dir`).
    pub fn set_task_yes_folder(&self, folder: PathBuf) {
        *self.task_yes.lock().expect("task_yes") = Some(folder);
    }

    /// `ask` of the manage helper off the door's lock and the runtime's
    /// thread; its answer goes to `outbox`, the asking connection's.
    fn ask_helper(
        self: &Arc<Self>,
        ask: crate::push::Ask,
        outbox: mpsc::WeakUnboundedSender<Outgoing>,
        receipt: Option<Call>,
    ) {
        let shared = self.clone();
        tokio::task::spawn_blocking(move || {
            if ask.kind.of_apps() {
                shared.ask_apps_helper(ask, outbox, receipt);
                return;
            }
            let socket = shared.manage.lock().expect("manage").clone();
            let answer = match socket {
                Some(socket) => crate::push::ask_helper(&socket, &ask.request, ask.wait()),
                None => Err("no manage socket given".to_owned()),
            };
            // The moves of the package an install took, read before the door
            // deletes it, and kept for `play` before the answer is sent; the
            // moves of a skill removed are deleted. Off the door's lock: a
            // file or two.
            let folders = {
                let door = shared.door.lock().expect("door");
                door.moves_folder().zip(door.pushed_package())
            };
            let helper_done = answer.as_ref().is_ok_and(|said| said.get("done").is_some());
            let mut found = None;
            if let (Some((folder, package)), true) = (&folders, helper_done) {
                let store = crate::pushed_moves::Moves::new(folder.clone());
                match ask.kind {
                    crate::push::AskKind::Install => {
                        found = std::fs::read(package).ok().and_then(|bytes| {
                            crate::pushed_moves::found_in(&bytes, &lamp_body::moves::check)
                                .map_err(|why| {
                                    eprintln!("lamp-control: skill.push: its moves: {why}")
                                })
                                .ok()
                        });
                        // Kept under the door's lock and only while the pairing is the
                        // one the install was asked under: a revoke in between has
                        // deleted the computer's folder, and keeping would write it
                        // back (nine's P2 on #6039). A file or two, a few ms.
                        if let Some(moves) = found.take() {
                            let door = shared.door.lock().expect("door");
                            if door.rev_of(&ask.client) != ask.rev {
                                eprintln!(
                                    "lamp-control: skill.push: its moves not kept: the pairing changed"
                                );
                            } else {
                                if let Err(error) = store.keep(&ask.client, &moves) {
                                    eprintln!(
                                        "lamp-control: skill.push: keeping its moves: {error}"
                                    );
                                }
                                found = Some(moves);
                            }
                        }
                    }
                    crate::push::AskKind::Remove => {
                        if let Some(name) = ask.request["remove_pushed"]["name"].as_str() {
                            store.remove_skill(&ask.client, name);
                        }
                    }
                    _ => {}
                }
            }
            // A pairing changed while the install was with the helper: its
            // change may have been served first, so the door tells it
            // again now, after the install (Fourteen's P2 on #3910).
            {
                let mut door = shared.door.lock().expect("door");
                match ask.kind {
                    crate::push::AskKind::Install => door.push_installed(&ask.client, ask.rev),
                    _ => door.helper_answered(&ask.client),
                }
            }
            shared.tell_helper();
            if let Some(outbox) = outbox.upgrade() {
                let mut reply = ask.answer(answer);
                if reply["ok"] == true
                    && let Some(found) = &found
                {
                    reply["moves"] = found.told();
                }
                let _ = outbox.send(Outgoing {
                    value: reply,
                    receipt,
                });
            }
        });
    }

    /// `ask` of the apps' helper, on a blocking thread: an `app.push`'s
    /// staged file is removed once answered (the helper read it once), and
    /// another push may begin; a pushed app that went on is said aloud in one
    /// line, with its undo (the first builder on #7570).
    fn ask_apps_helper(
        &self,
        ask: crate::push::Ask,
        outbox: mpsc::WeakUnboundedSender<Outgoing>,
        receipt: Option<Call>,
    ) {
        let socket = self.apps_manage.lock().expect("apps_manage").clone();
        let answer = match socket {
            Some(socket) => crate::push::ask_helper(&socket, &ask.request, ask.wait()),
            None => Err("no apps manage socket given".to_owned()),
        };
        let reply = ask.answer(answer);
        {
            let mut door = self.door.lock().expect("door");
            match ask.kind {
                crate::push::AskKind::AppInstall => door.app_push_installed(&ask.client, ask.rev),
                _ => door.helper_answered(&ask.client),
            }
        }
        if ask.kind == crate::push::AskKind::AppInstall {
            if let Some(path) = ask.request["install_pushed"]["path"].as_str() {
                match std::fs::remove_file(path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        eprintln!("lamp-control: app.push: removing the staged package: {error}");
                    }
                    _ => {}
                }
            }
            if reply["ok"] == true {
                let app = &reply["app"];
                eprintln!(
                    "lamp-control: app.push: {} {} installed from {}",
                    app["name"].as_str().unwrap_or_default(),
                    app["version"].as_str().unwrap_or_default(),
                    ask.client
                );
                let title = app["title"].as_str().unwrap_or_default();
                let said = self.parts.lock().expect("parts").act(
                    PIN_SPEAKER,
                    0,
                    &Op::Say {
                        text: crate::app_push::said_on(title, app["net"] == true),
                        rephrase: None,
                    },
                    self.now_us(),
                );
                if let Err(error) = said {
                    eprintln!(
                        "lamp-control: app.push: the line was not said: {}",
                        error.why
                    );
                }
            }
        }
        if let Some(outbox) = outbox.upgrade() {
            let _ = outbox.send(Outgoing {
                value: reply,
                receipt,
            });
        }
    }

    /// A reply the part gives later (the voice's to a `turn.end` or a
    /// `listen.set`), waited for off the door's lock and the runtime's
    /// thread; it goes to `outbox`, the asking connection's, and the
    /// journal says how it ended.
    fn answer_later(
        self: &Arc<Self>,
        later: crate::session::Later,
        outbox: mpsc::WeakUnboundedSender<Outgoing>,
        receipt: Option<Call>,
    ) {
        let shared = self.clone();
        tokio::task::spawn_blocking(move || {
            let (client, op) = (later.client.clone(), later.op);
            let reply = later.reply();
            let now = shared.now_us();
            shared
                .door
                .lock()
                .expect("door")
                .journal_answer(&client, op, &reply, now);
            if let Some(outbox) = outbox.upgrade() {
                let _ = outbox.send(Outgoing {
                    value: reply,
                    receipt,
                });
            }
        });
    }

    /// The door's pairing changes for the manage helper (a computer's
    /// pushed skills off, or held to new grants), sent in order by one
    /// thread; each answer said in the journal, as nobody waits for it. The
    /// apps' helper is told its own the same way ([`Shared::tell_apps_helper`]).
    fn tell_helper(&self) {
        self.tell_skills_helper();
        self.tell_apps_helper(Vec::new());
    }

    /// The changes the apps' helper is still owed from before this start
    /// ([`crate::apps_owed`]: a revoke or a narrowed pairing it never
    /// answered, a restart in between), told first, in order.
    pub fn tell_owed_app_changes(&self) {
        let owed = {
            let door = self.door.lock().expect("door");
            door.apps_owed().map(crate::apps_owed::owed)
        };
        if let Some(owed) = owed
            && !owed.is_empty()
        {
            eprintln!(
                "lamp-control: telling the apps' helper {} change(s) owed from before",
                owed.len()
            );
            self.tell_apps_helper(owed);
        }
    }

    /// `first`, then the door's pairing changes for the apps' helper (a
    /// computer's pushed apps stopped, or held to new grants), sent in order
    /// by one thread of their own; each let go of on disk once answered.
    fn tell_apps_helper(&self, first: Vec<Value>) {
        let mut queue = self.app_changes.lock().expect("app_changes");
        let (changes, owed) = {
            let mut door = self.door.lock().expect("door");
            let mut changes = first;
            changes.extend(door.take_app_changes());
            (changes, door.apps_owed().map(Path::to_path_buf))
        };
        if changes.is_empty() {
            return;
        }
        let Some(socket) = self.apps_manage.lock().expect("apps_manage").clone() else {
            return;
        };
        let sender = queue.get_or_insert_with(|| {
            let (sender, received) = std::sync::mpsc::channel::<Value>();
            std::thread::spawn(move || {
                for request in received {
                    if tell_until_answered(&socket, &request)
                        && let Some(owed) = &owed
                    {
                        crate::apps_owed::answered(owed, &request);
                    }
                }
            });
            sender
        });
        for change in changes {
            let _ = sender.send(change);
        }
    }

    fn tell_skills_helper(&self) {
        // The queue's lock first, then the door's: two threads (an install's
        // answer, a pair or a revoke) can't each take a batch and send them
        // reversed (Reviewer-two's P3 on #3910).
        let mut queue = self.changes.lock().expect("changes");
        let changes = self.door.lock().expect("door").take_helper_changes();
        if changes.is_empty() {
            return;
        }
        let Some(socket) = self.manage.lock().expect("manage").clone() else {
            return;
        };
        let sender = queue.get_or_insert_with(|| {
            let (sender, received) = std::sync::mpsc::channel::<Value>();
            std::thread::spawn(move || {
                for request in received {
                    let _ = tell_until_answered(&socket, &request);
                }
            });
            sender
        });
        for change in changes {
            let _ = sender.send(change);
        }
    }

    /// Other bounds on connections, for tests.
    pub fn set_limits(&self, limits: Limits) {
        *self.limits.lock().expect("limits") = limits;
    }

    /// A place for a connection from `peer`, if the door has one: none past
    /// the total or the address's own bound.
    fn admit(self: &Arc<Self>, peer: std::net::IpAddr) -> Option<Slot> {
        let limits = *self.limits.lock().expect("limits");
        let mut peers = self.peers.lock().expect("peers");
        let total: usize = peers.values().sum();
        let mine = peers.get(&peer).copied().unwrap_or(0);
        if total >= limits.total || mine >= limits.per_peer {
            drop(peers);
            let mut logged = self.refused_logged.lock().expect("refused_logged");
            if refusal_due(&mut logged, peer, Instant::now()) {
                if mine >= limits.per_peer {
                    eprintln!(
                        "lamp-control: connections from {peer} at the limit ({})",
                        limits.per_peer
                    );
                } else {
                    eprintln!("lamp-control: connections at the limit ({})", limits.total);
                }
            }
            return None;
        }
        *peers.entry(peer).or_default() += 1;
        Some(Slot {
            shared: self.clone(),
            peer,
        })
    }

    /// As [`Shared::new`], with parts made knowing where their later events
    /// go (a `say`'s `done`): to every connection of the client named.
    pub fn new_with(
        door: Door,
        pin: String,
        parts: impl FnOnce(crate::parts::Events) -> Box<dyn Parts + Send>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|shared: &std::sync::Weak<Self>| {
            let shared = shared.clone();
            let events: crate::parts::Events = Arc::new(move |client: &str, event: Value| {
                if let Some(shared) = shared.upgrade() {
                    shared.send_to(client, event);
                }
            });
            Self {
                action_reporter: OnceLock::new(),
                door: Mutex::new(door),
                parts: Mutex::new(parts(events)),
                open: Mutex::new(HashMap::new()),
                next: AtomicU64::new(1),
                speaker: Arc::default(),
                started: Instant::now(),
                ahead_us: AtomicU64::new(0),
                pin,
                limits: Mutex::new(Limits::default()),
                yes: Mutex::new(None),
                peers: Mutex::new(HashMap::new()),
                refused_logged: Mutex::new(HashMap::new()),
                ros_places: crate::ros_door::Counts::default(),
                ros_layer: OnceLock::new(),
                manage: Mutex::new(None),
                apps_manage: Mutex::new(None),
                task_yes: Mutex::new(None),
                apps: Mutex::default(),
                apps_dir: Mutex::new(PathBuf::from(crate::app_yes::APPS_DIR)),
                took_sink: Mutex::new(None),
                called_sink: Mutex::new(None),
                apps_on: Mutex::new(crate::app_yes::on),
                remember_on: Mutex::new(crate::app_remember::on),
                remember_sink: Mutex::new(None),
                context_sink: Mutex::new(None),
                forget_socket: Mutex::new(PathBuf::from(crate::app_facts_forget::SOCKET)),
                facts_forget: Mutex::new(None),
                remember_waiting: Mutex::new(HashMap::new()),
                remember_next: AtomicU64::new(1),
                private: Mutex::new(None),
                changes: Mutex::new(None),
                app_changes: Mutex::new(None),
                remote: std::sync::atomic::AtomicBool::new(false),
                pair_cue: std::sync::atomic::AtomicBool::new(false),
                poses: std::sync::atomic::AtomicBool::new(false),
                cue_busy: std::sync::atomic::AtomicBool::new(false),
                listening: std::sync::atomic::AtomicBool::new(false),
                close_reasons: Mutex::new(HashMap::new()),
                features: Mutex::new(Features::default()),
            }
        })
    }

    /// Events for a client's later answers, as `parts` are given them: the
    /// body lease's `done` for a `look` (`crate::body_lease::hold`).
    pub fn events(self: &Arc<Self>) -> crate::parts::Events {
        let shared = Arc::downgrade(self);
        Arc::new(move |client: &str, event: Value| {
            if let Some(shared) = shared.upgrade() {
                shared.send_to(client, event);
            }
        })
    }

    /// Sends a binary frame of `media` to every connection of `client` that
    /// holds its grant: dropped for one whose queue is full, never waited
    /// for. Whether every one, and at least one, took it.
    fn send_binary_to(&self, client: &str, media: Media, turn: Option<u64>, frame: &[u8]) -> bool {
        let mut taken = None;
        for open in self.open.lock().expect("open").values() {
            if open.client.as_deref() == Some(client) && open.grants.contains(&media.grant()) {
                let took = open.frames.try_send((media, turn, frame.to_vec())).is_ok();
                taken = Some(taken.unwrap_or(true) && took);
            }
        }
        taken.unwrap_or(false)
    }

    /// Binary frames for a client (`crate::camera`'s fast stream,
    /// `crate::microphone`'s blocks).
    /// Gives the speaker the lamp built, once: from then on a connection's
    /// binary messages reach its stream.
    pub fn set_speaker(&self, speaker: Arc<crate::speaker::Speaker>) {
        let _ = self.speaker.set(speaker);
    }

    pub fn binary(self: &Arc<Self>) -> crate::parts::Binary {
        let shared = Arc::downgrade(self);
        Arc::new(
            move |client: &str, media: Media, turn: Option<u64>, frame: &[u8]| {
                shared
                    .upgrade()
                    .is_some_and(|shared| shared.send_binary_to(client, media, turn, frame))
            },
        )
    }

    /// Whether `event` may still go out on connection `id`: anything but a
    /// task's news, or a task's news to a connection still open that holds
    /// `agent` now and subscribed to it.
    fn task_news_may_go(&self, id: u64, event: &Value) -> bool {
        let Some(kind) = serde_json::from_value::<EventKind>(event["ev"].clone())
            .ok()
            .filter(|kind| matches!(kind, EventKind::TaskProgress | EventKind::TaskDone))
        else {
            return true;
        };
        self.open
            .lock()
            .expect("open")
            .get(&id)
            .is_some_and(|open| {
                kind.needs().is_none_or(|grant| grant.held_in(&open.grants))
                    && open.events.contains(&kind)
            })
    }

    fn send_to(&self, client: &str, mut event: Value) {
        // An action's end for one connection (`motion_done`'s
        // [`crate::motion_done::CONNECTION`]): to that connection alone,
        // the tag taken off, so another program of the same computer, with
        // its own request numbers, never takes it as its own.
        let only = event
            .as_object_mut()
            .and_then(|fields| fields.remove(crate::motion_done::CONNECTION))
            .and_then(|connection| connection.as_u64());
        // A task's news (`task.progress`, `task.done`) is its owner's alone
        // and, as every event from the bus, only to a connection that holds
        // its grant now and subscribed to it (the Reviewer's P2 on #9130):
        // a computer whose `agent` went, or that never asked, hears nothing.
        let owned = serde_json::from_value::<EventKind>(event["ev"].clone())
            .ok()
            .filter(|kind| matches!(kind, EventKind::TaskProgress | EventKind::TaskDone));
        for (id, open) in self.open.lock().expect("open").iter() {
            if open.client.as_deref() == Some(client)
                && only.is_none_or(|only| only == *id)
                && owned.is_none_or(|kind| {
                    kind.needs().is_none_or(|grant| grant.held_in(&open.grants))
                        && open.events.contains(&kind)
                })
            {
                let _ = open.outbox.send(event.clone().into());
            }
        }
        // A stream's end is in the journal with its why, as its start was
        // (Thirteen's P3 on #4521): the camera's and the microphone's.
        if let Some(ev @ ("camera.ended" | "microphone.ended" | "speaker.ended")) =
            event["ev"].as_str()
        {
            let why = event["why"].as_str().unwrap_or("ended");
            let now = self.now_us();
            self.door
                .lock()
                .expect("door")
                .journal_event(client, &format!("{ev} ({why})"), now);
        }
    }

    fn now_us(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_micros())
            .unwrap_or(u64::MAX)
            .saturating_add(self.ahead_us.load(Ordering::Relaxed))
    }

    /// For tests: the door's clock moves on by `by`, as if that long had
    /// passed, so a test of "one pairing try a second" need not sleep it
    /// (#1806). Every rule that reads the clock is unchanged, and it only
    /// moves forward. Nothing in the product calls it.
    pub fn move_clock_on(&self, by: Duration) {
        let by = u64::try_from(by.as_micros()).unwrap_or(u64::MAX);
        self.ahead_us.fetch_add(by, Ordering::Relaxed);
    }

    /// The client holding the protocol's `body` lease now, if any: the door
    /// then holds the body's own (`crate::body_lease`).
    pub fn body_holder(&self) -> Option<String> {
        let now = self.now_us();
        self.door
            .lock()
            .expect("door")
            .leases()
            .holder(crate::protocol::Part::Body, now)
            .map(str::to_owned)
    }

    /// The `body` lease held now, by its id: a look asked under one is
    /// never sent under another (the Reviewer-lead's P3 on #4023).
    pub fn body_lease(&self) -> Option<String> {
        let now = self.now_us();
        self.door
            .lock()
            .expect("door")
            .leases()
            .holding(crate::protocol::Part::Body, now)
            .map(str::to_owned)
    }

    /// What the bus said, handed on: each event to every connection that
    /// subscribed to it and holds its grant; words heard only as the
    /// phrases each connection listens for, never the words; the lamp's own
    /// lease signals to the leases (docs/control.md, "Events").
    pub fn deliver(&self, outs: Vec<Out>) {
        let now = self.now_us();
        let at = rfc3339_utc(std::time::SystemTime::now());
        for out in outs {
            match out {
                Out::Event(kind, fields) => {
                    let mut event = fields;
                    event["ev"] = serde_json::to_value(kind).unwrap_or_default();
                    event["at"] = Value::String(at.clone());
                    let mut sent = Vec::new();
                    for open in self.open.lock().expect("open").values() {
                        let granted = kind.needs().is_none_or(|grant| grant.held_in(&open.grants));
                        if open.client.is_none() || !granted || !open.events.contains(&kind) {
                            continue;
                        }
                        if kind == EventKind::BodyState {
                            open.body_state.send_replace(Some(event.clone()));
                        } else if open.outbox.send(event.clone().into()).is_ok()
                            && let Some(client) = &open.client
                        {
                            sent.push(client.clone());
                        }
                    }
                    // `body.state` is never journaled: at 12.5 a second it
                    // would spend each computer's lines a second on itself
                    // and leave its commands out (the Reviewer-lead's P2 on
                    // #4564).
                    self.journal_events(&sent, &event["ev"], now);
                }
                Out::Heard(text) => {
                    let mut heard = Vec::new();
                    // Counted, never the words (ten's phrase.heard finding on
                    // lamp-75c9, 9 Nov): how many computers listen for phrases
                    // and with how many phrases between them, and how many
                    // phrases were told in this line.
                    let mut listening = 0usize;
                    let mut phrases = 0usize;
                    for open in self.open.lock().expect("open").values() {
                        if open.client.is_none()
                            || !open.grants.contains(&Grant::Hear)
                            || !open.events.contains(&EventKind::PhraseHeard)
                        {
                            continue;
                        }
                        listening += 1;
                        phrases += open.phrases.len();
                        for phrase in phrases_in(&text, &open.phrases) {
                            if open.outbox.send(serde_json::json!({"ev": "phrase.heard", "at": at, "phrase": phrase}).into()).is_ok()
                                && let Some(client) = &open.client
                            {
                                heard.push(client.clone());
                            }
                        }
                    }
                    eprintln!(
                        "lamp-control: a finished line heard ({} words): {listening} listening for {phrases} phrases, {} told",
                        crate::protocol::phrase_words(&text).len(),
                        heard.len()
                    );
                    // The kind alone: never the phrase, nor what was said.
                    self.journal_events(&heard, &serde_json::json!("phrase.heard"), now);
                }
                Out::Said { fields, to } => {
                    let mut event = fields;
                    event["ev"] = serde_json::json!("lamp.said");
                    event["at"] = Value::String(at.clone());
                    let mut sent = Vec::new();
                    for open in self.open.lock().expect("open").values() {
                        let Some(client) = &open.client else {
                            continue;
                        };
                        let mine = match &to {
                            crate::watch::SaidTo::Everyone => true,
                            crate::watch::SaidTo::Client(id) => id == client,
                        };
                        if !mine
                            || !open.grants.contains(&Grant::Speech)
                            || !open.events.contains(&EventKind::LampSaid)
                        {
                            continue;
                        }
                        if open.outbox.send(event.clone().into()).is_ok() {
                            sent.push(client.clone());
                        }
                    }
                    // The kind alone: never what was said.
                    self.journal_events(&sent, &event["ev"], now);
                }
                Out::Suspend(part, why) => {
                    let changes = self
                        .door
                        .lock()
                        .expect("door")
                        .leases()
                        .suspend(part, why, now);
                    self.tell(changes);
                }
                Out::Resume => {
                    let changes = self.door.lock().expect("door").leases().resume(now);
                    self.tell(changes);
                }
                Out::Lose(part, why) => {
                    let changes = self
                        .door
                        .lock()
                        .expect("door")
                        .leases()
                        .lose(part, why, now);
                    self.tell(changes);
                }
            }
        }
    }

    /// Each event sent, by kind and computer (docs/control.md, "The
    /// journal"), once the connections' lock is let go.
    fn journal_events(&self, clients: &[String], kind: &Value, now_us: u64) {
        if clients.is_empty() {
            return;
        }
        let kind = kind.as_str().unwrap_or("event");
        let mut door = self.door.lock().expect("door");
        for client in clients {
            door.journal_event(client, kind, now_us);
        }
    }

    /// Sends each lease change to every connection of its client.
    fn tell(&self, changes: Vec<crate::lease::Change>) {
        if changes.is_empty() {
            return;
        }
        {
            let now = self.now_us();
            let mut door = self.door.lock().expect("door");
            for change in &changes {
                door.journal_lease(change, now);
            }
        }
        let open = self.open.lock().expect("open");
        for change in changes {
            for each in open.values() {
                if each.client.as_deref() == Some(change.client.as_str()) {
                    let _ = each.outbox.send(event_of(&change).into());
                }
            }
        }
    }

    /// Closes every connection of `client` at once, a listener's included:
    /// dropping its outbox ends the connection once what's queued (its
    /// leases' `lost`) is sent (harness-reviewer's P2 on #3778).
    /// The triggers of the apps running now ([`crate::app_triggers`]): each
    /// running app's manifest triggers, apps with none left out.
    pub fn running_triggers(&self) -> lamp_msgs::AppTriggers {
        let running = self.apps.lock().expect("apps").1.running();
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        crate::app_triggers::list_of(&apps_dir, &running)
    }

    /// The apps running now, each with when its session began
    /// ([`crate::app_tools`]), and where the installed apps are.
    /// The phrases app `app`'s connections listen for, as a finished line
    /// is told them (`Out::Heard`: the `hear` grant and `phrase.heard`
    /// subscribed), each once, at most [`lamp_msgs::MOST_PHRASES`]: told on
    /// `apps/tools` so the voice offers none of the app's tools in a line
    /// told to it (#8386).
    pub fn listened_phrases(&self, app: &str) -> Vec<String> {
        let client = crate::app_socket::app_client(app);
        let mut phrases: Vec<String> = Vec::new();
        for open in self.open.lock().expect("open").values() {
            if open.client.as_deref() != Some(client.as_str())
                || !open.grants.contains(&Grant::Hear)
                || !open.events.contains(&EventKind::PhraseHeard)
            {
                continue;
            }
            for phrase in &open.phrases {
                if phrases.len() < lamp_msgs::MOST_PHRASES && !phrases.contains(phrase) {
                    phrases.push(phrase.clone());
                }
            }
        }
        phrases
    }

    pub fn running_since(&self) -> (Vec<(String, u64)>, std::path::PathBuf) {
        let running = self.apps.lock().expect("apps").1.running_since();
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        (running, apps_dir)
    }

    /// The help of every installed app with one, started or not
    /// ([`crate::app_triggers::helps_of`], #7415).
    pub fn installed_help(&self) -> lamp_msgs::AppHelps {
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        crate::app_triggers::helps_of(&apps_dir)
    }

    /// Every installed app, started or not, with its title and summary
    /// ([`crate::app_triggers::installed_of`], `apps/installed`).
    pub fn installed_apps(&self) -> lamp_msgs::app_installed::InstalledApps {
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        crate::app_triggers::installed_of(&apps_dir)
    }

    /// The voice holds a line that says `trigger` of app `app`
    /// (`apps/trigger`): offered to the app's sockets, as `app.trigger`, only
    /// when apps are on, the app is running and the manifest's triggers
    /// include exactly these words. True when it was offered.
    pub fn offer_trigger(&self, said: &lamp_msgs::AppTrigger) -> bool {
        if !(*self.apps_on.lock().expect("apps_on"))() {
            return false;
        }
        // The voice's own contract: the phrase is the manifest's trigger
        // words, never the line around them.
        if said.phrase != said.trigger {
            return false;
        }
        // The manifest is read before the apps' lock is taken, not under it.
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        let named = crate::app_yes::installed(&apps_dir, &said.app)
            .is_some_and(|manifest| manifest.triggers.contains(&said.trigger));
        if !named {
            return false;
        }
        {
            let mut apps = self.apps.lock().expect("apps");
            if !apps.1.is_running(&said.app) {
                return false;
            }
            // Not recorded: not sent, so no answer of the app goes uncounted.
            if !apps
                .1
                .offer(&said.app, said.turn, std::time::Instant::now())
            {
                return false;
            }
        }
        self.tell_client(
            &crate::app_socket::app_client(&said.app),
            &crate::app_socket::trigger_event(said.turn, &said.trigger, &said.phrase),
        );
        true
    }

    /// A finished turn's record (`voice/turn_record`, #8726) is told, as
    /// `turns.finished`, to every running app whose manifest holds `turns`,
    /// and to no other. Nothing is told with the apps off. How many were told.
    pub fn offer_turn(&self, record: &lamp_msgs::doctor::TurnRecord) -> usize {
        if !(*self.apps_on.lock().expect("apps_on"))() {
            return 0;
        }
        let apps_dir = self.apps_dir.lock().expect("apps_dir").clone();
        let running = self.apps.lock().expect("apps").1.running();
        let event = crate::app_turns::turn_event(record);
        let mut told = 0;
        for name in running {
            let holds = crate::app_yes::installed(&apps_dir, &name).is_some_and(|manifest| {
                manifest
                    .grants
                    .iter()
                    .any(|grant| grant == lamp_skills::app_package::TURNS_GRANT)
            });
            if holds {
                self.tell_client(&crate::app_socket::app_client(&name), &event);
                told += 1;
            }
        }
        told
    }

    /// The turns apps took, told to the voice by the sink (after the apps'
    /// lock is let go).
    fn tell_took(&self, took: Vec<(String, u64)>) {
        if took.is_empty() {
            return;
        }
        if let Some(sink) = self.took_sink.lock().expect("took_sink").clone() {
            for (app, turn) in took {
                sink(&app, turn);
            }
        }
    }

    /// How a turn an app took is told to the voice (`apps/took`).
    pub fn set_took_sink(&self, sink: TookSink) {
        *self.took_sink.lock().expect("took_sink") = Some(sink);
    }

    /// How an app's call's end is told to the voice (`apps/called`).
    pub fn set_called_sink(&self, sink: CalledSink) {
        *self.called_sink.lock().expect("called_sink") = Some(sink);
    }

    /// The calls ended, told to the voice by the sink (after the apps' lock
    /// is let go), each with its journal line (Twelve's P3 4 on #8496).
    fn tell_called(&self, called: Vec<lamp_msgs::AppCalled>) {
        if called.is_empty() {
            return;
        }
        for each in &called {
            eprintln!(
                "lamp-control: app {}: call {}: {}",
                each.app,
                each.call,
                crate::app_calls::outcome(each)
            );
        }
        if let Some(sink) = self.called_sink.lock().expect("called_sink").clone() {
            for each in &called {
                sink(each);
            }
        }
    }

    /// The voice's call `call` (`apps/call`) at `now`, `listed` when the
    /// newest `apps/tools` has its tool: sent to the app's socket as
    /// `app.call`, or ended at once with the lamp's word, told to the voice
    /// (`not running`, `unknown tool`, `busy`). The call already in flight
    /// sent again is [`crate::app_yes::ALREADY`]: neither sent nor ended.
    pub fn send_call(
        &self,
        call: &lamp_msgs::AppCall,
        listed: bool,
        now: std::time::Instant,
    ) -> Result<(), &'static str> {
        let begun = if !(*self.apps_on.lock().expect("apps_on"))() {
            Err("not running")
        } else {
            let mut apps = self.apps.lock().expect("apps");
            if !apps.1.is_running(&call.app) {
                Err("not running")
            } else if !listed {
                Err("unknown tool")
            } else {
                apps.1.begin_call(&call.app, &call.call, now)
            }
        };
        match begun {
            Ok(()) => self.tell_client(
                &crate::app_socket::app_client(&call.app),
                &crate::app_calls::call_event(call),
            ),
            // The same call again: the first's end is the voice's answer.
            Err(crate::app_yes::ALREADY) => {}
            Err(word) => self.end_call(call, word),
        }
        begun
    }

    /// The voice's call `call` ended at once with the lamp's `word`, never
    /// sent to the app.
    pub fn end_call(&self, call: &lamp_msgs::AppCall, word: &str) {
        self.tell_called(vec![lamp_msgs::AppCalled {
            call: call.call.clone(),
            app: call.app.clone(),
            result: None,
            error: Some(word.to_owned()),
        }]);
    }

    /// The calls past their wait (4.5 s) at `now` ended as `timeout`, each app told
    /// `app.call.stopped`, and every call ended since told to the voice.
    pub fn sweep_calls(&self, now: std::time::Instant) {
        let (late, called) = {
            let mut apps = self.apps.lock().expect("apps");
            apps.1.expire_calls(now);
            // Every timeout since the last sweep, an answer's or a new
            // call's expiry included, is told to its app here.
            (apps.1.drain_stopped(), apps.1.drain_called())
        };
        for (app, call) in late {
            self.tell_client(
                &crate::app_socket::app_client(&app),
                &crate::app_calls::stopped_event(&call, "timeout"),
            );
        }
        self.tell_called(called);
    }

    /// Where memory's forget socket is, for a test.
    pub fn set_forget_socket(&self, socket: PathBuf) {
        *self.forget_socket.lock().expect("forget_socket") = socket;
    }

    /// Starts the thread that forgets removed apps' facts, with the pending
    /// marks in `state` (`--state-dir`): those left by a restart are tried at
    /// once.
    pub fn start_facts_forget(&self, state: PathBuf, every: Duration) {
        let socket = self.forget_socket.lock().expect("forget_socket").clone();
        *self.facts_forget.lock().expect("facts_forget") =
            crate::app_facts_forget::start(state, socket, every);
    }

    /// How an app's fact is told to the voice (`apps/remember`).
    pub fn set_remember_sink(&self, sink: crate::app_remember::Sink) {
        *self.remember_sink.lock().expect("remember_sink") = Some(sink);
    }

    /// How an app's context line is told to the voice (`apps/context`).
    pub fn set_context_sink(&self, sink: crate::app_context::Sink) {
        *self.context_sink.lock().expect("context_sink") = Some(sink);
    }

    /// App `app`'s checked context line (or its clear) told to the voice:
    /// whether it was published. The journal says the app, never a word.
    fn tell_context(
        &self,
        line: &lamp_msgs::app_fact::AppContext,
        now: std::time::Instant,
    ) -> bool {
        let Some(sink) = self.context_sink.lock().expect("context_sink").clone() else {
            eprintln!(
                "lamp-control: app {}: a context line not told: no voice to tell",
                line.app
            );
            return false;
        };
        let sent = sink(line);
        if sent {
            self.apps
                .lock()
                .expect("apps")
                .1
                .context_told(&line.app, (!line.clears()).then_some(now));
        }
        sent
    }

    /// App `name`'s session ended (its last connection closed, or it was
    /// removed): a context line the voice may hold is cleared there.
    fn end_context(&self, name: &str) {
        let ends = self.apps.lock().expect("apps").1.context_ends(name);
        if ends
            && !self.tell_context(
                &lamp_msgs::app_fact::AppContext::clear(name),
                std::time::Instant::now(),
            )
        {
            // The voice drops it at its own `for_ms` (10 minutes at most).
            eprintln!("lamp-control: app {name}: its context line's clear was not told");
        }
    }

    /// App `app`'s `apps.context` `frame` judged and, when checked, told:
    /// the answer to send.
    fn app_context(
        &self,
        app: &crate::app_socket::AppPeer,
        frame: &serde_json::Map<String, Value>,
    ) -> Value {
        let gates = self.remember_gates(app);
        let now = std::time::Instant::now();
        let asked = crate::app_context::ask(
            &self.apps.lock().expect("apps").1,
            &app.name,
            frame,
            gates,
            now,
        );
        let (re, line) = match asked {
            None => {
                return crate::protocol::refused(
                    None,
                    &crate::protocol::Error::new(
                        crate::protocol::ErrorCode::BadRequest,
                        "an op has an id and a name",
                    ),
                );
            }
            Some(crate::app_context::Ask::Refused(reply)) => return reply,
            Some(crate::app_context::Ask::Clear { re }) => {
                (re, lamp_msgs::app_fact::AppContext::clear(&app.name))
            }
            Some(crate::app_context::Ask::Tell { re, line, for_ms }) => (
                re,
                lamp_msgs::app_fact::AppContext {
                    app: app.name.clone(),
                    name: lamp_msgs::app_fact::name(&app.title),
                    line,
                    for_ms,
                },
            ),
        };
        crate::app_context::answer_of(re, self.tell_context(&line, now))
    }

    /// Whether `apps.remember` is on, for a test that can't set
    /// `LAMP_APP_REMEMBER` (the process's environment is every test's).
    pub fn set_remember_on(&self, on: fn() -> bool) {
        *self.remember_on.lock().expect("remember_on") = on;
    }

    /// Whether the lamp is private now, for an app's fact
    /// (`speaker::gates`' reading of the privacy switch).
    pub fn set_private(&self, private: crate::camera::Private) {
        *self.private.lock().expect("private") = Some(private);
    }

    /// The ROS-style layer as lamp-control starts it: whether the lamp is
    /// private, read from `watch` as the speaker reads it (so the layer's
    /// sensor topics are listed while the privacy switch is off, and gone
    /// while it is on, with or without the apps), then the layer itself.
    /// With no bus nothing feeds `watch`, so the lamp stays private to the
    /// layer: nothing could say it is not.
    pub fn wire_ros(
        self: &Arc<Self>,
        bus: Option<lamp_bus::Bus>,
        watch: &Arc<Mutex<Watch>>,
        router: Arc<dyn crate::ros::session::Router>,
    ) {
        if bus.is_some() {
            self.set_private(crate::speaker::gates(Some(watch.clone())).0);
        }
        self.set_ros_layer(bus, router);
    }

    /// The ROS-style layer's own parts, once: its feeds (one for the lamp,
    /// reading the privacy switch as the door does), the bus a client's own
    /// topics go on, and the router of service calls.
    pub fn set_ros_layer(
        self: &Arc<Self>,
        bus: Option<lamp_bus::Bus>,
        router: Arc<dyn crate::ros::session::Router>,
    ) {
        let weak = Arc::downgrade(self);
        let private: crate::ros::feeds::Private =
            Arc::new(move || weak.upgrade().is_none_or(|shared| shared.is_private()));
        let feeds = Arc::new(crate::ros::feeds::Feeds::new(
            Arc::new(crate::ros::rules::AllowRules(
                crate::ros::allow::Allow::built_in(),
            )),
            private.clone(),
        ));
        let _ = self.ros_layer.set(crate::ros_door::Layer {
            feeds,
            private,
            bus,
            router,
        });
    }

    fn is_private(&self) -> bool {
        self.private
            .lock()
            .expect("private")
            .clone()
            .is_none_or(|private| private())
    }

    /// The gates an `apps.remember` from `app` is judged by now.
    fn remember_gates(&self, app: &crate::app_socket::AppPeer) -> crate::app_remember::Gates {
        crate::app_remember::Gates {
            apps: (*self.apps_on.lock().expect("apps_on"))(),
            on: (*self.remember_on.lock().expect("remember_on"))(),
            granted: app.remember,
            private: self.is_private(),
            forgetting: self
                .task_yes
                .lock()
                .expect("task_yes")
                .clone()
                .is_some_and(|state| crate::app_facts_forget::pending(&state).contains(&app.name)),
        }
    }

    /// App `app`'s checked fact `text` (its request `re`) told to the voice,
    /// whose word is the answer sent on `outbox`, or [`crate::app_remember::UNANSWERED`]
    /// past `within`. `Some` is the answer now: no way to the voice.
    fn remember_fact(
        self: &Arc<Self>,
        app: &crate::app_socket::AppPeer,
        re: u64,
        text: String,
        outbox: mpsc::WeakUnboundedSender<Outgoing>,
        within: Duration,
    ) -> Option<Value> {
        let unanswered = || crate::app_remember::answer_of(re, lamp_msgs::app_fact::UNAVAILABLE);
        let Some(sink) = self.remember_sink.lock().expect("remember_sink").clone() else {
            eprintln!(
                "lamp-control: app {}: a fact not kept: no voice to tell",
                app.name
            );
            return Some(unanswered());
        };
        let ask = self.remember_next.fetch_add(1, Ordering::Relaxed);
        self.remember_waiting
            .lock()
            .expect("remember_waiting")
            .insert(
                ask,
                RememberWaiting {
                    app: app.name.clone(),
                    re,
                    outbox,
                },
            );
        let fact = lamp_msgs::app_fact::AppRemember {
            ask,
            app: app.name.clone(),
            name: lamp_msgs::app_fact::name(&app.title),
            text,
            at_unix_ms: wall_ms(),
        };
        if !sink(&fact) {
            self.remember_waiting
                .lock()
                .expect("remember_waiting")
                .remove(&ask);
            return Some(unanswered());
        }
        let shared = Arc::downgrade(self);
        let name = app.name.clone();
        // One short wait an ask, at most three a minute an app.
        let waits = std::thread::Builder::new()
            .name("app-remember-wait".into())
            .spawn(move || {
                std::thread::sleep(within);
                if let Some(shared) = shared.upgrade() {
                    shared.remembered(&lamp_msgs::app_fact::AppRemembered {
                        ask,
                        app: name,
                        outcome: lamp_msgs::app_fact::UNAVAILABLE.to_owned(),
                    });
                }
            });
        if waits.is_err() {
            eprintln!(
                "lamp-control: app {}: a fact's wait has no thread",
                app.name
            );
        }
        None
    }

    /// The voice's word on an app's fact (`apps/remembered`), sent as the
    /// app's answer once: a word for no ask waiting, or for another app's,
    /// is dropped. The journal says the app and how it went, never a word.
    pub fn remembered(&self, went: &lamp_msgs::app_fact::AppRemembered) {
        let waiting = {
            let mut all = self.remember_waiting.lock().expect("remember_waiting");
            match all.get(&went.ask) {
                Some(waiting) if waiting.app == went.app => all.remove(&went.ask),
                _ => None,
            }
        };
        let Some(waiting) = waiting else {
            return;
        };
        eprintln!(
            "lamp-control: app {}: a fact for Lamp's memory: {}",
            went.app, went.outcome
        );
        if let Some(outbox) = waiting.outbox.upgrade() {
            let _ = outbox.send(crate::app_remember::answer_of(waiting.re, &went.outcome).into());
        }
    }

    /// What `ros::session::run` is given for `client`: its grants as the door
    /// holds them now, the lamp's name, and the layer's parts; none while the
    /// layer is not set up or its door ops could not be made.
    fn ros_ctx(
        &self,
        client: &str,
        ops: Option<crate::ros_door::ConnOps>,
        quiet: Duration,
        remote: bool,
    ) -> Option<(crate::ros::session::Ctx, BTreeSet<Grant>)> {
        let layer = self.ros_layer.get()?;
        let ops: Arc<dyn crate::ros::session::DoorOps> = Arc::new(ops?);
        let (lamp, held) = {
            let door = self.door.lock().expect("door");
            let grants = door.clients().get(client)?.grants.clone();
            (door.lamp_name(), grants)
        };
        // The camera, the microphone and the speaker never go beyond the
        // lamp's own network, as the door's own ops: a connection from
        // beyond it is listed nothing that needs one of them.
        let grants = crate::ros_door::reachable(&held, remote);
        let ctx = crate::ros::session::Ctx {
            client: client.to_owned(),
            grants,
            lamp,
            quiet,
            private: layer.private.clone(),
            ops,
            router: layer.router.clone(),
            feeds: layer.feeds.clone(),
            bus: layer.bus.clone(),
            reread: crate::ros::channels::REREAD_EVERY,
        };
        Some((ctx, held))
    }

    /// Resolves once `client`'s pairing is revoked or its grants are no longer
    /// `held`: a ROS-style session lists and feeds by the grants it began
    /// with, so it ends (to be opened again with the grants now) as soon as
    /// the owner changes them in the app, as the door's own connections are
    /// closed or refreshed.
    async fn ros_lapsed(&self, client: &str, held: &BTreeSet<Grant>) {
        loop {
            tokio::time::sleep(ROS_WATCH).await;
            let now = self
                .door
                .lock()
                .expect("door")
                .clients()
                .get(client)
                .map(|paired| paired.grants.clone());
            if now.as_ref() != Some(held) {
                return;
            }
        }
    }

    /// A connection made inside the lamp for `client`'s ROS-style session,
    /// carrying its service calls as that client's own (`crate::ros_door`):
    /// none if it could not be made.
    pub async fn conn_ops(
        self: &Arc<Self>,
        client: &str,
        app: Option<crate::app_socket::AppPeer>,
        remote: bool,
    ) -> Option<crate::ros_door::ConnOps> {
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let door = spawn_inside(self.clone(), ours, client.to_owned(), app, remote);
        let (socket, _) = tokio_tungstenite::client_async("ws://door/v1", theirs)
            .await
            .ok()?;
        crate::ros_door::ConnOps::attach(socket, door).await
    }

    fn tell_client(&self, client: &str, event: &Value) {
        for each in self.open.lock().expect("open").values() {
            if each.client.as_deref() == Some(client) {
                let _ = each.outbox.send(event.clone().into());
            }
        }
    }

    fn close_client(&self, client: &str, why: &'static str) {
        let mut open = self.open.lock().expect("open");
        let mut reasons = self.close_reasons.lock().expect("close reasons");
        open.retain(|id, each| {
            let ours = each.client.as_deref() == Some(client);
            if ours {
                reasons.insert(*id, why);
            }
            !ours
        });
    }
}

/// The door's own `connection()` for one in-process socket, run on its own
/// task: not async itself, so `connection` never awaits its own future type.
fn spawn_inside(
    shared: Arc<Shared>,
    stream: tokio::io::DuplexStream,
    client: String,
    app: Option<crate::app_socket::AppPeer>,
    remote: bool,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        if let Ok(socket) = tokio_tungstenite::accept_async(stream).await {
            connection(socket, shared, remote, None, false, app, Some(client)).await;
        }
    })
}

/// The TLS side of the door, from its certificate.
pub fn acceptor(identity: &Identity) -> std::io::Result<tokio_rustls::TlsAcceptor> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(std::io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(
                identity.cert.clone(),
            )],
            rustls::pki_types::PrivateKeyDer::Pkcs8(identity.key.clone().into()),
        )
        .map_err(std::io::Error::other)?;
    // No session tickets: no client resumes a session with the door, and a
    // ticket arriving right after the handshake can lose the upgrade request
    // of a client that reads and writes one TLS connection from two threads
    // (Python's websockets sync client).
    config.send_tls13_tickets = 0;
    Ok(tokio_rustls::TlsAcceptor::from(Arc::new(config)))
}

/// Serves the door on `listener` until the task is dropped, and checks the
/// leases every [`LEASE_TICK`].
/// Whether `ip` is local whatever interface it came by: loopback only (the
/// lamp itself, or an ssh tunnel the owner gave), and an IPv4 address
/// carried in IPv6 by the same rule. The rest of the lamp's own network is
/// judged by the interface a connection arrives on ([`is_local_peer`]): a
/// private range or a link-local address by itself is not local, since a
/// VPN (WireGuard, a tailnet, ZeroTier) hands out 10/8, fc00::/7 and its
/// own fe80:: from anywhere (Thirteen's P2s on #4521; docs/control.md, "The
/// wire").
pub fn is_local(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback(),
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(std::net::IpAddr::V4(v4));
            }
            v6.is_loopback()
        }
    }
}

/// Whether network interface `iface` is a physical LAN, Ethernet or
/// Wi-Fi: Ethernet-type (`/sys/class/net/IFACE/type` 1) with a device
/// behind it (`/sys/class/net/IFACE/device`). A WireGuard, tun or tailnet
/// interface has neither; a ZeroTier or other tap, a bridge, docker's and a
/// veth are Ethernet-type with no device; their names are left out as well.
pub fn is_physical(iface: &str) -> bool {
    const VIRTUAL: [&str; 9] = [
        "lo",
        "wg",
        "tun",
        "tap",
        "zt",
        "tailscale",
        "docker",
        "veth",
        "br-",
    ];
    if VIRTUAL.iter().any(|name| iface.starts_with(name)) {
        return false;
    }
    let net = std::path::Path::new("/sys/class/net").join(iface);
    std::fs::read_to_string(net.join("type")).is_ok_and(|kind| kind.trim() == "1")
        && net.join("device").exists()
}

/// The subnets the lamp reaches directly, by its routes with no gateway:
/// its own network, whatever addresses it uses. lamp-75c9's office LAN is
/// 172.168.20.0/23 (30 Oct), which is none of the private ranges.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OnLink {
    v4: Vec<(String, u32, u32)>,
    v6: Vec<(String, u128, u8)>,
}

impl OnLink {
    /// Read now from `/proc/net/route` and `/proc/net/ipv6_route`; none if
    /// they can't be read.
    pub fn read() -> Self {
        let text = |path| std::fs::read_to_string(path).unwrap_or_default();
        Self::parse(
            &text("/proc/net/route"),
            &text("/proc/net/ipv6_route"),
            is_physical,
        )
    }

    /// From the two tables' text: an IPv4 route with no gateway and a mask,
    /// an IPv6 route with no next hop and a prefix, each on an interface
    /// `physical` says is a LAN ([`is_physical`]): never `lo`, a VPN's or a
    /// bridge's.
    pub fn parse(v4: &str, v6: &str, physical: impl Fn(&str) -> bool) -> Self {
        let hex32 = |word: &str| u32::from_str_radix(word, 16).ok();
        let v4 = v4
            .lines()
            .skip(1)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let (iface, destination, gateway, mask) = (
                    fields.first()?,
                    fields.get(1)?,
                    fields.get(2)?,
                    fields.get(7)?,
                );
                // Each is the address's bytes in network order, printed as
                // the host's own number: on a little-endian lamp, read back.
                let address = |word: &str| hex32(word).map(|n| u32::from_be_bytes(n.to_ne_bytes()));
                let (destination, gateway, mask) =
                    (address(destination)?, hex32(gateway)?, address(mask)?);
                (*iface != "lo" && physical(iface) && gateway == 0 && mask != 0)
                    .then(|| ((*iface).to_owned(), destination, mask))
            })
            .collect();
        let v6 = v6
            .lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let (destination, length, next_hop, iface) = (
                    fields.first()?,
                    fields.get(1)?,
                    fields.get(4)?,
                    fields.get(9)?,
                );
                let destination = u128::from_str_radix(destination, 16).ok()?;
                let length = u8::from_str_radix(length, 16).ok()?;
                let next_hop = u128::from_str_radix(next_hop, 16).ok()?;
                (*iface != "lo" && physical(iface) && next_hop == 0 && (1..=128).contains(&length))
                    .then(|| ((*iface).to_owned(), destination, length))
            })
            .collect();
        Self { v4, v6 }
    }

    /// Whether `ip` is in one of the subnets.
    pub fn holds(&self, ip: std::net::IpAddr) -> bool {
        self.iface_of(ip).is_some()
    }

    /// The physical interface whose subnet holds `ip`, if one does.
    pub fn iface_of(&self, ip: std::net::IpAddr) -> Option<&str> {
        match ip {
            std::net::IpAddr::V4(v4) => {
                let ip = u32::from(v4);
                self.v4
                    .iter()
                    .find(|(_, net, mask)| ip & mask == net & mask)
                    .map(|(iface, _, _)| iface.as_str())
            }
            std::net::IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    return self.iface_of(std::net::IpAddr::V4(v4));
                }
                let ip = u128::from(v6);
                self.v6
                    .iter()
                    .find(|(_, net, length)| {
                        let mask = u128::MAX << (128 - u32::from(*length));
                        ip & mask == net & mask
                    })
                    .map(|(iface, _, _)| iface.as_str())
            }
        }
    }

    /// Whether `ip` is in a subnet on `iface`.
    pub fn holds_on(&self, iface: &str, ip: std::net::IpAddr) -> bool {
        match ip {
            std::net::IpAddr::V4(v4) => {
                let ip = u32::from(v4);
                self.v4
                    .iter()
                    .any(|(on, net, mask)| on == iface && ip & mask == net & mask)
            }
            std::net::IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    return self.holds_on(iface, std::net::IpAddr::V4(v4));
                }
                let ip = u128::from(v6);
                self.v6.iter().any(|(on, net, length)| {
                    let mask = u128::MAX << (128 - u32::from(*length));
                    on == iface && ip & mask == net & mask
                })
            }
        }
    }
}

/// The name of the network interface with index `index`, by
/// `/sys/class/net/*/ifindex`: an IPv6 link-local peer's scope.
pub fn iface_named(index: u32) -> Option<String> {
    std::fs::read_dir("/sys/class/net")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let at = std::fs::read_to_string(entry.path().join("ifindex")).ok()?;
            (at.trim().parse::<u32>().ok()? == index)
                .then(|| entry.file_name().to_string_lossy().into_owned())
        })
}

/// Whether a connection from `peer`, which arrived on the lamp's own
/// address `local`, is from the lamp's own network: loopback (the lamp
/// itself, or the owner's ssh tunnel); a link-local peer on a physical
/// interface, by its scope (`scope_name`, `physical`); or a peer on-link on
/// the same physical interface the connection came in on (`on_link` holds
/// only those). Judged by the interface it arrived on, never by the
/// address alone: ZeroTier's `zt*` has its own link-local addresses, and a
/// VPN its own private ones (Thirteen's P2s on #4521).
pub fn is_local_peer(
    peer: std::net::SocketAddr,
    local: std::net::SocketAddr,
    on_link: &OnLink,
    scope_name: impl Fn(u32) -> Option<String>,
    physical: impl Fn(&str) -> bool,
) -> bool {
    if is_local(peer.ip()) {
        return true;
    }
    if let std::net::SocketAddr::V6(v6) = peer
        && (v6.ip().segments()[0] & 0xffc0) == 0xfe80
    {
        let scope = match (v6.scope_id(), local) {
            (0, std::net::SocketAddr::V6(local)) => local.scope_id(),
            (scope, _) => scope,
        };
        return scope != 0 && scope_name(scope).is_some_and(|iface| physical(&iface));
    }
    on_link
        .iface_of(local.ip())
        .is_some_and(|iface| on_link.holds_on(iface, peer.ip()))
}

/// The door's own clock, every [`LEASE_TICK`]: the journal's tick and the
/// leases that lapsed, told. Started by [`serve`], or by `serve` with only
/// the skills' runs (no door, `LAMP_SKILL_TASKS=on`), where a run's leases
/// lapse the same way.
pub fn keep_ticking(ticking: Arc<Shared>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(LEASE_TICK);
        loop {
            tick.tick().await;
            let now = ticking.now_us();
            let changes = {
                let mut door = ticking.door.lock().expect("door");
                door.journal_tick(now);
                door.leases().lapse(now)
            };
            ticking.tell(changes);
        }
    });
}

pub async fn serve(listener: TcpListener, tls: tokio_rustls::TlsAcceptor, shared: Arc<Shared>) {
    keep_ticking(shared.clone());
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        // Only the lamp's own network, unless `--remote on`: anyone else is
        // closed before TLS, and said once in the journal.
        let remote = !stream.local_addr().is_ok_and(|local| {
            is_local_peer(peer, local, &OnLink::read(), iface_named, is_physical)
        });
        if remote && !shared.remote.load(Ordering::Relaxed) {
            eprintln!(
                "lamp-control: refused a connection from {}: not on the lamp's own network",
                peer.ip()
            );
            drop(stream);
            continue;
        }
        // Over the bound: closed at once, holding nothing.
        let Some(slot) = shared.admit(peer.ip()) else {
            drop(stream);
            continue;
        };
        let tls = tls.clone();
        let shared = shared.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let within = shared.limits.lock().expect("limits").handshake;
            let opened = tokio::time::timeout(within, async {
                let stream = tls.accept(stream).await.ok()?;
                // The remote door never takes a pose (local only): 64 KiB;
                // nor any door with poses off.
                let most = transport_max(!remote, shared.poses());
                let config = WebSocketConfig::default()
                    .max_message_size(Some(most))
                    .max_frame_size(Some(most));
                tokio_tungstenite::accept_hdr_async_with_config(stream, only_v1, Some(config))
                    .await
                    .ok()
            })
            .await;
            if let Ok(Some(socket)) = opened {
                connection(socket, shared, remote, None, false, None, None).await;
            }
        });
    }
}

/// The most connections the agent socket holds at once.
const AGENT_MAX: usize = 16;

/// Whether the agent socket's peer is the named user: only its uid is the
/// answer, never the socket's mode or group (`lampos`, whose processes run
/// the lamp's skills, is in the socket's group, and is refused here).
pub fn agent_peer_ok(peer_uid: u32, named_uid: u32) -> bool {
    peer_uid == named_uid
}

/// The local agent's socket (docs/control.md, "The local agent"): the same
/// WebSocket protocol as the door's, on a unix socket with no TLS, for the
/// one user the owner turned on. The kernel says who connects
/// (`SO_PEERCRED`); a peer with any other uid is closed before a byte is
/// read, and said in the journal. The connection says `hello` with no key and
/// is the local agent `client`, with the grants the owner left it.
pub async fn serve_agent(
    listener: tokio::net::UnixListener,
    named_uid: u32,
    user: String,
    client: String,
    shared: Arc<Shared>,
) {
    let held = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        let cred = match stream.peer_cred() {
            Ok(cred) => cred,
            Err(error) => {
                eprintln!(
                    "lamp-control: local agent socket: refused a peer: no credentials: {error}"
                );
                continue;
            }
        };
        if !agent_peer_ok(cred.uid(), named_uid) {
            eprintln!(
                "lamp-control: local agent socket: refused uid {} (pid {}): only {user} (uid {named_uid})",
                cred.uid(),
                cred.pid().unwrap_or(-1)
            );
            continue;
        }
        if held.fetch_add(1, Ordering::AcqRel) >= AGENT_MAX {
            held.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        eprintln!(
            "lamp-control: local agent {user}: a connection from pid {}",
            cred.pid().unwrap_or(-1)
        );
        let (shared, client, held) = (shared.clone(), client.clone(), held.clone());
        tokio::spawn(async move {
            let within = shared.limits.lock().expect("limits").handshake;
            let config = WebSocketConfig::default()
                .max_message_size(Some(FRAME_MAX))
                .max_frame_size(Some(FRAME_MAX));
            let opened = tokio::time::timeout(
                within,
                tokio_tungstenite::accept_hdr_async_with_config(stream, only_v1, Some(config)),
            )
            .await;
            if let Ok(Ok(socket)) = opened {
                connection(socket, shared, false, Some(client), false, None, None).await;
            }
            held.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

/// The run socket (docs/control.md, "The run socket"): the same WebSocket
/// protocol on a unix socket with no TLS, for one named user (the one that
/// runs lamp-tasks' work), and only for a connection that then says `hello`
/// with a live one-run token. The kernel names the peer (`SO_PEERCRED`); any
/// other uid is closed before a byte is read. Runs whose time is past end here
/// too, once a second.
pub async fn serve_run(
    listener: tokio::net::UnixListener,
    named_uid: u32,
    user: String,
    shared: Arc<Shared>,
) {
    shared.action_reporter();
    let sweeper = shared.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            sweeper.sweep_runs();
        }
    });
    let held = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        let cred = match stream.peer_cred() {
            Ok(cred) => cred,
            Err(error) => {
                eprintln!("lamp-control: run socket: refused a peer: no credentials: {error}");
                continue;
            }
        };
        if !agent_peer_ok(cred.uid(), named_uid) {
            eprintln!(
                "lamp-control: run socket: refused uid {} (pid {}): only {user} (uid {named_uid})",
                cred.uid(),
                cred.pid().unwrap_or(-1)
            );
            continue;
        }
        if held.fetch_add(1, Ordering::AcqRel) >= AGENT_MAX {
            held.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let (shared, held) = (shared.clone(), held.clone());
        tokio::spawn(async move {
            let within = shared.limits.lock().expect("limits").handshake;
            let config = WebSocketConfig::default()
                .max_message_size(Some(FRAME_MAX))
                .max_frame_size(Some(FRAME_MAX));
            let opened = tokio::time::timeout(
                within,
                tokio_tungstenite::accept_hdr_async_with_config(stream, only_v1, Some(config)),
            )
            .await;
            if let Ok(Ok(socket)) = opened {
                connection(socket, shared, false, None, true, None, None).await;
            }
            held.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

/// The app socket (`crate::app_socket`): the same WebSocket protocol on a unix
/// socket with no TLS, for the apps installed on this lamp. The kernel names
/// the peer (`SO_PEERCRED`), and its cgroup the app; a peer in no app's unit,
/// an app not installed or with a manifest that does not load, or any
/// connection while apps are off, is closed before a byte is read and said in
/// the journal.
pub async fn serve_app(
    listener: tokio::net::UnixListener,
    apps: std::path::PathBuf,
    shared: Arc<Shared>,
) {
    serve_app_as(
        listener,
        apps,
        shared,
        crate::app_socket::app_of,
        crate::app_yes::on,
    )
    .await;
}

/// [`serve_app`] with who the peer is and whether apps are on given, so a
/// test can name an app without a cgroup.
pub async fn serve_app_as(
    listener: tokio::net::UnixListener,
    apps: std::path::PathBuf,
    shared: Arc<Shared>,
    who: fn(Option<i32>, u32) -> Option<(String, bool)>,
    on: fn() -> bool,
) {
    *shared.apps_dir.lock().expect("apps_dir") = apps.clone();
    *shared.apps_on.lock().expect("apps_on") = on;
    let held = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        let cred = stream.peer_cred().ok();
        let pid = cred.as_ref().and_then(|cred| cred.pid());
        let uid = cred.as_ref().map_or(u32::MAX, |cred| cred.uid());
        if !on() {
            eprintln!(
                "lamp-control: app socket: refused pid {}: {}",
                pid.unwrap_or(-1),
                crate::app_socket::OFF
            );
            continue;
        }
        let Some((name, net_unit)) = who(pid, uid) else {
            eprintln!(
                "lamp-control: app socket: refused pid {}: in no app's unit",
                pid.unwrap_or(-1)
            );
            continue;
        };
        let peer = match crate::app_socket::peer_for(&apps, &name, net_unit) {
            Ok(peer) => peer,
            Err(why) => {
                eprintln!(
                    "lamp-control: app socket: refused {name} (pid {}): {why}",
                    pid.unwrap_or(-1)
                );
                continue;
            }
        };
        {
            let mut held = held.lock().expect("held");
            let all: usize = held.values().sum();
            let mine = held.entry(name.clone()).or_default();
            if *mine >= crate::app_socket::MOST_EACH || all >= crate::app_socket::MOST {
                eprintln!("lamp-control: app socket: refused {name}: too many connections");
                continue;
            }
            *mine += 1;
        }
        eprintln!(
            "lamp-control: app {name} {}: a connection from pid {}",
            peer.version,
            pid.unwrap_or(-1)
        );
        let (shared, held) = (shared.clone(), held.clone());
        tokio::spawn(async move {
            let within = shared.limits.lock().expect("limits").handshake;
            // An app on the lamp may ask a pose, when poses are on.
            let most = transport_max(true, shared.poses());
            let config = WebSocketConfig::default()
                .max_message_size(Some(most))
                .max_frame_size(Some(most));
            let opened = tokio::time::timeout(
                within,
                tokio_tungstenite::accept_hdr_async_with_config(stream, only_v1, Some(config)),
            )
            .await;
            if let Ok(Ok(socket)) = opened {
                shared.apps.lock().expect("apps").1.connection(&name, true);
                connection(socket, shared.clone(), false, None, false, Some(peer), None).await;
                let called = {
                    let mut apps = shared.apps.lock().expect("apps");
                    apps.1.connection(&name, false);
                    apps.1.drain_called()
                };
                // A call in flight ends with the app's last connection, told
                // to the voice at once.
                shared.tell_called(called);
                // The app's session ended with its last connection: its live
                // context line goes at the voice (`apps.context`).
                shared.end_context(&name);
            }
            if let Some(count) = held.lock().expect("held").get_mut(&name) {
                *count = count.saturating_sub(1);
            }
        });
    }
}

/// Only `/v1` is the door: any other path gets 404 before the WebSocket
/// opens.
// The signature is tungstenite's handshake callback's, its error type
// theirs: it can't be boxed here.
#[allow(clippy::result_large_err)]
fn only_v1(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    if request.uri().path() == "/v1" {
        Ok(response)
    } else {
        let mut refused = ErrorResponse::new(Some("only /v1".to_owned()));
        *refused.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::NOT_FOUND;
        Err(refused)
    }
}

async fn connection<S>(
    mut socket: tokio_tungstenite::WebSocketStream<S>,
    shared: Arc<Shared>,
    remote: bool,
    local: Option<String>,
    run: bool,
    app: Option<crate::app_socket::AppPeer>,
    inside: Option<String>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let reporter = run.then(|| shared.action_reporter());
    let id = shared.next.fetch_add(1, Ordering::Relaxed);
    let (outbox, mut inbox) = mpsc::unbounded_channel::<Outgoing>();
    let (frames, mut framed) = mpsc::channel::<(Media, Option<u64>, Vec<u8>)>(FRAMES_QUEUED);
    // The writer's own way back into its queue: an end drains only its own
    // kind and puts the others back.
    let requeue = frames.clone();
    let (body_state, mut newest_body) = watch::channel::<Option<Value>>(None);
    // Until its sender goes with the connection's entry.
    let mut body_open = true;
    // Weak, so a revoke that drops the connection's outbox still closes it.
    let answers = outbox.downgrade();
    let (mut session, welcome) = {
        let mut door = shared.door.lock().expect("door");
        match &local {
            Some(client) => door.open_local(client),
            None if run => door.open_run(),
            None if app.is_some() => door.open_app(app.clone().expect("app")),
            None => door.open(),
        }
    };
    session.set_connection(id);
    // A connection made inside the lamp for a ROS-style session's service
    // calls: its client's, already helloed (`Door::begin_inside`).
    let mut inside_grants = None;
    if let Some(client) = &inside {
        let mut door = shared.door.lock().expect("door");
        door.begin_inside(&mut session, client);
        inside_grants = door
            .clients()
            .get(client)
            .map(|paired| paired.grants.clone());
    }
    if remote {
        session.set_remote();
    }
    // The doors that take a pose's larger frame: the lamp's own network's,
    // and an app's on the lamp; never the remote door, the local agent's or
    // a run's.
    let takes_pose = !remote && local.is_none() && !run && shared.poses();
    shared.open.lock().expect("open").insert(
        id,
        Open {
            client: inside.clone(),
            outbox,
            frames,
            events: BTreeSet::new(),
            phrases: Vec::new(),
            grants: inside_grants.unwrap_or_default(),
            body_state,
        },
    );
    let (quiet, hello) = {
        let limits = shared.limits.lock().expect("limits");
        (limits.quiet, limits.hello)
    };
    // Set once from the welcome: frames before `hello` buy no more time
    // (Fourteen's P3 on #3778).
    let mut quiet_until = tokio::time::Instant::now() + hello;
    if socket
        .send(Message::text(welcome.to_string()))
        .await
        .is_ok()
    {
        loop {
            tokio::select! {
                incoming = socket.next() => {
                    let text = match incoming {
                        Some(Ok(Message::Text(text))) => text,
                        // A live client's keepalive keeps it open, a listener
                        // holding no lease included (blue's P2 on #3778);
                        // before hello it buys no more than the hello's time.
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                            if session.client().is_some() {
                                quiet_until = tokio::time::Instant::now() + quiet;
                            }
                            continue;
                        }
                        // A binary message is sound for the speaker, from a
                        // known computer's own stream, and nothing else: any
                        // other is dropped with no answer at all (before
                        // hello, with no stream, from a revoked grant), so a
                        // flood costs a counter and nothing more. It takes no
                        // lock of the door's or the parts', is not a request
                        // (the rates never count it), and the stream's own
                        // frames keep the connection from going quiet.
                        Some(Ok(Message::Binary(data))) => {
                            if session.client().is_some()
                                && let Some(speaker) = shared.speaker.get()
                                && speaker.frame(id, &data)
                            {
                                quiet_until = tokio::time::Instant::now() + quiet;
                            }
                            continue;
                        }
                        _ => break,
                    };
                    let mut receipt = action_reports::begin(
                        reporter, session.client().is_some(), text.as_str(),
                    );
                    // Over 64 KiB: a pose alone, said after hello, on a door
                    // that takes one; anything else is told and closed, as
                    // the WebSocket's own cap would close it.
                    if !frame_taken(text.len(), takes_pose, session.client().is_some(), text.as_str()) {
                        let refused = crate::protocol::refused(
                            None,
                            &crate::protocol::Error::new(
                                crate::protocol::ErrorCode::BadRequest,
                                FRAME_TOO_BIG,
                            ),
                        );
                        let _ = Outgoing { value: refused, receipt }.send(&mut socket).await;
                        break;
                    }
                    // An app's fact for Lamp's memory (`apps.remember`): judged
                    // here, kept by the voice, answered when it says how it went.
                    if let Some(app) = session.app_peer().cloned()
                        && let Ok(Value::Object(frame)) = serde_json::from_str::<Value>(text.as_str())
                        && crate::app_remember::is_ours(&frame)
                    {
                        let reply = if session.client().is_none() {
                            Some(crate::protocol::refused(
                                frame.get("id").and_then(Value::as_u64),
                                &crate::protocol::Error::new(
                                    crate::protocol::ErrorCode::NoHello,
                                    "say hello first",
                                ),
                            ))
                        } else {
                            let gates = shared.remember_gates(&app);
                            let asked = crate::app_remember::ask(
                                &mut shared.apps.lock().expect("apps").1,
                                &app.name,
                                &frame,
                                gates,
                                std::time::Instant::now(),
                            );
                            match asked {
                                None => Some(crate::protocol::refused(
                                    None,
                                    &crate::protocol::Error::new(
                                        crate::protocol::ErrorCode::BadRequest,
                                        "an op has an id and a name",
                                    ),
                                )),
                                Some(crate::app_remember::Ask::Refused(reply)) => Some(reply),
                                Some(crate::app_remember::Ask::Keep { re, text }) => shared
                                    .remember_fact(
                                        &app,
                                        re,
                                        text,
                                        answers.clone(),
                                        crate::app_remember::WITHIN,
                                    ),
                            }
                        };
                        if let Some(reply) = reply
                            && socket.send(Message::text(reply.to_string())).await.is_err()
                        {
                            break;
                        }
                        quiet_until = tokio::time::Instant::now() + quiet;
                        continue;
                    }
                    // An app's live context line (`apps.context`): judged
                    // here, told to the voice on the bus, answered once told.
                    if let Some(app) = session.app_peer().cloned()
                        && let Ok(Value::Object(frame)) = serde_json::from_str::<Value>(text.as_str())
                        && crate::app_context::is_ours(&frame)
                    {
                        let reply = if session.client().is_none() {
                            crate::protocol::refused(
                                frame.get("id").and_then(Value::as_u64),
                                &crate::protocol::Error::new(
                                    crate::protocol::ErrorCode::NoHello,
                                    "say hello first",
                                ),
                            )
                        } else {
                            shared.app_context(&app, &frame)
                        };
                        if socket.send(Message::text(reply.to_string())).await.is_err() {
                            break;
                        }
                        quiet_until = tokio::time::Instant::now() + quiet;
                        continue;
                    }
                    // The ops only an app has, answered before the door parses
                    // a frame, once it has said hello.
                    if let Some(name) = session.app_name().map(str::to_owned)
                        && let Ok(Value::Object(frame)) = serde_json::from_str::<Value>(text.as_str())
                        && crate::app_socket::is_app_op(&frame)
                    {
                        let reply = if session.client().is_none() {
                            crate::protocol::refused(
                                frame.get("id").and_then(Value::as_u64),
                                &crate::protocol::Error::new(
                                    crate::protocol::ErrorCode::NoHello,
                                    "say hello first",
                                ),
                            )
                        } else {
                            let state = shared.task_yes.lock().expect("task_yes").clone();
                            let apps_dir = shared.apps_dir.lock().expect("apps_dir").clone();
                            let place = crate::app_yes::Place {
                                apps: &apps_dir,
                                state: state.as_deref(),
                            };
                            // The lamp's own date for a report, read before the
                            // apps' lock is taken.
                            let report_day = (frame.get("op").and_then(Value::as_str)
                                == Some("log.send"))
                            .then(|| {
                                let wall_s = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map_or(0, |since| since.as_secs());
                                shared.door.lock().expect("door").local_day(wall_s)
                            });
                            let mut apps = shared.apps.lock().expect("apps");
                            if let Some(day) = report_day {
                                apps.1.set_report_stamp(
                                    day.map(|day| (day, crate::app_report::build_number())),
                                );
                            }
                            let reply = crate::app_socket::answer(
                                &mut apps.1,
                                &place,
                                &name,
                                &frame,
                                (*shared.apps_on.lock().expect("apps_on"))(),
                                std::time::Instant::now(),
                            )
                            .unwrap_or_else(|| {
                                crate::protocol::refused(
                                    None,
                                    &crate::protocol::Error::new(
                                        crate::protocol::ErrorCode::BadRequest,
                                        "an op has an id and a name",
                                    ),
                                )
                            });
                            // A turn the app took is told to the voice after
                            // the apps' lock is let go.
                            let took = apps.1.drain_took();
                            let called = apps.1.drain_called();
                            drop(apps);
                            shared.tell_took(took);
                            // An app's answer goes to the voice at once, not
                            // at the next sweep.
                            shared.tell_called(called);
                            reply
                        };
                        if socket.send(Message::text(reply.to_string())).await.is_err() {
                            break;
                        }
                        quiet_until = tokio::time::Instant::now() + quiet;
                        continue;
                    }
                    let now = shared.now_us();
                    let wall = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|since| since.as_secs())
                        .unwrap_or_default();
                    // An app's `phrases.set` is the door's own `subscribe` to
                    // `phrase.heard` (or its `unsubscribe`), so its limits,
                    // its `hear` grant and its rate are the door's; only
                    // the reply is the app's.
                    let (door_text, phrases_set) = if session.app_name().is_some() {
                        match crate::app_socket::phrases_set_as_subscribe(text.as_str()) {
                            crate::app_socket::PhrasesSet::NotOurs => (text.to_string(), None),
                            crate::app_socket::PhrasesSet::Door(door, count) => (door, Some(count)),
                            crate::app_socket::PhrasesSet::Refused(reply) => {
                                if socket.send(Message::text(reply.to_string())).await.is_err() {
                                    break;
                                }
                                quiet_until = tokio::time::Instant::now() + quiet;
                                continue;
                            }
                        }
                    } else {
                        (text.to_string(), None)
                    };
                    // An app's `say` within 3 s of a trigger offered it takes
                    // that line, as an `app.took` does (#7979, App Only), but
                    // only once the door has accepted the `say`: a refused one
                    // (a bad field, the rate, quiet hours, no `speak`) takes
                    // nothing, or the person would hear neither the app nor
                    // the model (Heron on #7979).
                    let say_id = (session.app_may_speak() && text.contains("\"say\""))
                        .then(|| serde_json::from_str::<Value>(text.as_str()).ok())
                        .flatten()
                        .filter(|frame| frame.get("op").and_then(Value::as_str) == Some("say"))
                        .and_then(|frame| frame.get("id").and_then(Value::as_u64));
                    let mut outcome = {
                        let mut door = shared.door.lock().expect("door");
                        let mut parts = shared.parts.lock().expect("parts");
                        door.handle(&mut session, &door_text, parts.as_mut(), now, wall)
                    };
                    // A `ros` the door accepted takes a place of its pairing's
                    // (4 at once): none left, the ok is never sent, and the
                    // connection stays an ordinary one.
                    let mut ros_place = None;
                    if outcome.ros {
                        match session.client().and_then(|client| shared.ros_places.take(client)) {
                            Some(place) => ros_place = Some(place),
                            None => {
                                outcome.ros = false;
                                let re = outcome.send.first().and_then(|reply| reply["re"].as_u64());
                                let mut error = crate::protocol::Error::new(
                                    crate::protocol::ErrorCode::Rate,
                                    "this computer already holds its most ros connections",
                                );
                                error.retry_ms = Some(crate::ros_door::RETRY_MS);
                                outcome.send = vec![crate::protocol::refused(re, &error)];
                            }
                        }
                    }
                    if let (Some(say_id), Some(name)) = (say_id, session.app_name().map(str::to_owned))
                        && outcome
                            .send
                            .iter()
                            .any(|reply| reply["re"] == say_id && reply["ok"] == true)
                    {
                        let took = {
                            let mut apps = shared.apps.lock().expect("apps");
                            apps.1.took_by_say(&name, std::time::Instant::now());
                            apps.1.drain_took()
                        };
                        shared.tell_took(took);
                    }
                    if let Some(count) = phrases_set {
                        for reply in &mut outcome.send {
                            crate::app_socket::phrases_reply(reply, count);
                        }
                    }
                    // A key paired again with other grants: each of its other
                    // connections reads them now too, so one without `agent`
                    // any more is told no task's news (the Reviewer's P2 on
                    // #9130); this one is refreshed just below as before.
                    let regranted = shared.door.lock().expect("door").take_regranted();
                    if !regranted.is_empty() {
                        let mut open = shared.open.lock().expect("open");
                        for (client, grants) in regranted {
                            for entry in open.values_mut() {
                                if entry.client.as_deref() == Some(client.as_str()) {
                                    entry.grants = grants.clone();
                                }
                            }
                        }
                    }
                    if let Some(client) = session.client() {
                        let grants = shared
                            .door
                            .lock()
                            .expect("door")
                            .clients()
                            .get(client)
                            .map(|paired| paired.grants.clone())
                            .unwrap_or_default();
                        if let Some(entry) = shared.open.lock().expect("open").get_mut(&id) {
                            entry.client = Some(client.to_owned());
                            entry.events = session.events().clone();
                            // An unsubscribe drops a state still held, so
                            // none goes after it (El's P3 on #4564).
                            if !entry.events.contains(&EventKind::BodyState) {
                                entry.body_state.send_replace(None);
                            }
                            entry.phrases = session.phrases().to_vec();
                            entry.grants = grants;
                        }
                    }
                    if session.client().is_some()
                        && let Some(receipt) = receipt.as_mut()
                    {
                        receipt.caller(ActionCaller::Skill);
                    }
                    if let Some(ask) = outcome.ask.take() {
                        shared.ask_helper(ask, answers.clone(), receipt.take());
                    }
                    if let Some(later) = outcome.later.take() {
                        shared.answer_later(later, answers.clone(), receipt.take());
                    }
                    // A pairing that changed a computer's grants.
                    shared.tell_helper();
                    let mut gone = false;
                    let cue = outcome.cue;
                    let terminal = outcome.send.iter().rposition(|reply| reply.get("ok").is_some());
                    for (index, reply) in outcome.send.into_iter().enumerate() {
                        let receipt = if Some(index) == terminal { receipt.take() } else { None };
                        gone |= Outgoing { value: reply, receipt }.send(&mut socket).await.is_err();
                    }
                    // After the reply has gone, never before it.
                    if cue {
                        shared.show_pair_cue();
                    }
                    if gone || outcome.close {
                        break;
                    }
                    // After the ok has gone, the connection is the ROS-style
                    // session's (`crate::ros_door`): no door op is read on it
                    // again, and its place is given back when it ends.
                    if ros_place.is_some() {
                        let client = session.client().unwrap_or_default().to_owned();
                        let ops = shared
                            .conn_ops(&client, session.app_peer().cloned(), remote)
                            .await;
                        if let Some((ctx, held)) = shared.ros_ctx(&client, ops, quiet, remote) {
                            tokio::select! {
                                () = crate::ros::session::run(&mut socket, ctx) => {}
                                () = shared.ros_lapsed(&client, &held) => {
                                    // A revoke or a regrant that closed the
                                    // connection has said why already.
                                    shared
                                        .close_reasons
                                        .lock()
                                        .expect("close reasons")
                                        .entry(id)
                                        .or_insert(
                                            "the owner changed this computer's grants: connect again",
                                        );
                                }
                            }
                        }
                        break;
                    }
                    if session.client().is_some() {
                        quiet_until = tokio::time::Instant::now() + quiet;
                    }
                }
                frame = framed.recv() => {
                    let Some((media, turn, frame)) = frame else { continue };
                    // Never beyond the lamp's own network (control.md, "The
                    // camera", "The microphone").
                    if remote {
                        continue;
                    }
                    // Only while its own stream still runs: a picture or a
                    // block queued before an `off`, a `stop`, a re-pairing
                    // or an end never goes (Thirteen's P3 on #4521), and a
                    // block of an ended stream never goes through the stream
                    // that replaced it (Second's P1 on #5839).
                    let streaming = session.client().is_some_and(|client| {
                        shared.parts.lock().expect("parts").streaming(client, media, turn)
                    });
                    if !streaming {
                        continue;
                    }
                    if socket.send(Message::Binary(frame.into())).await.is_err() {
                        break;
                    }
                }
                event = inbox.recv() => {
                    let Some(Outgoing { value: event, receipt }) = event else { break };
                    // A picture or a sound started from the lamp's own
                    // network never goes to the same computer's connection
                    // from beyond it.
                    if remote
                        && event["ev"]
                            .as_str()
                            .is_some_and(|ev| ev.starts_with("camera.")
                                || ev.starts_with("microphone.")
                                || ev.starts_with("speaker."))
                    {
                        continue;
                    }
                    // Ended: the pictures or blocks still queued for it never
                    // go (Thirteen's P3 on #4521); the other kind's stay.
                    let ended = match event["ev"].as_str() {
                        Some("camera.ended") => Some(Media::Camera),
                        Some("microphone.ended") => Some(Media::Microphone),
                        _ => None,
                    };
                    let mut event = event;
                    if let Some(ended) = ended {
                        // An older stream's end, late after a newer stream of
                        // this computer started, is not the newer one's: it
                        // neither empties its queue nor reaches the computer
                        // (Second's P2 on #5839). Its turn is the door's own,
                        // taken off before it goes.
                        let turn = event
                            .as_object_mut()
                            .and_then(|fields| fields.remove(crate::camera::TURN_FIELD))
                            .and_then(|turn| turn.as_u64());
                        let newest = session.client().and_then(|client| {
                            shared.parts.lock().expect("parts").newest_turn(client, ended)
                        });
                        if crate::camera::older_end(turn, newest) {
                            continue;
                        }
                        let others: Vec<(Media, Option<u64>, Vec<u8>)> = std::iter::from_fn(|| framed.try_recv().ok())
                            .filter(|(media, _, _)| *media != ended)
                            .collect();
                        for other in others {
                            let _ = requeue.try_send(other);
                        }
                    }
                    // A picture goes only while the stream that made it runs,
                    // never through one started after it (banana, 9 Nov), and
                    // its turn is the door's own, taken off before it goes.
                    if event["ev"] == "camera.frame" {
                        let turn = event
                            .as_object_mut()
                            .and_then(|fields| fields.remove(crate::camera::TURN_FIELD))
                            .and_then(|turn| turn.as_u64());
                        let streaming = turn.is_some_and(|turn| {
                            session.client().is_some_and(|client| {
                                shared
                                    .parts
                                    .lock()
                                    .expect("parts")
                                    .streaming(client, Media::Camera, Some(turn))
                            })
                        });
                        if !streaming {
                            continue;
                        }
                    }
                    // A task's news queued before a revoke, a grant taken away
                    // or an unsubscribe never goes after it: checked again
                    // here, as it leaves (the Reviewer's P2 on #9130).
                    if !shared.task_news_may_go(id, &event) {
                        continue;
                    }
                    if (Outgoing { value: event, receipt }).send(&mut socket).await.is_err() {
                        break;
                    }
                }
                changed = newest_body.changed(), if body_open => {
                    if changed.is_err() {
                        body_open = false;
                        continue;
                    }
                    let Some(event) = newest_body.borrow_and_update().clone() else {
                        continue;
                    };
                    if socket.send(Message::text(event.to_string())).await.is_err() {
                        break;
                    }
                }
                () = tokio::time::sleep_until(quiet_until) => break,
            }
        }
    }
    // The close frame says why when the lamp cut the connection (a revoke, a
    // change of the computer's grants): one line the SDKs log.
    let why = shared
        .close_reasons
        .lock()
        .expect("close reasons")
        .remove(&id);
    let _ = socket
        .close(why.map(|why| CloseFrame {
            code: CloseCode::Normal,
            reason: why.into(),
        }))
        .await;
    // The stream this connection opened ends with it.
    if let Some(speaker) = shared.speaker.get() {
        speaker.end_conn(id);
    }
    shared.open.lock().expect("open").remove(&id);
    let now = shared.now_us();
    let changes = shared.door.lock().expect("door").closed(&session, now);
    // Its last connection gone, what it asked for that still goes stops (a
    // light held, a say waiting), as its `stop` would (the Reviewer-lead's
    // P3 on #3736 and #3778).
    if let Some(client) = session.client() {
        let still_open = shared
            .open
            .lock()
            .expect("open")
            .values()
            .any(|open| open.client.as_deref() == Some(client));
        if !still_open {
            shared.parts.lock().expect("parts").gone(client, now);
        }
    }
    shared.tell(changes);
}

/// The owner's side, one JSON object a line on a Unix socket:
/// - `{"code": {"grants": ["body", "light"]}}` → `{"code": "12345678", "pin": "<sha256>",
///   "shown": [...], "until_unix_ms": N}`, `shown` the pairing screen's words
///   for each grant and `until_unix_ms` when the code runs out by the wall
///   clock (the code itself lapses by the monotonic clock, [`CODE_FOR_US`]
///   from now, so this is the wall clock now plus that). With `"say_pin":
///   true` the lamp also says the first 8 characters of its pin aloud (the
///   spoken pin check, #5299), and the answer says `"pin_said"`: whether the
///   voice took the line;
/// - `{"take_back": true}` (and `"client": "c_…"` for one computer) →
///   `{"taken": N}`: every lease of that computer, or of every computer, is
///   lost as `taken_by_owner_app` and its holder told; the computers stay
///   paired;
/// - `{"set_grants": {"client": "c_…", "grants": [...]}}` → `{"client",
///   "grants", "added", "removed", "saved": true}`: the computer's grants
///   become exactly that list, with no new code (the app's `control.set_grants`,
///   the owner's tap being the consent); saved at once, or an `error` and the
///   old grants kept. A stream whose grant goes ends at once, its pushed skills
///   are held to the new grants and its connections close so it reads them at
///   its next `hello`;
/// - `{"features": true}` → `{"camera": bool, "microphone": bool, "speaker": bool}`:
///   whether a camera, microphone or speaker stream is usable on this lamp
///   (wired, and for the microphone and the speaker the owner's switch on), for
///   the app's grants screen;
/// - `{"cancel_code": true}` → `{"dropped": true|false}`: the code out is
///   dropped, so nobody can pair with it (the app's answer to a spoken check
///   that doesn't match), and whether there was one;
/// - `{"revoke": "c_…"}` → `{"revoked": true, "saved": true}`, or `"saved":
///   false` with an `error` when the file couldn't take it yet;
/// - `{"clients": true}` → `{"clients": [{id, name, grants, paired_at,
///   paired_at_unix_ms}]}`, `paired_at` in Unix seconds as the file keeps it
///   (for older readers) and `paired_at_unix_ms` the same in milliseconds; and
///   `listening`, whether the door listens on the network (false when lamp-control
///   serves only the owner's side and skill runs), so the admin socket's being
///   there is not read as the door's being open;
/// - `{"note_changes": {"since_unix_ms": N}}`, from the voice alone →
///   `{"computers": [{client, name, changes, last_unix_ms}]}`: each computer
///   whose pairing the side file marks as the owner's app's
///   ([`crate::paired_by`]) and whose notes changed since then, a count only;
///
/// [`CODE_FOR_US`]: crate::pairing::CODE_FOR_US
pub async fn admin(listener: UnixListener, shared: Arc<Shared>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let shared = shared.clone();
        // Whether the peer is the voice, by its pid's cgroup: the one part
        // that may record the person's yes to a skill's task.
        let from_the_voice =
            crate::task_yes::peer_is_voice(stream.peer_cred().ok().and_then(|peer| peer.pid()));
        let cred = stream.peer_cred().ok();
        let peer = crate::app_yes::peer_of(
            cred.as_ref().and_then(|cred| cred.pid()),
            cred.as_ref().map(|cred| cred.uid()),
        );
        tokio::spawn(async move {
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let answer = admin_answer(&shared, &line, from_the_voice, peer);
                if write
                    .write_all(format!("{answer}\n").as_bytes())
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
    }
}

/// Grants as a journal line says them: their wire names, comma separated.
fn grant_names(grants: &[Grant]) -> String {
    grants
        .iter()
        .map(|grant| json!(grant).as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `{"app_forget": NAME}`: an app removed, what lamp-control kept of it gone
/// and its open connections closed, so a running process cannot set a panel
/// again at once. The apps helper's alone, with the switch `on`.
fn forget_app_op(
    shared: &Shared,
    name: &str,
    peer: crate::app_yes::Peer,
    on: bool,
    state: Option<&std::path::Path>,
) -> Value {
    if !on {
        return json!({"refused": crate::app_yes::OFF});
    }
    // The helper's, or its boot start's finishing a cut remove: nothing else.
    if !matches!(
        peer,
        crate::app_yes::Peer::Helper | crate::app_yes::Peer::Resume
    ) {
        return json!({"refused": "not the apps helper"});
    }
    if !lamp_skills::app_package::app_name_ok(name) {
        return json!({"refused": "bad request: name is not an app's name"});
    }
    // Kept on disk before anything else of it goes, so a refusal here is
    // asked again and a cut remove still forgets the app's facts.
    if let Some(state) = state
        && let Err(why) = crate::app_facts_forget::mark(state, name)
    {
        return json!({"refused": why});
    }
    if let Some(state) = state
        && let Err(why) = crate::app_yes::forget_settings(state, name)
    {
        return json!({"refused": why});
    }
    let client = crate::app_socket::app_client(name);
    shared.apps.lock().expect("apps").1.forget_app(name);
    // Its live context line goes at the voice now, before its connections
    // are closed below.
    shared.end_context(name);
    shared.door.lock().expect("door").forget_data(&client);
    shared.close_client(&client, CLOSED_REMOVED);
    // Its facts in Lamp's memory go too: marked first, then asked of
    // memory's forget socket by the thread until memory says it was done
    // (`app_facts_forget`), whatever `LAMP_APP_REMEMBER` says now.
    let facts = match state {
        Some(_) => {
            if let Some(kick) = shared.facts_forget.lock().expect("facts_forget").as_ref() {
                let _ = kick.send(());
            }
            "its facts' forget marked"
        }
        None => "no state folder to mark its facts' forget in",
    };
    eprintln!(
        "lamp-control: app {name} removed: its settings, panel and notes are gone, its connections closed, {facts}"
    );
    json!({"ok": true})
}

/// The voice's "forget everything" to lamp-control (#7245):
/// `{"notes_forget_skills": true}`, answered `{"forgot": N}`, every made
/// skill's notes deleted.
pub const NOTES_FORGET_SKILLS: &str = "notes_forget_skills";

fn admin_answer(
    shared: &Shared,
    line: &str,
    from_the_voice: bool,
    peer: crate::app_yes::Peer,
) -> Value {
    let Ok(Value::Object(asked)) = serde_json::from_str::<Value>(line) else {
        return json!({"error": "one JSON object a line"});
    };
    // A made skill's notes (#7245): its remove (`task_yes_forget`, sent
    // by lamp-skills' remove) takes its notes too, before its yes below;
    // "forget everything" (`notes_forget_skills`) takes every made
    // skill's. Forgetting grants nothing: any peer.
    if let Some(Value::String(name)) = asked.get(crate::task_yes::FORGET) {
        shared
            .door
            .lock()
            .expect("door")
            .forget_skill_notes(Some(name));
    }
    if asked.get(NOTES_FORGET_SKILLS) == Some(&json!(true)) {
        let forgot = shared.door.lock().expect("door").forget_skill_notes(None);
        return json!({"forgot": forgot});
    }
    // The owner's yes to a skill's task (#6305): recorded by the voice
    // alone, checked by lamp-skills, taken back by a remove.
    let folder = shared.task_yes.lock().expect("task_yes").clone();
    if let Some(answer) = crate::task_yes::answer(
        std::path::Path::new(crate::task_yes::SKILLS),
        folder.as_deref(),
        &asked,
        from_the_voice,
        crate::task_yes::on(),
        wall_ms(),
    ) {
        return answer;
    }
    // A removed app's kept settings, panel and notes go: the apps helper's
    // alone, behind the switch (the first builder's P3 on #7714).
    if let Some(name) = asked.get(crate::app_yes::FORGET).and_then(Value::as_str) {
        return forget_app_op(shared, name, peer, crate::app_yes::on(), folder.as_deref());
    }
    // The owner's yes to an app, and what lamp-cloud reads of apps (#7415).
    {
        let mut apps = shared.apps.lock().expect("apps");
        let (yeses, live) = &mut *apps;
        let apps_dir = shared.apps_dir.lock().expect("apps_dir").clone();
        let place = crate::app_yes::Place {
            apps: &apps_dir,
            state: folder.as_deref(),
        };
        if let Some(answer) = crate::app_yes::answer(
            yeses,
            live,
            &place,
            &asked,
            peer,
            crate::app_yes::on(),
            std::time::Instant::now(),
        ) {
            // The owner changed settings: the app is told at once, whole map.
            if let (Some(name), Some(changed)) = (
                asked
                    .get(crate::app_yes::SETTINGS_SET)
                    .and_then(|set| set.get("name"))
                    .and_then(Value::as_str),
                answer.get("changed").and_then(Value::as_array),
            ) && !changed.is_empty()
                && let Some(settings) = crate::app_yes::settings_of(&place, name)
            {
                let changed: Vec<String> = changed
                    .iter()
                    .filter_map(|key| key.as_str().map(str::to_owned))
                    .collect();
                shared.tell_client(
                    &crate::app_socket::app_client(name),
                    &crate::app_socket::settings_event(&changed, &settings),
                );
            }
            return answer;
        }
    }
    let now = shared.now_us();
    if let Some(code) = asked.get("code") {
        // With the door off (developer access off: `LAMP_CONTROL` not on,
        // nothing listens on the network) no pairing code is made: no
        // computer could use it, and the app must not show one. The owner's
        // side stays served for the voice's yes records and skill runs.
        if !shared.listening.load(Ordering::Relaxed) {
            return json!({"error": "developer access is off on this lamp"});
        }
        let say_pin = code.get("say_pin") == Some(&json!(true));
        let grants: Result<BTreeSet<Grant>, _> =
            serde_json::from_value(code.get("grants").cloned().unwrap_or(json!([])));
        return match grants {
            Ok(grants) if grants.iter().any(|grant| grant.is_service()) => {
                json!({"error": format!("grants: {}", crate::services::RUNS_ONLY)})
            }
            Ok(grants) => {
                // The pairing screen's words for what is granted.
                let shown: Vec<&str> = grants.iter().map(|grant| grant.shown()).collect();
                let code = shared.door.lock().expect("door").issue_code(grants, now);
                // A new code always runs the full CODE_FOR_US from now.
                let until_unix_ms = wall_ms().saturating_add(crate::pairing::CODE_FOR_US / 1_000);
                let mut answer = json!({"code": code, "pin": shared.pin, "shown": shown, "until_unix_ms": until_unix_ms});
                if say_pin {
                    answer["pin_said"] = json!(said_pin(shared, now));
                }
                answer
            }
            Err(error) => json!({"error": format!("grants: {error}")}),
        };
    }
    // The owner's app takes the lamp back (#4579's P3): leases end as
    // `taken_by_owner_app`, the computers stay paired.
    if asked.get("take_back") == Some(&json!(true)) {
        let client = match asked.get("client") {
            None => None,
            Some(Value::String(client)) => Some(client.as_str()),
            Some(_) => return json!({"error": "client: a computer's id"}),
        };
        let changes = shared.door.lock().expect("door").take_back(client, now);
        let taken = changes
            .iter()
            .filter(|change| change.why == Some(crate::protocol::LeaseWhy::TakenByOwnerApp))
            .count();
        shared.tell(changes);
        eprintln!(
            "lamp-control: the owner's app took the lamp back from {}: {taken} lease(s)",
            client.unwrap_or("every computer")
        );
        return json!({"taken": taken});
    }
    if let Some(Value::Object(set)) = asked.get("set_grants") {
        let Some(Value::String(client)) = set.get("client") else {
            return json!({"error": "set_grants: client: a computer's id"});
        };
        // The whole list is asked for, so it must be there: a missing `grants` is a slip that would take
        // every grant from the computer; none is an explicit `[]`.
        let Some(asked_grants) = set.get("grants").cloned() else {
            return json!({"error": "set_grants: grants: the whole list, [] for none"});
        };
        let grants: Result<BTreeSet<Grant>, _> = serde_json::from_value(asked_grants);
        let grants = match grants {
            Ok(grants) if grants.iter().any(|grant| grant.is_service()) => {
                return json!({"error": format!("grants: {}", crate::services::RUNS_ONLY)});
            }
            Ok(grants) => grants,
            Err(error) => return json!({"error": format!("grants: {error}")}),
        };
        let set = shared.door.lock().expect("door").set_grants(client, grants);
        return match set {
            Err(SetGrantsRefused::NoSuchComputer) => json!({"error": "no such computer"}),
            Err(SetGrantsRefused::NotSaved(error)) => json!({
                "error": format!("not saved, so the computer keeps the grants it had: {error}")
            }),
            Ok(set) => {
                if !set.added.is_empty() || !set.removed.is_empty() {
                    eprintln!(
                        "lamp-control: the owner's app changed the grants of {client}: added [{}], removed [{}]",
                        grant_names(&set.added),
                        grant_names(&set.removed)
                    );
                    // A stream whose grant went ends now; its pushed skills are
                    // held to the new grants; its connections close, so it reads
                    // the new grants at its next hello.
                    for media in &set.media {
                        shared
                            .parts
                            .lock()
                            .expect("parts")
                            .media_end(client, *media);
                    }
                    // A task it asked that has not started never starts.
                    if set.removed.contains(&Grant::Agent) {
                        shared.parts.lock().expect("parts").agent_taken(client);
                    }
                    shared.tell_helper();
                    shared.close_client(client, CLOSED_GRANTS);
                }
                json!({"client": client, "grants": set.grants, "added": set.added, "removed": set.removed, "saved": true, "shown": Grant::shown_all()})
            }
        };
    }
    if let Some(mint) = asked.get("mint") {
        return shared.mint(mint, now);
    }
    if let Some(end) = asked.get("end") {
        return match end["run"].as_str() {
            Some(run) => {
                let ended = shared.end_run(run, None, now, "ended");
                // How many of its `say`s the voice said whole (`done` with
                // `how: finished`; one dropped, for privacy or expiry, is
                // not): a make's tried run (#8157) and a `run` step (#8158)
                // need one. Taken whether or not the run was still live, so
                // no count outlives it.
                let (said, first) = shared
                    .parts
                    .lock()
                    .expect("parts")
                    .said_take_first(&crate::runs::run_client(run));
                // #8180: and the first finished say's words, for a make's
                // try to tell the person what it did.
                match first {
                    Some(first) => json!({"ended": ended, "said": said, "said_first": first}),
                    None => json!({"ended": ended, "said": said}),
                }
            }
            None => json!({"error": "end: a run, as text"}),
        };
    }
    if asked.get("cancel_code") == Some(&json!(true)) {
        let dropped = shared.door.lock().expect("door").cancel_code();
        eprintln!(
            "lamp-control: the owner's app dropped the pairing code (one was out: {dropped})"
        );
        return json!({"dropped": dropped});
    }
    if let Some(Value::String(client)) = asked.get("revoke") {
        let revoked = shared.door.lock().expect("door").revoke(client, now);
        shared.tell(revoked.changes);
        // Its pushed skills off (not deleted), whether or not it had any.
        shared.tell_helper();
        // What it asked for that still goes stops, as its `stop` would, and
        // its mute is let go.
        if revoked.was {
            shared.parts.lock().expect("parts").gone(client, now);
        }
        // In effect now either way; a failed save is said, since a restart
        // before a save succeeds would bring the key back.
        let answer = match revoked.saved {
            Ok(()) => json!({"revoked": revoked.was, "saved": true}),
            Err(error) => json!({
                "revoked": revoked.was,
                "saved": false,
                "error": format!("not saved yet, so a restart now would bring it back: {error}"),
            }),
        };
        // Refused in memory either way, so its connections go now.
        shared.close_client(client, CLOSED_REVOKED);
        return answer;
    }
    // What the app's grants screen may offer: whether a camera or microphone
    // stream is usable here (`system.info`'s `developer`).
    if asked.get("features") == Some(&json!(true)) {
        let features = *shared.features.lock().expect("features");
        return json!({
            "camera": features.camera,
            "microphone": features.microphone,
            "speaker": features.speaker,
        });
    }
    // The computers' daily notes counts (C157): for the voice alone, only
    // the pairings the side file marks as the owner's app's, counts only.
    if let Some(counts) = asked.get(crate::paired_by::OP) {
        if !from_the_voice {
            return json!({"error": "only the voice reads the computers' notes counts"});
        }
        let Some(since_ms) = counts.get("since_unix_ms").and_then(Value::as_u64) else {
            return json!({"error": "note_changes: since_unix_ms, a number of milliseconds"});
        };
        // The side file is read off the door's lock.
        let state = {
            let door = shared.door.lock().expect("door");
            door.notes()
                .and_then(|notes| notes.folder().parent())
                .map(std::path::Path::to_path_buf)
        };
        let marks = state
            .as_deref()
            .map(crate::paired_by::app_paired)
            .unwrap_or_default();
        let door = shared.door.lock().expect("door");
        return crate::paired_by::note_changes(
            &door.clients().clients,
            &marks,
            door.notes(),
            since_ms,
        );
    }
    if asked.get("clients").is_some() {
        let door = shared.door.lock().expect("door");
        let clients: Vec<Value> = door
            .clients()
            .clients
            .iter()
            .map(|client| {
                json!({
                    "id": client.id,
                    "name": client.name,
                    "grants": client.grants,
                    "paired_at": client.paired_at,
                    "paired_at_unix_ms": client.paired_at.saturating_mul(1_000),
                })
            })
            .collect();
        // The words for every grant this build knows, once: the app shows them for
        // a grant it has no label of its own for.
        return json!({
            "clients": clients,
            "shown": Grant::shown_all(),
            "listening": shared.listening.load(Ordering::Relaxed),
        });
    }
    json!({"error": "ask for code, set_grants, cancel_code, take_back, revoke, clients, note_changes, task_yes_record, task_yes_check, task_yes_forget, app_yes_record, app_yes_take, app_state, app_settings_set or notes_forget_skills"})
}

/// Who says the spoken pin check, as the voice's say socket and a `stop`
/// know it: the lamp itself, never a computer.
const PIN_SPEAKER: &str = "lamp";

/// The spoken pin check (#5299): the first 8 characters of the lamp's pin,
/// the fingerprint of the certificate a computer will trust, said aloud in
/// two groups of four so the owner can match them with the app's. Whether
/// the voice took the line; the pin is in no journal line.
fn said_pin(shared: &Shared, now: u64) -> bool {
    let said = shared.parts.lock().expect("parts").act(
        PIN_SPEAKER,
        0,
        &Op::Say {
            text: spoken_pin(&shared.pin),
            rephrase: None,
        },
        now,
    );
    match said {
        Ok(_) => {
            eprintln!("lamp-control: the pairing check was given to the voice");
            true
        }
        Err(error) => {
            eprintln!(
                "lamp-control: the pairing check was not said: {}",
                error.why
            );
            false
        }
    }
}

/// The words of the spoken pin check: "My pairing check is 3 F 9 A, 0 B 2 C."
pub fn spoken_pin(pin: &str) -> String {
    let characters: Vec<String> = pin
        .chars()
        .take(8)
        .map(|character| character.to_ascii_uppercase().to_string())
        .collect();
    let (first, second) = characters.split_at(characters.len().min(4));
    format!(
        "My pairing check is {}, {}.",
        first.join(" "),
        second.join(" ")
    )
}

/// Milliseconds since the epoch, by the lamp's wall clock.
fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

/// The bus topics the door reads, each subscribed on its own thread, every
/// message handed to `watch` and what it means delivered.
pub const TOPICS: [&str; 24] = [
    "humans/faces/tracked",
    "humans/hands/tracked",
    "room/stood_up",
    "name/heard",
    "voice/heard",
    "voice/line",
    "ears/classes",
    "controls/gesture",
    "body/hand",
    "voice/state",
    "lamp/pause",
    "voice/mute",
    "voice/privacy",
    "light/state",
    "light/drawn",
    "mood/state",
    "controls/touch",
    "controls/pet",
    "air/state",
    "board/state",
    "speaker/volume",
    "body/limits",
    "body/joint_states",
    "diagnostics",
];

/// Subscribes to [`TOPICS`] on the bus at `bus`, and hands every message to
/// `watch`, delivering what it means through `shared` on the runtime of
/// the caller.
pub fn watch_bus(
    bus: &lamp_bus::Bus,
    watch: Arc<Mutex<Watch>>,
    shared: Arc<Shared>,
) -> std::io::Result<()> {
    let (sent, mut taken) = mpsc::unbounded_channel::<(String, Value, u64)>();
    for topic in TOPICS {
        let mut subscriber = bus.subscribe(topic, "control")?;
        let sent = sent.clone();
        let clock = shared.clone();
        std::thread::spawn(move || {
            // A payload that can't be read is passed over, said once per
            // topic so a lamp shows why its events stopped (ten's
            // phrase.heard finding on lamp-75c9, 9 Nov).
            let mut unread_said = false;
            // What `watch` last read from this topic, and when: a state
            // message that says the same is passed over here, not handed on
            // (lamp-75c9's idle CPU was `voice/privacy`'s hundred a second),
            // but a repeat still goes on now and then for `Watch::lapse`.
            let mut kept: Option<(Value, u64)> = None;
            loop {
                match subscriber.recv(Duration::from_secs(1)) {
                    Ok(Some(message)) => {
                        let payload = match message.json() {
                            Ok(payload) => payload,
                            Err(error) => {
                                if !unread_said {
                                    unread_said = true;
                                    eprintln!(
                                        "lamp-control: {topic}: a message not read, passed over: {error}"
                                    );
                                }
                                continue;
                            }
                        };
                        // When it came, not when the runtime gets to it: a
                        // runtime held up (a slow save) mustn't make a lease
                        // renewed in time look late (Fourteen's P3 on #4041).
                        let now_us = clock.now_us();
                        if let Some(key) = Watch::kept_of(topic, &payload) {
                            if Watch::passes_over(kept.as_ref(), &key, now_us) {
                                continue;
                            }
                            kept = Some((key, now_us));
                        }
                        if sent.send((topic.to_owned(), payload, now_us)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        });
    }
    tokio::spawn(async move {
        // A privacy lease that stops coming lapses with no message to say
        // so: checked every LEASE_TICK, and only once every message already
        // come is taken (`biased`), so a stall never judges a lease before
        // its renewal waiting in the queue.
        let mut tick = tokio::time::interval(LEASE_TICK);
        loop {
            let outs = tokio::select! {
                biased;
                taken = taken.recv() => {
                    let Some((topic, payload, came_us)) = taken else { return };
                    watch.lock().expect("watch").take(&topic, &payload, came_us)
                }
                _ = tick.tick() => watch.lock().expect("watch").lapse(shared.now_us()),
            };
            shared.deliver(outs);
        }
    });
    Ok(())
}

/// `at` as RFC 3339 in UTC, to the second (`2026-10-27T08:30:01Z`).
pub fn rfc3339_utc(at: std::time::SystemTime) -> String {
    let seconds = at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0);
    let days = seconds / 86_400;
    let rest = seconds % 86_400;
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_sends_no_tls_session_tickets() {
        let dir = std::env::temp_dir().join(format!("door-tickets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let identity = crate::cert::load_or_make(&dir, "lamp-test").unwrap();
        assert_eq!(acceptor(&identity).unwrap().config().send_tls13_tickets, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 64 KiB for every frame on every door, but a `pose` said after hello
    /// on a door that takes one, to 256 KiB; the remote door reads 64 KiB
    /// at most (Heron's P2 on #7972).
    #[test]
    fn only_a_pose_after_hello_on_a_local_door_passes_64_kib() {
        assert_eq!(transport_max(false, true), 64 * 1024);
        assert_eq!(transport_max(true, true), 256 * 1024);
        let pose = json!({"id": 1, "op": "pose", "jpeg": "A".repeat(100 * 1024)}).to_string();
        let other =
            json!({"id": 1, "op": "notes.set", "key": "k", "value": "A".repeat(100 * 1024)})
                .to_string();
        let small = json!({"id": 1, "op": "get", "state": ["lamp"]}).to_string();
        // Any small frame, anywhere.
        for (door, hello) in [(false, false), (false, true), (true, false), (true, true)] {
            assert!(frame_taken(small.len(), door, hello, &small));
        }
        assert!(frame_taken(pose.len(), true, true, &pose));
        // The remote door (and the agent's and a run's).
        assert!(!frame_taken(pose.len(), false, true, &pose));
        // Before hello.
        assert!(!frame_taken(pose.len(), true, false, &pose));
        // Another op.
        assert!(!frame_taken(other.len(), true, true, &other));
        // A pose past its own cap.
        let huge = json!({"op": "pose", "jpeg": "A".repeat(POSE_FRAME_MAX)}).to_string();
        assert!(!frame_taken(huge.len(), true, true, &huge));
        assert!(!frame_taken(FRAME_MAX + 1, true, true, "not json"));
    }

    /// A door whose journal lines go to the list it gives back, and one
    /// connection on it, hello'd as `c_1` with the body grant, subscribed
    /// to `body.state` and `touch`, that never reads what is sent it.
    #[allow(clippy::type_complexity)]
    fn stalled() -> (
        Arc<Shared>,
        Arc<Mutex<Vec<String>>>,
        mpsc::UnboundedReceiver<Outgoing>,
        watch::Receiver<Option<Value>>,
    ) {
        stalled_keeping(None)
    }

    /// [`stalled`] with the computers' notes and clips kept under `state`.
    #[allow(clippy::type_complexity)]
    fn stalled_keeping(
        state: Option<&std::path::Path>,
    ) -> (
        Arc<Shared>,
        Arc<Mutex<Vec<String>>>,
        mpsc::UnboundedReceiver<Outgoing>,
        watch::Receiver<Option<Value>>,
    ) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let into = lines.clone();
        let door = Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        )
        .with_journal(crate::journal::Journal::to(move |line| {
            into.lock().unwrap().push(line.to_owned());
        }));
        let door = match state {
            Some(state) => door
                .with_notes_folder(state.join("notes"))
                .with_sound_folder(state.join("sounds")),
            None => door,
        };
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        let (outbox, inbox) = mpsc::unbounded_channel();
        let (frames, _) = mpsc::channel(FRAMES_QUEUED);
        let (body_state, newest) = watch::channel(None);
        shared.open.lock().unwrap().insert(
            1,
            Open {
                client: Some("c_1".to_owned()),
                outbox,
                frames,
                events: [EventKind::BodyState, EventKind::Touch].into(),
                phrases: Vec::new(),
                grants: [Grant::Body].into(),
                body_state,
            },
        );
        (shared, lines, inbox, newest)
    }

    /// #8406: the voice's call goes to a running app whose tools list it,
    /// one in flight, as `app.call`; every end is told to the voice once:
    /// the lamp's word, the app's answer, a `timeout` after 4.5 s (the app
    /// told `app.call.stopped`), and its app's last connection closing.
    #[test]
    fn a_call_goes_to_a_running_app_and_each_end_is_told_to_the_voice_once() {
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_on.lock().unwrap() = || true;
        let told = Arc::new(Mutex::new(Vec::<lamp_msgs::AppCalled>::new()));
        let into = told.clone();
        shared.set_called_sink(Arc::new(move |called: &lamp_msgs::AppCalled| {
            into.lock().unwrap().push(called.clone());
        }));
        let taken = || std::mem::take(&mut *told.lock().unwrap());
        let (outbox, mut app_inbox) = mpsc::unbounded_channel();
        let (frames, _) = mpsc::channel(FRAMES_QUEUED);
        let (body_state, _) = watch::channel(None);
        shared.open.lock().unwrap().insert(
            9,
            Open {
                client: Some(crate::app_socket::app_client("gym-coach")),
                outbox,
                frames,
                events: Default::default(),
                phrases: Vec::new(),
                grants: Default::default(),
                body_state,
            },
        );
        let call = |n: u64| lamp_msgs::AppCall {
            call: format!("app-1-2-{n}"),
            app: "gym-coach".into(),
            name: "set_plan".into(),
            args: json!({"sets": 3}),
        };
        let word = |called: Vec<lamp_msgs::AppCalled>| {
            assert_eq!(called.len(), 1, "{called:?}");
            called[0].error.clone()
        };
        let t0 = std::time::Instant::now();
        // Not running, then running without the tool listed.
        assert_eq!(shared.send_call(&call(1), true, t0), Err("not running"));
        assert_eq!(word(taken()).as_deref(), Some("not running"));
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        assert_eq!(shared.send_call(&call(2), false, t0), Err("unknown tool"));
        assert_eq!(word(taken()).as_deref(), Some("unknown tool"));
        assert!(app_inbox.try_recv().is_err(), "nothing sent yet");
        // Sent, then a second while it is in flight is busy.
        assert_eq!(shared.send_call(&call(3), true, t0), Ok(()));
        assert_eq!(
            app_inbox.try_recv().unwrap().value,
            json!({"ev": "app.call", "call": "app-1-2-3", "name": "set_plan", "args": {"sets": 3}})
        );
        assert!(taken().is_empty());
        assert_eq!(shared.send_call(&call(4), true, t0), Err("busy"));
        assert_eq!(word(taken()).as_deref(), Some("busy"));
        // The same call published again (Twelve's P3 3 on #8496): neither
        // sent to the app again nor ended for the voice, whose answer is the
        // first one's.
        assert_eq!(
            shared.send_call(&call(3), true, t0),
            Err(crate::app_yes::ALREADY)
        );
        assert!(taken().is_empty(), "no word told for it");
        assert!(app_inbox.try_recv().is_err(), "not sent twice");
        // Nothing past its 4.5 s yet; then a timeout, the app told it.
        shared.sweep_calls(t0 + std::time::Duration::from_millis(4_400));
        assert!(taken().is_empty());
        shared.sweep_calls(t0 + crate::app_yes::CALL_FOR);
        assert_eq!(word(taken()).as_deref(), Some("timeout"));
        assert_eq!(
            app_inbox.try_recv().unwrap().value,
            json!({"ev": "app.call.stopped", "call": "app-1-2-3", "why": "timeout"})
        );
        // Answered: the result told once, by the next drain.
        let t1 = t0 + std::time::Duration::from_secs(10);
        assert_eq!(shared.send_call(&call(5), true, t1), Ok(()));
        let _ = app_inbox.try_recv();
        let frame = json!({"id": 7, "op": "app.answer", "call": "app-1-2-5", "result": {"ok": 1}});
        let reply = {
            let mut apps = shared.apps.lock().unwrap();
            crate::app_calls::answer_op(
                &mut apps.1,
                "gym-coach",
                frame.as_object().unwrap(),
                7,
                true,
                t1,
            )
        };
        assert_eq!(reply["taken"], true);
        shared.sweep_calls(t1);
        let answered = taken();
        assert_eq!(answered.len(), 1);
        assert_eq!(answered[0].result, Some(json!({"ok": 1})));
        shared.sweep_calls(t1);
        assert!(taken().is_empty(), "once");
        // In flight when its app's last connection goes: told at once.
        assert_eq!(shared.send_call(&call(6), true, t1), Ok(()));
        let called = {
            let mut apps = shared.apps.lock().unwrap();
            apps.1.connection("gym-coach", false);
            apps.1.drain_called()
        };
        assert_eq!(called.len(), 1);
        assert_eq!(called[0].error.as_deref(), Some("timeout"));
    }

    /// Twelve's P3 on #8496: a call that times out inside a late answer (or a
    /// new call), before any sweep, is still told to its app as
    /// `app.call.stopped` by the next sweep, and to the voice once.
    #[test]
    fn a_call_timed_out_by_a_late_answer_is_still_told_to_its_app() {
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_on.lock().unwrap() = || true;
        let told = Arc::new(Mutex::new(Vec::<lamp_msgs::AppCalled>::new()));
        let into = told.clone();
        shared.set_called_sink(Arc::new(move |called: &lamp_msgs::AppCalled| {
            into.lock().unwrap().push(called.clone());
        }));
        let (outbox, mut app_inbox) = mpsc::unbounded_channel();
        let (frames, _) = mpsc::channel(FRAMES_QUEUED);
        let (body_state, _) = watch::channel(None);
        shared.open.lock().unwrap().insert(
            9,
            Open {
                client: Some(crate::app_socket::app_client("gym-coach")),
                outbox,
                frames,
                events: Default::default(),
                phrases: Vec::new(),
                grants: Default::default(),
                body_state,
            },
        );
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        let call = |n: u64| lamp_msgs::AppCall {
            call: format!("app-1-2-{n}"),
            app: "gym-coach".into(),
            name: "set_plan".into(),
            args: json!({}),
        };
        let t0 = std::time::Instant::now();
        let late = t0 + crate::app_yes::CALL_FOR + std::time::Duration::from_millis(1);
        for (n, by_answer) in [(1, true), (2, false)] {
            let at = t0 + std::time::Duration::from_secs(10 * n);
            let past = late + std::time::Duration::from_secs(10 * n);
            assert_eq!(shared.send_call(&call(n), true, at), Ok(()));
            assert_eq!(app_inbox.try_recv().unwrap().value["ev"], "app.call");
            if by_answer {
                // The answer comes just past the wait, with no sweep first.
                let frame = json!({"id": 7, "op": "app.answer", "call": format!("app-1-2-{n}"), "result": {}});
                let mut apps = shared.apps.lock().unwrap();
                let reply = crate::app_calls::answer_op(
                    &mut apps.1,
                    "gym-coach",
                    frame.as_object().unwrap(),
                    7,
                    true,
                    past,
                );
                assert_eq!(reply["taken"], false);
            } else {
                // A new call comes just past the wait: the old one ends, and
                // the new one is sent.
                assert_eq!(shared.send_call(&call(n + 10), true, past), Ok(()));
                assert_eq!(
                    app_inbox.try_recv().unwrap().value["call"],
                    format!("app-1-2-{}", n + 10)
                );
            }
            assert!(app_inbox.try_recv().is_err(), "not told before the sweep");
            shared.sweep_calls(past);
            assert_eq!(
                app_inbox.try_recv().unwrap().value,
                json!({"ev": "app.call.stopped", "call": format!("app-1-2-{n}"), "why": "timeout"})
            );
            let ended = std::mem::take(&mut *told.lock().unwrap());
            assert_eq!(ended.len(), 1, "{ended:?}");
            assert_eq!(ended[0].error.as_deref(), Some("timeout"));
            shared.sweep_calls(past);
            assert!(app_inbox.try_recv().is_err(), "told once");
            // The new call of the second case is ended, out of the way.
            shared.sweep_calls(past + crate::app_yes::CALL_FOR);
            let _ = app_inbox.try_recv();
            told.lock().unwrap().clear();
        }
    }

    /// #8726: a turn's record is told to a running app that holds `turns`,
    /// and to no other; it holds no text.
    #[test]
    fn a_turn_record_goes_only_to_a_running_app_that_holds_turns() {
        let apps_dir =
            std::env::temp_dir().join(format!("lampos-turn-offer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&apps_dir);
        for (name, grants) in [
            ("doctor", json!(["turns", "report"])),
            ("plain", json!(["hear"])),
        ] {
            let dir = apps_dir.join(name).join("current");
            std::fs::create_dir_all(&dir).unwrap();
            let manifest = json!({
                "format": 2, "kind": "app", "name": name, "title": "T", "version": "1.0.0",
                "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
                "grants": grants, "triggers": [], "settings": [], "files": []
            });
            std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
        }
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_dir.lock().unwrap() = apps_dir.clone();
        *shared.apps_on.lock().unwrap() = || true;
        let mut inboxes = Vec::new();
        for (id, name) in [(9, "doctor"), (10, "plain")] {
            let (outbox, inbox) = mpsc::unbounded_channel();
            let (frames, _) = mpsc::channel(FRAMES_QUEUED);
            let (body_state, _) = watch::channel(None);
            shared.open.lock().unwrap().insert(
                id,
                Open {
                    client: Some(crate::app_socket::app_client(name)),
                    outbox,
                    frames,
                    events: Default::default(),
                    phrases: Vec::new(),
                    grants: Default::default(),
                    body_state,
                },
            );
            inboxes.push(inbox);
        }
        // A version 2 record, as the voice tells it now (#8830).
        let mut record: lamp_msgs::doctor::TurnRecord = serde_json::from_value(json!({
            "turn": 3, "at_min": 29_000_000, "heard_to_first_sound_ms": 1_800, "cut_ins": null,
            "tool_calls": 0, "tool_timeouts": 0, "tool_errors": 0, "outcome": "answered",
            "words_heard": 5, "words_said": 4, "heard_wrongly": false, "name_missed": false,
            "held_then_repeated": false, "failed": [], "proofs": [], "route": "unknown", "build": 1
        }))
        .unwrap();
        record.epoch = 0x5eed;
        record.seq = 1;
        record.terminal = lamp_msgs::doctor::Terminal::Completed;
        record.build_id = Some("3e8af97d64bd".into());
        assert!(record.check().is_ok());
        // Not running: nobody is told.
        assert_eq!(shared.offer_turn(&record), 0);
        for name in ["doctor", "plain"] {
            shared.apps.lock().unwrap().1.connection(name, true);
        }
        assert_eq!(shared.offer_turn(&record), 1);
        let event = inboxes[0].try_recv().expect("the doctor is told").value;
        assert_eq!(event["ev"], "turns.finished");
        assert_eq!(event["turn"], 3);
        assert_eq!(event["outcome"], "answered");
        assert!(
            inboxes[1].try_recv().is_err(),
            "an app without turns is not"
        );
        // Version 1's fields only: the epoch, the sequence and the rest of
        // version 2 stay on the lamp.
        for (key, _) in event.as_object().unwrap() {
            assert!(
                lamp_msgs::doctor::TurnRecord::APP_FIELDS.contains(&key.as_str()),
                "{key}"
            );
        }
        for kept in [
            "epoch",
            "seq",
            "terminal",
            "build_id",
            "admission",
            "clock_set",
        ] {
            assert!(event.get(kept).is_none(), "{kept}");
        }
        // Whatever it holds, no field of it is text.
        for (key, value) in event.as_object().unwrap() {
            assert!(
                !value.is_string() || ["ev", "outcome", "route"].contains(&key.as_str()),
                "{key}"
            );
        }
        // Apps off: nobody is told.
        *shared.apps_on.lock().unwrap() = || false;
        assert_eq!(shared.offer_turn(&record), 0);
        let _ = std::fs::remove_dir_all(&apps_dir);
    }

    /// #7415 piece 3b-2b: a trigger the voice holds is offered to an app only
    /// when apps are on, the app is running and its manifest has those exact
    /// words; the app's `app.took` within 3 s, once, is told to the voice.
    #[test]
    fn a_trigger_is_offered_to_a_running_app_and_its_took_is_told_once() {
        let apps_dir =
            std::env::temp_dir().join(format!("lampos-trigger-offer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&apps_dir);
        let dir = apps_dir.join("demo").join("current");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "format": 2, "kind": "app", "name": "demo", "title": "T", "version": "1.0.0",
            "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
            "grants": ["hear"], "triggers": ["start english practice"], "settings": [], "files": []
        });
        std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_dir.lock().unwrap() = apps_dir.clone();
        *shared.apps_on.lock().unwrap() = || true;
        let (outbox, mut app_inbox) = mpsc::unbounded_channel();
        let (frames, _) = mpsc::channel(FRAMES_QUEUED);
        let (body_state, _) = watch::channel(None);
        shared.open.lock().unwrap().insert(
            9,
            Open {
                client: Some(crate::app_socket::app_client("demo")),
                outbox,
                frames,
                events: Default::default(),
                phrases: Vec::new(),
                grants: Default::default(),
                body_state,
            },
        );
        let said = |app: &str, trigger: &str, turn: u64| lamp_msgs::AppTrigger {
            turn,
            app: app.to_owned(),
            trigger: trigger.to_owned(),
            phrase: trigger.to_owned(),
            at_ms: 1,
        };
        // Not running: never offered, and never listed.
        assert!(!shared.offer_trigger(&said("demo", "start english practice", 7)));
        assert!(shared.running_triggers().apps.is_empty());
        shared.apps.lock().unwrap().1.connection("demo", true);
        // Running: listed with its manifest's words, and offered them only.
        let listed = shared.running_triggers();
        assert_eq!(listed.apps.len(), 1);
        assert_eq!(listed.apps[0].triggers, vec!["start english practice"]);
        assert!(!shared.offer_trigger(&said("demo", "start english lesson", 7)));
        assert!(!shared.offer_trigger(&said("other", "start english practice", 7)));
        assert!(app_inbox.try_recv().is_err(), "nothing was offered yet");
        assert!(shared.offer_trigger(&said("demo", "start english practice", 7)));
        let event = app_inbox.try_recv().expect("the app is told").value;
        assert_eq!(event["ev"], "app.trigger");
        assert_eq!(event["turn"], "7");
        assert_eq!(event["trigger"], "start english practice");
        // The app takes it: told to the voice once, a second took is not.
        let t0 = std::time::Instant::now();
        let took = |turn: &str, at: u64| {
            let apps_dir = shared.apps_dir.lock().unwrap().clone();
            let place = crate::app_yes::Place {
                apps: &apps_dir,
                state: None,
            };
            let frame = json!({"id": 1, "op": "app.took", "turn": turn});
            let mut apps = shared.apps.lock().unwrap();
            let reply = crate::app_socket::answer(
                &mut apps.1,
                &place,
                "demo",
                frame.as_object().unwrap(),
                true,
                t0 + std::time::Duration::from_secs(at),
            )
            .unwrap();
            assert_eq!(reply["ok"], true, "{reply}");
            apps.1.drain_took()
        };
        assert_eq!(took("7", 1), vec![("demo".to_owned(), 7)]);
        assert!(took("7", 2).is_empty(), "once");
        // A turn never offered, and one taken after the hold, are no took.
        assert!(took("8", 3).is_empty());
        assert!(shared.offer_trigger(&said("demo", "start english practice", 9)));
        assert!(took("9", 10).is_empty(), "late");
        // The reply says whether the turn counted: a late or unoffered one is
        // `taken: false`, and the app must not speak for it.
        {
            let apps_dir = shared.apps_dir.lock().unwrap().clone();
            let place = crate::app_yes::Place {
                apps: &apps_dir,
                state: None,
            };
            let reply_at = |turn: &str, at: u64| {
                let frame = json!({"id": 1, "op": "app.took", "turn": turn});
                let mut apps = shared.apps.lock().unwrap();
                let reply = crate::app_socket::answer(
                    &mut apps.1,
                    &place,
                    "demo",
                    frame.as_object().unwrap(),
                    true,
                    t0 + std::time::Duration::from_secs(at),
                )
                .unwrap();
                apps.1.drain_took();
                reply
            };
            assert!(shared.offer_trigger(&said("demo", "start english practice", 30)));
            // Long past the offer's 3 s, and apart from the calls before it
            // by the rate's tenth of a second.
            assert_eq!(reply_at("30", 30)["taken"], false, "late");
            assert_eq!(reply_at("31", 31)["taken"], false, "never offered");
            // Offered at 40 s on this clock, taken at 41 s: counted.
            shared.apps.lock().unwrap().1.offer(
                "demo",
                32,
                t0 + std::time::Duration::from_secs(40),
            );
            assert_eq!(reply_at("32", 41)["taken"], true);
        }
        // A phrase that is not the trigger's own words is not offered.
        assert!(!shared.offer_trigger(&lamp_msgs::AppTrigger {
            phrase: "please start english practice".into(),
            ..said("demo", "start english practice", 33)
        }));
        // With the offers kept full, one more is not sent (and not counted).
        {
            let mut apps = shared.apps.lock().unwrap();
            let now = std::time::Instant::now();
            for turn in 100..100 + crate::app_yes::MOST_OFFERED as u64 {
                apps.1.offer("demo", turn, now);
            }
        }
        while app_inbox.try_recv().is_ok() {}
        assert!(!shared.offer_trigger(&said("demo", "start english practice", 34)));
        assert!(app_inbox.try_recv().is_err(), "nothing was sent");
        shared.apps.lock().unwrap().1.forget_run("demo");
        // An app's `say` within the hold takes the newest turn offered it,
        // once; one after the hold, or of an app never offered, takes none.
        assert!(shared.offer_trigger(&said("demo", "start english practice", 21)));
        {
            let mut apps = shared.apps.lock().unwrap();
            let now = std::time::Instant::now();
            assert!(!apps.1.took_by_say("other", now));
            assert!(apps.1.took_by_say("demo", now));
            assert!(!apps.1.took_by_say("demo", now), "once");
            assert_eq!(apps.1.drain_took(), vec![("demo".to_owned(), 21)]);
        }
        assert!(shared.offer_trigger(&said("demo", "start english practice", 22)));
        {
            let mut apps = shared.apps.lock().unwrap();
            let late = std::time::Instant::now() + std::time::Duration::from_secs(30);
            assert!(!apps.1.took_by_say("demo", late), "after the hold");
            assert!(apps.1.drain_took().is_empty());
        }
        // Apps off: nothing offered.
        *shared.apps_on.lock().unwrap() = || false;
        assert!(!shared.offer_trigger(&said("demo", "start english practice", 10)));
        // The app's last socket closing takes what was offered with it.
        *shared.apps_on.lock().unwrap() = || true;
        assert!(shared.offer_trigger(&said("demo", "start english practice", 11)));
        shared.apps.lock().unwrap().1.connection("demo", false);
        assert!(shared.running_triggers().apps.is_empty());
        shared.apps.lock().unwrap().1.connection("demo", true);
        assert!(took("11", 60).is_empty(), "the run ended");
    }

    /// #7415 piece 3b-2b, with no app running (every lamp that has none): no
    /// trigger is listed, none is offered to anyone, and nothing is held, so
    /// the voice's path is the one it had.
    #[test]
    fn with_no_running_app_nothing_is_listed_offered_or_held() {
        let apps_dir =
            std::env::temp_dir().join(format!("lampos-trigger-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&apps_dir);
        // An app installed with a trigger, but not running.
        let dir = apps_dir.join("demo").join("current");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "format": 2, "kind": "app", "name": "demo", "title": "T", "version": "1.0.0",
            "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
            "grants": ["hear"], "triggers": ["start english practice"], "settings": [], "files": []
        });
        std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
        let (shared, _lines, mut inbox, _newest) = stalled_keeping(None);
        *shared.apps_dir.lock().unwrap() = apps_dir;
        *shared.apps_on.lock().unwrap() = || true;
        assert!(shared.running_triggers().apps.is_empty());
        let said = lamp_msgs::AppTrigger {
            turn: 1,
            app: "demo".into(),
            trigger: "start english practice".into(),
            phrase: "start english practice".into(),
            at_ms: 1,
        };
        assert!(!shared.offer_trigger(&said));
        assert!(inbox.try_recv().is_err(), "no connection was told anything");
        let mut apps = shared.apps.lock().unwrap();
        assert!(apps.1.running().is_empty());
        assert!(
            !apps.1.took_turn("demo", "1", std::time::Instant::now()),
            "nothing was offered, so nothing is taken"
        );
        assert!(apps.1.drain_took().is_empty());
    }

    /// #7415 piece 3b-2b on a real bus: the running app's triggers are said on
    /// `apps/triggers`, the voice's `apps/trigger` reaches the app as
    /// `app.trigger`, and a turn the app took is said on `apps/took`.
    #[test]
    fn the_bus_side_says_the_triggers_offers_one_and_tells_a_took() {
        use lamp_msgs::{AppTook, AppTrigger, AppTriggers};
        let base = std::env::temp_dir().join(format!("lampos-trigger-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let apps_dir = base.join("apps");
        let dir = apps_dir.join("demo").join("current");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "format": 2, "kind": "app", "name": "demo", "title": "T", "version": "1.0.0",
            "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
            "grants": ["hear"], "triggers": ["start english practice"], "settings": [], "files": []
        });
        std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
        let bus = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_dir.lock().unwrap() = apps_dir;
        *shared.apps_on.lock().unwrap() = || true;
        let (outbox, mut app_inbox) = mpsc::unbounded_channel();
        let (frames, _) = mpsc::channel(FRAMES_QUEUED);
        let (body_state, _) = watch::channel(None);
        shared.open.lock().unwrap().insert(
            9,
            Open {
                client: Some(crate::app_socket::app_client("demo")),
                outbox,
                frames,
                events: Default::default(),
                phrases: Vec::new(),
                grants: Default::default(),
                body_state,
            },
        );
        shared.apps.lock().unwrap().1.connection("demo", true);
        let mut took_reader = bus.subscribe(AppTook::TOPIC, "test").unwrap();
        crate::app_triggers::start(&bus, shared.clone());
        let until = |what: &str, mut ready: Box<dyn FnMut() -> bool>| {
            let start = std::time::Instant::now();
            while !ready() {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
            start.elapsed()
        };
        // The list is said, with the running app's words.
        let reader = lamp_bus::Bus::new(base.join("bus")).unwrap();
        until(
            "apps/triggers said",
            Box::new(move || {
                reader
                    .latest(AppTriggers::TOPIC)
                    .ok()
                    .flatten()
                    .and_then(|m| m.parse::<AppTriggers>().ok())
                    .is_some_and(|list| {
                        list.apps.len() == 1
                            && list.apps[0].triggers == vec!["start english practice"]
                    })
            }),
        );
        // The voice's word reaches the app.
        let mut voice = bus
            .publisher_declared(AppTrigger::TOPIC, &AppTrigger::declaration(), "voice")
            .unwrap();
        // The listener may bind just after the first look: said again until offered.
        let sent = std::time::Instant::now();
        let mut event = None;
        while event.is_none() && sent.elapsed() < Duration::from_secs(5) {
            voice
                .publish_json(
                    lamp_ipc::monotonic_us(),
                    &AppTrigger {
                        turn: 5,
                        app: "demo".into(),
                        trigger: "start english practice".into(),
                        phrase: "start english practice".into(),
                        at_ms: 1,
                    },
                )
                .unwrap();
            let waited = std::time::Instant::now();
            while waited.elapsed() < Duration::from_millis(300) {
                if let Ok(outgoing) = app_inbox.try_recv() {
                    let seen = outgoing.value;
                    event = Some((seen, sent.elapsed()));
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let (event, took_us) = event.expect("the app was offered the trigger");
        eprintln!("apps/trigger to the app's frame: {took_us:?}");
        assert_eq!(event["ev"], "app.trigger");
        assert_eq!(event["turn"], "5");
        // A turn the app took is said to the voice.
        let sink = shared.took_sink.lock().unwrap().clone().expect("the sink");
        sink("demo", 5);
        let said = took_reader
            .recv(Duration::from_secs(5))
            .unwrap()
            .expect("apps/took said");
        let took: AppTook = said.parse().unwrap();
        assert_eq!((took.app.as_str(), took.turn), ("demo", 5));
    }

    /// #8386 on a real bus: a running app whose manifest names `tools` has
    /// its checked tools said on `apps/tools`, the voice's own topic and
    /// type, with its session's start; once it stops, they are gone.
    #[test]
    fn a_running_apps_tools_file_is_said_on_apps_tools_and_gone_when_it_stops() {
        use lamp_msgs::AppTools;
        let base = std::env::temp_dir().join(format!("lampos-tools-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let apps_dir = base.join("apps");
        let dir = apps_dir.join("gym-coach").join("current");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "format": 2, "kind": "app", "name": "gym-coach", "title": "Gym Coach", "version": "2.0.0",
            "min_build": 1, "runtime": {"name": "python3", "entry": "coach"},
            "grants": ["hear", "speak"], "triggers": [], "settings": [], "files": [],
            "tools": "tools.json"
        });
        std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
        std::fs::write(
            dir.join("tools.json"),
            json!({"tools": [{
                "name": "set_plan",
                "description": "Set the weekly training plan.",
                "parameters": {"type": "object",
                    "properties": {"days": {"type": "integer", "minimum": 1, "maximum": 7}},
                    "required": ["days"]}
            }]})
            .to_string(),
        )
        .unwrap();
        let bus = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_dir.lock().unwrap() = apps_dir;
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        crate::app_tools::start(&bus, shared.clone());
        let reader = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let latest = || {
            reader
                .latest(AppTools::TOPIC)
                .ok()
                .flatten()
                .and_then(|m| m.parse::<AppTools>().ok())
        };
        let until = |what: &str, ready: &dyn Fn() -> bool| {
            let start = std::time::Instant::now();
            while !ready() {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until("apps/tools said", &|| {
            latest().is_some_and(|list| list.apps.len() == 1)
        });
        let list = latest().unwrap();
        assert_eq!(list.check(), Ok(()));
        let app = &list.apps[0];
        assert_eq!(
            (app.app.as_str(), app.title.as_str()),
            ("gym-coach", "Gym Coach")
        );
        assert!(app.since_ms > 0);
        assert_eq!(app.tools.len(), 1);
        assert_eq!(app.tools[0].name, "set_plan");
        assert!(!app.tools[0].outside);
        shared.apps.lock().unwrap().1.connection("gym-coach", false);
        until("apps/tools empty once it stops", &|| {
            latest().is_some_and(|list| list.apps.is_empty())
        });
    }

    /// #8386: the phrases told on `apps/tools` are the app's own
    /// connections' that a finished line is told (`hear` and
    /// `phrase.heard`), each once; another app's, or a connection not
    /// listening, are not its.
    #[test]
    fn an_apps_listened_phrases_are_its_own_told_ones() {
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        let connect = |id: u64, app: &str, listens: bool, phrases: &[&str]| {
            let (outbox, _inbox) = mpsc::unbounded_channel();
            let (frames, _) = mpsc::channel(FRAMES_QUEUED);
            let (body_state, _) = watch::channel(None);
            let events: BTreeSet<EventKind> = if listens {
                [EventKind::PhraseHeard].into()
            } else {
                BTreeSet::new()
            };
            shared.open.lock().unwrap().insert(
                id,
                Open {
                    client: Some(crate::app_socket::app_client(app)),
                    outbox,
                    frames,
                    events,
                    phrases: phrases.iter().map(|p| (*p).to_owned()).collect(),
                    grants: [Grant::Hear].into(),
                    body_state,
                },
            );
        };
        connect(1, "gym-coach", true, &["end workout", "next exercise"]);
        connect(2, "gym-coach", true, &["end workout"]);
        connect(3, "gym-coach", false, &["not listened"]);
        connect(4, "english-lessons", true, &["next lesson"]);
        let mut coach = shared.listened_phrases("gym-coach");
        coach.sort();
        assert_eq!(coach, ["end workout", "next exercise"]);
        assert_eq!(shared.listened_phrases("english-lessons"), ["next lesson"]);
        assert!(shared.listened_phrases("timer").is_empty());
    }

    /// The admin op `{"app_forget": NAME}`: the helper's alone, with the switch
    /// on, for an app's name; it clears what is kept and closes the app's open
    /// connections (Heron's P3 on #7793).
    #[test]
    fn app_forget_is_the_helpers_and_closes_the_apps_connections() {
        let state = std::env::temp_dir().join(format!("lampos-forget-op-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(Some(&state));
        let client = crate::app_socket::app_client("demo");
        let connect = |id: u64| {
            let (outbox, _inbox) = mpsc::unbounded_channel();
            let (frames, _) = mpsc::channel(FRAMES_QUEUED);
            let (body_state, _) = watch::channel(None);
            shared.open.lock().unwrap().insert(
                id,
                Open {
                    client: Some(client.clone()),
                    outbox,
                    frames,
                    events: Default::default(),
                    phrases: Vec::new(),
                    grants: Default::default(),
                    body_state,
                },
            );
        };
        connect(7);
        // The door's notes and clips of the app, and of another.
        let notes = crate::notes::Notes::new(state.join("notes"));
        let other = crate::app_socket::app_client("other");
        for who in [&client, &other] {
            match notes.set(who, "k", &json!(1)).unwrap() {
                crate::notes::Step::Later(write) => {
                    write().unwrap();
                }
                crate::notes::Step::Now(_) => {}
            }
            std::fs::create_dir_all(state.join("sounds").join(who)).unwrap();
            std::fs::write(state.join("sounds").join(who).join("a.wav"), b"x").unwrap();
        }
        let note_file = |who: &str| crate::notes::Notes::path(&state.join("notes"), who).unwrap();
        assert!(note_file(&client).is_file() && note_file(&other).is_file());
        // What is kept of the app, and of another: settings, a panel.
        std::fs::write(
            state.join(crate::app_yes::SETTINGS_FILE),
            json!({"demo": {"k": 1}, "other": {"k": 2}}).to_string(),
        )
        .unwrap();
        {
            let mut apps = shared.apps.lock().unwrap();
            let at = std::time::Instant::now();
            apps.1.set_panel("demo", "T", &[], at).unwrap();
            apps.1.set_panel("other", "T", &[], at).unwrap();
        }
        let op = |peer, on, name: &str| forget_app_op(&shared, name, peer, on, Some(&state));
        // Off, or anyone but the helper, or a bad name: refused, nothing closed.
        let off = op(crate::app_yes::Peer::Helper, false, "demo");
        assert_eq!(off["refused"], crate::app_yes::OFF);
        for peer in [
            crate::app_yes::Peer::Cloud,
            crate::app_yes::Peer::Voice,
            crate::app_yes::Peer::Other,
        ] {
            let refused = op(peer, true, "demo");
            assert_eq!(refused["refused"], "not the apps helper", "{peer:?}");
        }
        let bad = op(crate::app_yes::Peer::Helper, true, "../x");
        assert!(bad["refused"].as_str().unwrap().contains("name"), "{bad}");
        assert!(shared.open.lock().unwrap().contains_key(&7));
        assert!(shared.close_reasons.lock().unwrap().is_empty());
        // A refusal forgot nothing.
        assert_eq!(shared.apps.lock().unwrap().1.panel_rev("demo"), Some(1));
        let kept = std::fs::read_to_string(state.join(crate::app_yes::SETTINGS_FILE)).unwrap();
        assert!(kept.contains("demo"), "{kept}");
        // The helper's: its connection closed, with the reason.
        // The boot start finishing a cut remove may send it too.
        let resumed = op(crate::app_yes::Peer::Resume, true, "demo");
        assert_eq!(resumed, json!({"ok": true}));
        connect(7);
        let done = op(crate::app_yes::Peer::Helper, true, "demo");
        assert_eq!(done, json!({"ok": true}));
        assert!(!shared.open.lock().unwrap().contains_key(&7));
        assert_eq!(
            shared.close_reasons.lock().unwrap().get(&7),
            Some(&CLOSED_REMOVED)
        );
        // Its notes and clips are gone too, the other app's stay.
        assert!(!note_file(&client).exists());
        assert!(!state.join("sounds").join(&client).exists());
        assert!(note_file(&other).is_file());
        assert!(state.join("sounds").join(&other).join("a.wav").is_file());
        // What was kept of it is gone and the other app's stays.
        assert_eq!(shared.apps.lock().unwrap().1.panel_rev("demo"), None);
        assert_eq!(shared.apps.lock().unwrap().1.panel_rev("other"), Some(1));
        let kept = std::fs::read_to_string(state.join(crate::app_yes::SETTINGS_FILE)).unwrap();
        assert!(!kept.contains("demo") && kept.contains("other"), "{kept}");
        // Another client of the door is not touched.
        assert!(shared.open.lock().unwrap().contains_key(&1));
        let _ = std::fs::remove_dir_all(&state);
    }

    /// `apps.remember` past the door's checks: told to the voice with the
    /// app's checked name and title, answered by the voice's word once (a
    /// word for another app or none waiting is dropped), unanswered past the
    /// wait, and unanswered at once with no way to the voice.
    #[test]
    fn an_apps_fact_goes_to_the_voice_and_its_word_is_the_answer() {
        use lamp_msgs::app_fact::{AppRemember, AppRemembered, KEPT};
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        let coach = crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym  Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        };
        let (outbox, mut answers) = mpsc::unbounded_channel::<Outgoing>();
        let long = Duration::from_secs(60);
        // No way to the voice: answered now, unavailable.
        let now = shared
            .remember_fact(&coach, 1, "squats".into(), outbox.downgrade(), long)
            .expect("answered now");
        assert_eq!(now["error"]["code"], "unavailable", "{now}");
        let told = Arc::new(Mutex::new(Vec::<AppRemember>::new()));
        let into = told.clone();
        shared.set_remember_sink(Arc::new(move |fact: &AppRemember| {
            into.lock().unwrap().push(fact.clone());
            true
        }));
        let text = "20 Nov 16:47: squats 3×10, 6 too shallow";
        assert!(
            shared
                .remember_fact(&coach, 7, text.into(), outbox.downgrade(), long)
                .is_none()
        );
        let Some(fact) = told.lock().unwrap().pop() else {
            panic!("told the voice")
        };
        assert_eq!(fact.app, "gym-coach");
        assert_eq!(fact.source().unwrap().as_str(), "app:gym-coach");
        assert_eq!(fact.name, "Gym Coach");
        assert_eq!(fact.text, text);
        assert!(fact.check().is_ok());
        assert!(fact.at_unix_ms > 1_700_000_000_000);
        // Another app's word, or one for no ask, is dropped.
        let went = |app: &str, ask: u64, outcome: &str| AppRemembered {
            ask,
            app: app.into(),
            outcome: outcome.into(),
        };
        shared.remembered(&went("other", fact.ask, KEPT));
        shared.remembered(&went("gym-coach", fact.ask + 100, KEPT));
        assert!(answers.try_recv().is_err());
        shared.remembered(&went("gym-coach", fact.ask, KEPT));
        assert_eq!(
            answers.try_recv().unwrap().value,
            json!({"re": 7, "ok": true, "kept": true})
        );
        // Once only.
        shared.remembered(&went("gym-coach", fact.ask, "not_known"));
        assert!(answers.try_recv().is_err());
        // Memory's refusal is the app's, in words.
        assert!(
            shared
                .remember_fact(&coach, 8, "squats".into(), outbox.downgrade(), long)
                .is_none()
        );
        let Some(second) = told.lock().unwrap().pop() else {
            panic!()
        };
        shared.remembered(&went("gym-coach", second.ask, "not_known"));
        let refused = answers.try_recv().unwrap().value;
        assert_eq!(
            (refused["re"].clone(), refused["error"]["code"].clone()),
            (json!(8), json!("refused"))
        );
        // No word in time: unavailable, and a late word is dropped.
        assert!(
            shared
                .remember_fact(
                    &coach,
                    9,
                    "squats".into(),
                    outbox.downgrade(),
                    Duration::from_millis(30)
                )
                .is_none()
        );
        let Some(third) = told.lock().unwrap().pop() else {
            panic!()
        };
        let start = std::time::Instant::now();
        let late = loop {
            if let Ok(outgoing) = answers.try_recv() {
                let answer = outgoing.value;
                break answer;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(late["re"], 9);
        assert_eq!(late["error"]["code"], "unavailable");
        assert_eq!(late["error"]["why"], crate::app_remember::UNANSWERED);
        shared.remembered(&went("gym-coach", third.ask, KEPT));
        assert!(answers.try_recv().is_err());
        // A sink that could not send: answered now.
        shared.set_remember_sink(Arc::new(|_| false));
        let failed = shared
            .remember_fact(&coach, 10, "squats".into(), outbox.downgrade(), long)
            .expect("answered now");
        assert_eq!(failed["error"]["code"], "unavailable");
        assert!(shared.remember_waiting.lock().unwrap().is_empty());
    }

    /// The gates: the switch, the grant and the privacy switch as the door
    /// reads them; no privacy reading at all counts as private.
    #[test]
    fn an_apps_fact_is_judged_by_the_switch_the_grant_and_privacy() {
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_on.lock().unwrap() = || true;
        shared.set_remember_on(|| true);
        let mut coach = crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        };
        let gates = shared.remember_gates(&coach);
        assert!(gates.apps && gates.on && gates.granted && gates.private);
        let private = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reads = private.clone();
        shared.set_private(Arc::new(move || reads.load(Ordering::SeqCst)));
        assert!(!shared.remember_gates(&coach).private);
        private.store(true, Ordering::SeqCst);
        assert!(shared.remember_gates(&coach).private);
        coach.remember = false;
        assert!(!shared.remember_gates(&coach).granted);
        shared.set_remember_on(|| false);
        assert!(!shared.remember_gates(&coach).on);
    }

    fn gym_coach() -> crate::app_socket::AppPeer {
        crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        }
    }

    /// `apps.context` at the door: refused by `apps.remember`'s gates, a
    /// checked line told the voice as `AppContext` and answered
    /// `{"ok":true}`; an empty line clears it; with no voice to tell,
    /// `unavailable`. The app's last connection closing tells the clear,
    /// once, and so does its remove.
    #[test]
    fn an_apps_context_line_is_told_and_cleared_with_its_session() {
        use lamp_msgs::app_fact::AppContext;
        let state = std::env::temp_dir().join(format!("lc-context-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(Some(&state));
        *shared.apps_on.lock().unwrap() = || true;
        shared.set_remember_on(|| true);
        let private = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reads = private.clone();
        shared.set_private(Arc::new(move || reads.load(Ordering::SeqCst)));
        let coach = gym_coach();
        let frame = |value: Value| value.as_object().cloned().unwrap();
        let set = |id: u64, line: &str| {
            frame(json!({"id": id, "op": "apps.context", "line": line, "for_ms": 60_000}))
        };
        // No voice to tell yet.
        let untold = shared.app_context(&coach, &set(1, "set 1 of 3"));
        assert_eq!(untold["error"]["code"], "unavailable", "{untold}");
        let told = Arc::new(Mutex::new(Vec::<AppContext>::new()));
        let into = told.clone();
        shared.set_context_sink(Arc::new(move |line: &AppContext| {
            into.lock().unwrap().push(line.clone());
            true
        }));
        let taken = || std::mem::take(&mut *told.lock().unwrap());
        // Private, or without the grant: refused, nothing told.
        private.store(true, Ordering::SeqCst);
        assert_eq!(
            shared.app_context(&coach, &set(2, "set 1 of 3"))["error"]["code"],
            "private"
        );
        private.store(false, Ordering::SeqCst);
        let ungranted = crate::app_socket::AppPeer {
            remember: false,
            net: false,
            doctor: Default::default(),
            ..gym_coach()
        };
        assert_eq!(
            shared.app_context(&ungranted, &set(3, "set 1 of 3"))["error"]["code"],
            "no_grant"
        );
        assert!(taken().is_empty());
        // Told: the checked name, the manifest's title, the tidied line.
        let ok = shared.app_context(&coach, &set(4, "set 2 of 3, \"7\" squats"));
        assert_eq!(ok, json!({"re": 4, "ok": true}));
        let line = AppContext {
            app: "gym-coach".into(),
            name: "Gym Coach".into(),
            line: "set 2 of 3, 7 squats".into(),
            for_ms: 60_000,
        };
        assert_eq!(taken(), std::slice::from_ref(&line));
        assert!(line.check().is_ok());
        // Within the second: rate, nothing told.
        let over = shared.app_context(&coach, &set(5, "set 2 of 3, 8 squats"));
        assert_eq!(over["error"]["code"], "rate");
        assert!(over["error"]["retry_ms"].as_u64().unwrap() <= 1_000);
        // An empty line clears it, rate or not.
        let cleared = shared.app_context(
            &coach,
            &frame(json!({"id": 6, "op": "apps.context", "line": ""})),
        );
        assert_eq!(cleared, json!({"re": 6, "ok": true}));
        assert_eq!(taken(), [AppContext::clear("gym-coach")]);
        // Cleared by the app: its disconnect tells nothing more.
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        shared.apps.lock().unwrap().1.connection("gym-coach", false);
        shared.end_context("gym-coach");
        assert!(taken().is_empty());
        // A line told, then two connections: only the last one's close
        // clears it, once.
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        shared
            .apps
            .lock()
            .unwrap()
            .1
            .context_told("gym-coach", Some(std::time::Instant::now()));
        shared.apps.lock().unwrap().1.connection("gym-coach", false);
        shared.end_context("gym-coach");
        assert!(taken().is_empty(), "one connection still up");
        shared.apps.lock().unwrap().1.connection("gym-coach", false);
        shared.end_context("gym-coach");
        assert_eq!(taken(), [AppContext::clear("gym-coach")]);
        shared.end_context("gym-coach");
        assert!(taken().is_empty(), "once");
        // A remove clears a line the voice may hold, before its connections
        // close.
        shared.apps.lock().unwrap().1.connection("gym-coach", true);
        shared
            .apps
            .lock()
            .unwrap()
            .1
            .context_told("gym-coach", Some(std::time::Instant::now()));
        let done = forget_app_op(
            &shared,
            "gym-coach",
            crate::app_yes::Peer::Helper,
            true,
            Some(&state),
        );
        assert_eq!(done, json!({"ok": true}));
        assert_eq!(taken(), [AppContext::clear("gym-coach")]);
        shared.apps.lock().unwrap().1.connection("gym-coach", false);
        shared.end_context("gym-coach");
        assert!(taken().is_empty());
        let _ = std::fs::remove_dir_all(&state);
    }

    /// On a real bus: a line is said on `apps/context` in one hop.
    #[test]
    fn the_bus_side_tells_a_context_line() {
        use lamp_msgs::app_fact::AppContext;
        let base = std::env::temp_dir().join(format!("lcb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bus = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        *shared.apps_on.lock().unwrap() = || true;
        shared.set_remember_on(|| true);
        shared.set_private(Arc::new(|| false));
        let mut lines = bus.subscribe(AppContext::TOPIC, "test").unwrap();
        crate::app_context::start(&bus, shared.clone());
        let sent = std::time::Instant::now();
        let ok = shared.app_context(
            &gym_coach(),
            json!({"id": 1, "op": "apps.context", "line": "set 2 of 3", "for_ms": 30_000})
                .as_object()
                .unwrap(),
        );
        assert_eq!(ok, json!({"re": 1, "ok": true}));
        let line: AppContext = lines
            .recv(Duration::from_secs(5))
            .unwrap()
            .expect("apps/context said")
            .parse()
            .unwrap();
        eprintln!("apps.context to apps/context heard: {:?}", sent.elapsed());
        assert_eq!(
            (line.app.as_str(), line.line.as_str(), line.for_ms),
            ("gym-coach", "set 2 of 3", 30_000)
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A removed app's facts are forgotten: `app_forget` marks the app
    /// before anything else of it goes, whatever `LAMP_APP_REMEMBER` says;
    /// with memory down (the voice and the bus no part of it) the mark stays
    /// and the app's new facts wait, and once memory is reachable the thread
    /// forgets them and lets the mark go.
    #[test]
    fn app_forget_forgets_the_apps_facts_even_with_memory_down() {
        use std::io::{BufRead as _, Write as _};
        let state = std::env::temp_dir().join(format!("lc-fafm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(Some(&state));
        *shared.task_yes.lock().unwrap() = Some(state.clone());
        let socket = state.join("f.sock");
        shared.set_forget_socket(socket.clone());
        shared.set_remember_on(|| false);
        let refused = forget_app_op(
            &shared,
            "gym-coach",
            crate::app_yes::Peer::Cloud,
            true,
            Some(&state),
        );
        assert!(refused.get("refused").is_some());
        assert!(crate::app_facts_forget::pending(&state).is_empty());
        shared.start_facts_forget(state.clone(), Duration::from_millis(20));
        let done = forget_app_op(
            &shared,
            "gym-coach",
            crate::app_yes::Peer::Helper,
            true,
            Some(&state),
        );
        assert_eq!(done, json!({"ok": true}));
        std::thread::sleep(Duration::from_millis(100));
        assert!(crate::app_facts_forget::pending(&state).contains("gym-coach"));
        let coach = crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        };
        assert!(shared.remember_gates(&coach).forgetting);
        // Memory comes back: the facts go with no second remove.
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let (asked, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                if std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .is_ok()
                {
                    let _ = asked.send(line);
                    let mut stream = stream;
                    let _ = writeln!(stream, "{}", json!({"ok": true, "removed": 1}));
                }
            }
        });
        let begun = std::time::Instant::now();
        while !crate::app_facts_forget::pending(&state).is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(5), "never forgotten");
            std::thread::sleep(Duration::from_millis(10));
        }
        let line: Value =
            serde_json::from_str(&lines.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
        assert_eq!(
            line,
            json!({"op": "forget_app_facts", "source": "app:gym-coach"})
        );
        assert!(!shared.remember_gates(&coach).forgetting);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// On a real bus: a fact is said on `apps/remember`, and the voice's
    /// `apps/remembered` is the app's answer.
    #[test]
    fn the_bus_side_tells_a_fact_and_answers_the_voices_word() {
        use lamp_msgs::app_fact::{AppRemember, AppRemembered, KEPT};
        let base = std::env::temp_dir().join(format!("lampos-remember-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bus = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        let mut facts = bus.subscribe(AppRemember::TOPIC, "test").unwrap();
        crate::app_remember::start(&bus, shared.clone());
        let coach = crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        };
        let (outbox, mut answers) = mpsc::unbounded_channel::<Outgoing>();
        assert!(
            shared
                .remember_fact(
                    &coach,
                    3,
                    "squats 3x10".into(),
                    outbox.downgrade(),
                    Duration::from_secs(30)
                )
                .is_none()
        );
        let fact: AppRemember = facts
            .recv(Duration::from_secs(5))
            .unwrap()
            .expect("apps/remember said")
            .parse()
            .unwrap();
        assert_eq!(
            (fact.app.as_str(), fact.text.as_str()),
            ("gym-coach", "squats 3x10")
        );
        let mut voice = bus
            .publisher_declared(AppRemembered::TOPIC, &AppRemembered::declaration(), "voice")
            .unwrap();
        // The listener may bind just after: said again until answered.
        let start = std::time::Instant::now();
        let answer = loop {
            voice
                .publish_json(
                    lamp_ipc::monotonic_us(),
                    &AppRemembered {
                        ask: fact.ask,
                        app: "gym-coach".into(),
                        outcome: KEPT.into(),
                    },
                )
                .unwrap();
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(outgoing) = answers.try_recv() {
                let answer = outgoing.value;
                break answer;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "not answered");
        };
        assert_eq!(answer, json!({"re": 3, "ok": true, "kept": true}));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// #8228: a publish that errs on subscribers past the cap still
    /// reached the voice, so the door waits for its word and answers from
    /// it: kept, not unavailable.
    #[test]
    fn a_publish_that_errs_on_extra_subscribers_is_answered_by_the_voices_word() {
        use lamp_msgs::app_fact::{AppRemember, AppRemembered, KEPT};
        let base = std::env::temp_dir().join(format!("lampos-remember-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bus = lamp_bus::Bus::new(base.join("bus")).unwrap();
        let (shared, _lines, _inbox, _newest) = stalled_keeping(None);
        // The voice sorts first; 64 live others put the topic past the cap.
        let mut facts = bus.subscribe(AppRemember::TOPIC, "a").unwrap();
        let _extras: Vec<_> = (0..lamp_bus::MOST_SUBSCRIBERS)
            .map(|_| bus.subscribe(AppRemember::TOPIC, "z").unwrap())
            .collect();
        crate::app_remember::start(&bus, shared.clone());
        let coach = crate::app_socket::AppPeer {
            name: "gym-coach".into(),
            title: "Gym Coach".into(),
            version: "1.0.4".into(),
            client: crate::app_socket::app_client("gym-coach"),
            grants: Default::default(),
            remember: true,
            net: false,
            doctor: Default::default(),
        };
        let (outbox, mut answers) = mpsc::unbounded_channel::<Outgoing>();
        let now = shared.remember_fact(
            &coach,
            4,
            "squats 3x10".into(),
            outbox.downgrade(),
            crate::app_remember::WITHIN,
        );
        assert_eq!(now, None, "not answered unavailable at once");
        let fact: AppRemember = facts
            .recv(Duration::from_secs(5))
            .unwrap()
            .expect("the voice heard it")
            .parse()
            .unwrap();
        let mut voice = bus
            .publisher_declared(AppRemembered::TOPIC, &AppRemembered::declaration(), "voice")
            .unwrap();
        let start = std::time::Instant::now();
        let answer = loop {
            let _ = voice.publish_json(
                lamp_ipc::monotonic_us(),
                &AppRemembered {
                    ask: fact.ask,
                    app: "gym-coach".into(),
                    outcome: KEPT.into(),
                },
            );
            std::thread::sleep(Duration::from_millis(20));
            if let Ok(outgoing) = answers.try_recv() {
                break outgoing.value;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "not answered");
        };
        assert_eq!(answer, json!({"re": 4, "ok": true, "kept": true}));
        let _ = std::fs::remove_dir_all(&base);
    }

    fn body_state(yaw: f64) -> Out {
        Out::Event(
            EventKind::BodyState,
            json!({"joints": {"yaw": {"deg": yaw}}, "lamp": {}}),
        )
    }

    /// The notes counts (C157) are the voice's alone to read, and name a
    /// since; with no side file nothing is counted.
    #[test]
    fn the_notes_counts_are_the_voices_and_need_a_side_file() {
        let state =
            std::env::temp_dir().join(format!("lamp-control-note-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        let door = Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        )
        .with_notes_folder(state.join(crate::notes::NOTES_FOLDER));
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        let asked = r#"{"note_changes": {"since_unix_ms": 0}}"#;
        assert_eq!(
            admin_answer(&shared, asked, false, crate::app_yes::Peer::Other),
            json!({"error": "only the voice reads the computers' notes counts"})
        );
        let voice = crate::app_yes::Peer::Voice;
        assert_eq!(
            admin_answer(&shared, asked, true, voice),
            json!({"computers": []})
        );
        assert!(admin_answer(&shared, r#"{"note_changes": {}}"#, true, voice)["error"].is_string());
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The Reviewer-lead's P2 on #4564: a stalled computer holds the newest
    /// `body.state` only, however many the body sent, and none in its
    /// outbox.
    // #7245: a skill's remove (`task_yes_forget`) takes its notes, and
    // "forget everything" (`notes_forget_skills`) every made skill's, never
    // a paired computer's.
    #[test]
    fn a_remove_and_forget_everything_take_made_skills_notes() {
        let folder = std::env::temp_dir().join(format!("lamp-control-7245-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let door = Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        )
        .with_notes_folder(folder.clone());
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        let notes = crate::notes::Notes::new(folder.clone());
        let apple = crate::runs::skill_notes_client("apple-facts");
        let plant = crate::runs::skill_notes_client("plant-log");
        for (client, key) in [
            (&apple, "facts"),
            (&plant, "days"),
            (&"c_1".to_owned(), "mood"),
        ] {
            notes.set(client, key, &json!(1)).unwrap().wait().unwrap();
        }
        let file = |client: &str| crate::notes::Notes::path(&folder, client).unwrap();
        let other = crate::app_yes::Peer::Other;
        admin_answer(
            &shared,
            r#"{"task_yes_forget":"apple-facts"}"#,
            false,
            other,
        );
        assert!(!file(&apple).exists());
        assert!(file(&plant).exists());
        let forgot = admin_answer(&shared, r#"{"notes_forget_skills":true}"#, false, other);
        assert_eq!(forgot, json!({"forgot": 1}));
        assert!(!file(&plant).exists());
        assert!(file("c_1").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_stalled_computer_holds_one_body_state_the_newest() {
        let (shared, _, mut inbox, newest) = stalled();
        for at in 0..200 {
            shared.deliver(vec![body_state(f64::from(at))]);
        }
        assert!(inbox.try_recv().is_err(), "nothing queued in the outbox");
        let held = newest.borrow().clone().expect("one held");
        assert_eq!(held["ev"], "body.state");
        assert_eq!(held["joints"]["yaw"]["deg"], 199.0);
        // Other events still queue as they did.
        shared.deliver(vec![Out::Event(EventKind::Touch, json!({"kind": "tap"}))]);
        assert_eq!(inbox.try_recv().unwrap().value["ev"], "touch");
    }

    /// El's P3 on #4564: `body.state` needs the `body` grant, and a
    /// connection without it is held none.
    #[test]
    fn body_state_goes_only_with_the_body_grant() {
        assert_eq!(EventKind::BodyState.needs(), Some(Grant::Body));
        let (shared, _, _inbox, newest) = stalled();
        shared
            .open
            .lock()
            .unwrap()
            .get_mut(&1)
            .unwrap()
            .grants
            .clear();
        shared.deliver(vec![body_state(1.0)]);
        assert!(newest.borrow().is_none(), "none held without the grant");
        shared.open.lock().unwrap().get_mut(&1).unwrap().grants = [Grant::Body].into();
        shared.deliver(vec![body_state(2.0)]);
        assert_eq!(
            newest.borrow().clone().expect("held")["joints"]["yaw"]["deg"],
            2.0
        );
    }

    /// The Reviewer's P2 on #9130: a task's news (`task.progress`,
    /// `task.done`) goes to its owner only while the connection holds
    /// `agent` and subscribed to it: one without the grant now, or never
    /// subscribed, is told nothing; a `look`'s answer on the same path is
    /// as before.
    #[test]
    fn a_tasks_news_goes_only_to_its_owners_connection_with_agent_and_subscribed() {
        let (shared, _, mut inbox, _newest) = stalled();
        let news =
            || json!({"ev": "task.progress", "at": "2026-12-01T12:00:00Z", "task": 7, "n": 1});
        let set = |grants: &[Grant], events: &[EventKind]| {
            let mut open = shared.open.lock().unwrap();
            let open = open.get_mut(&1).unwrap();
            open.grants = grants.iter().copied().collect();
            open.events = events.iter().copied().collect();
        };
        let subscribed = [EventKind::TaskProgress, EventKind::TaskDone];
        // Its agent grant gone (a reconnect with what is left), subscribed.
        set(&[Grant::Body], &subscribed);
        shared.send_to("c_1", news());
        assert!(inbox.try_recv().is_err(), "told without the agent grant");
        // The grant held, never subscribed.
        set(&[Grant::Agent], &[]);
        shared.send_to("c_1", news());
        assert!(inbox.try_recv().is_err(), "told without subscribing");
        // Both: told, and only its owner.
        set(&[Grant::Agent], &subscribed);
        shared.send_to("c_2", news());
        assert!(inbox.try_recv().is_err(), "another computer's task told");
        shared.send_to("c_1", news());
        assert_eq!(inbox.try_recv().unwrap().value["ev"], "task.progress");
        // A look's answer, owner-only as before, needs no subscription.
        set(&[Grant::Body], &[]);
        shared.send_to("c_1", json!({"look": "there"}));
        assert_eq!(inbox.try_recv().unwrap().value["look"], "there");
    }

    /// The Reviewer's P2 on #9130: a task's news queued while allowed is
    /// checked again as it leaves the connection's queue: after an
    /// unsubscribe, a grant taken away, or the connection's entry gone (a
    /// revoke closes it), it does not go; other answers still do.
    #[test]
    fn a_tasks_news_queued_while_allowed_is_checked_again_as_it_leaves() {
        let (shared, _, mut inbox, _newest) = stalled();
        let news = json!({"ev": "task.done", "at": "2026-12-01T12:00:00Z", "task": 7, "state": "finished"});
        let set = |grants: &[Grant], events: &[EventKind]| {
            let mut open = shared.open.lock().unwrap();
            let open = open.get_mut(&1).unwrap();
            open.grants = grants.iter().copied().collect();
            open.events = events.iter().copied().collect();
        };
        let subscribed = [EventKind::TaskProgress, EventKind::TaskDone];
        set(&[Grant::Agent], &subscribed);
        shared.send_to("c_1", news.clone());
        let queued = inbox.try_recv().expect("queued while allowed").value;
        assert!(shared.task_news_may_go(1, &queued));
        set(&[Grant::Agent], &[]);
        assert!(!shared.task_news_may_go(1, &queued), "after an unsubscribe");
        set(&[Grant::Body], &subscribed);
        assert!(
            !shared.task_news_may_go(1, &queued),
            "after agent was taken away"
        );
        set(&[Grant::Agent], &subscribed);
        shared.close_client("c_1", CLOSED_REVOKED);
        assert!(
            !shared.task_news_may_go(1, &queued),
            "after a revoke closed it"
        );
        // Not a task's news: as before.
        assert!(shared.task_news_may_go(1, &json!({"ev": "lease.lost", "part": "body"})));
    }

    /// #8610, El's P2.1 on #8688: `volume.changed` needs the `volume`
    /// grant, which `speak` holds too, so a computer granted only `speak`
    /// still receives it; one granted only the light does not.
    #[test]
    fn volume_changed_goes_with_volume_or_speak() {
        let (shared, _, mut inbox, _newest) = stalled();
        let volume = || {
            Out::Event(
                EventKind::VolumeChanged,
                json!({"level": 30, "muted": false}),
            )
        };
        for (grants, receives) in [
            (vec![Grant::Speak], true),
            (vec![Grant::Volume], true),
            (vec![Grant::Light], false),
        ] {
            {
                let mut open = shared.open.lock().unwrap();
                let open = open.get_mut(&1).unwrap();
                open.grants = grants.iter().copied().collect();
                open.events = [EventKind::VolumeChanged].into();
            }
            shared.deliver(vec![volume()]);
            match inbox.try_recv() {
                Ok(outgoing) => {
                    let event = outgoing.value;
                    assert!(receives, "{grants:?}: {event:?}");
                    assert_eq!(event["ev"], "volume.changed");
                    assert_eq!(event["level"], 30);
                }
                Err(_) => assert!(!receives, "{grants:?}: none received"),
            }
        }
    }

    /// The owner's decision of 3 Dec 2026: one address holds 16 connections
    /// (each OpenClaw run keeps a `lamp-mcp` connected, and host apps come in
    /// as 127.0.0.1 through the container's door relay), the 17th is refused
    /// and a place given back is taken again; each other address has its own
    /// 16, up to the total of 128 (8 addresses), and no further.
    #[test]
    fn one_address_holds_sixteen_connections_and_the_seventeenth_is_refused() {
        assert_eq!(PER_PEER_MAX, 16);
        assert_eq!(CONNECTIONS_MAX, 128);
        let door = Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        );
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        let address = |n: u8| -> std::net::IpAddr { format!("192.168.1.{n}").parse().unwrap() };
        let mut held: Vec<_> = (0..PER_PEER_MAX)
            .map(|n| {
                shared
                    .admit(address(1))
                    .unwrap_or_else(|| panic!("place {n} refused"))
            })
            .collect();
        assert!(
            shared.admit(address(1)).is_none(),
            "the 17th of one address"
        );
        // Seven more addresses have their own 16 each: 8 x 16 = the total of 128.
        let mut others = Vec::new();
        for n in 2..=8 {
            for _ in 0..PER_PEER_MAX {
                others.push(shared.admit(address(n)).expect("another address's place"));
            }
            assert!(shared.admit(address(n)).is_none());
        }
        assert!(shared.admit(address(9)).is_none(), "past the total of 128");
        // A place given back is taken again, by its own address or another's.
        held.pop();
        assert!(shared.admit(address(9)).is_some());
        drop(others);
    }

    /// 128 computers paired (`CLIENTS_MAX`, the owner's decision of 3 Dec 2026),
    /// each with the longest name (64 characters of 4 bytes) and every grant:
    /// the owner's app lists them with `{"clients": true}`, and lamp-cloud
    /// reads that answer's line only up to `cloud::control::ANSWER_MOST` (256 KiB
    /// since 128 computers; 64 KiB held only 16): past it the list would be cut
    /// and the app would show none. The longest case is 65 KB, so a quarter of it.
    #[test]
    fn the_computers_list_of_128_fits_what_the_app_reads() {
        assert_eq!(crate::pairing::CLIENTS_MAX, 128);
        let mut clients = crate::pairing::Clients::default();
        let name = "\u{1F4BB}".repeat(crate::protocol::CLIENT_NAME_MAX_CHARS);
        for n in 0..crate::pairing::CLIENTS_MAX {
            let mut key = [0u8; 32];
            key[0] = n as u8;
            key[1] = 1;
            clients
                .add(
                    &name,
                    &key,
                    crate::protocol::Grant::ALL.iter().copied().collect(),
                    1_800_000_000 + n as u64,
                )
                .expect("room for 128");
        }
        let door = Door::new("lamp-test", "Lamp", [0; 32], clients, None);
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        let answer = admin_answer(
            &shared,
            r#"{"clients": true}"#,
            false,
            crate::app_yes::Peer::Other,
        );
        assert_eq!(answer["clients"].as_array().map(Vec::len), Some(128));
        let line = answer.to_string();
        eprintln!(
            "the list of 128 computers, longest names, every grant: {} bytes",
            line.len()
        );
        assert!(
            line.len() < 256 * 1024 / 2,
            "{} bytes: past half of what lamp-cloud reads",
            line.len()
        );
    }

    /// A refused address is logged at once and then once a minute, each
    /// address by itself, and the table forgets it after the minute.
    #[test]
    fn a_refused_address_is_logged_once_a_minute() {
        let mut logged = HashMap::new();
        let a: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        let b: std::net::IpAddr = "192.168.1.9".parse().unwrap();
        let t0 = Instant::now();
        assert!(refusal_due(&mut logged, a, t0));
        assert!(!refusal_due(&mut logged, a, t0 + Duration::from_secs(1)));
        assert!(!refusal_due(&mut logged, a, t0 + Duration::from_secs(59)));
        // Another address has its own line.
        assert!(refusal_due(&mut logged, b, t0 + Duration::from_secs(5)));
        // A minute on, the first is said again; b's own minute is not over.
        assert!(refusal_due(&mut logged, a, t0 + REFUSED_LOG_EVERY));
        assert!(!refusal_due(&mut logged, b, t0 + REFUSED_LOG_EVERY));
        // Past b's minute it is said again, and the table holds no stale one.
        assert!(refusal_due(&mut logged, b, t0 + Duration::from_secs(66)));
        assert_eq!(logged.len(), 2);
        assert!(refusal_due(&mut logged, a, t0 + Duration::from_secs(200)));
        assert_eq!(logged.len(), 1, "b's entry was a minute old");
    }

    /// The Reviewer-lead's P2 on #4564: `body.state` writes no journal line,
    /// so a computer's lines a second are all left for the rest.
    #[test]
    fn body_state_spends_none_of_the_journals_lines() {
        let (shared, lines, _inbox, _newest) = stalled();
        for at in 0..50 {
            shared.deliver(vec![body_state(f64::from(at))]);
        }
        for _ in 0..crate::journal::MOST_A_SECOND {
            shared.deliver(vec![Out::Event(EventKind::Touch, json!({"kind": "tap"}))]);
        }
        let lines = lines.lock().unwrap();
        assert!(
            !lines.iter().any(|line| line.contains("body.state")),
            "{lines:?}"
        );
        let touches = lines
            .iter()
            .filter(|line| line.ends_with("event touch sent"))
            .count();
        assert_eq!(touches as u32, crate::journal::MOST_A_SECOND, "{lines:?}");
    }

    #[test]
    fn only_the_lamps_own_network_may_connect() {
        let local = |text: &str| is_local(text.parse().unwrap());
        for near in ["127.0.0.1", "::1", "::ffff:127.0.0.1"] {
            assert!(local(near), "{near}");
        }
        // By its address alone, nothing else is local (Thirteen's P2s on
        // #4521): a VPN hands out private and link-local ones from
        // anywhere. The rest is judged by the interface (`is_local_peer`).
        for far in [
            "10.0.0.7",
            "172.16.4.2",
            "192.168.1.20",
            "169.254.3.3",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:192.168.1.20",
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "203.0.113.5",
            "2001:db8::1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(!local(far), "{far}");
        }
    }

    /// Thirteen's P2s on #4521: a peer is the lamp's own network by the
    /// interface its connection came in on, never its address alone. On
    /// lamp-75c9's Wi-Fi (172.168.20.0/23 on wlan0) the laptop is local; a
    /// ZeroTier peer (zt0, 10.147.17.0/24, and its own fe80::) is not, nor is
    /// a peer whose address happens to sit in wlan0's subnet when it came in
    /// by zt0.
    #[test]
    fn a_peer_is_local_by_the_interface_it_came_in_on() {
        let v4 = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                  wlan0\t0014A8AC\t00000000\t0001\t0\t0\t3006\t00FEFFFF\t0\t0\t0\n\
                  zt0\t0011930A\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n";
        let physical = |iface: &str| iface == "wlan0";
        let on_link = OnLink::parse(v4, "", physical);
        let scope = |index: u32| match index {
            3 => Some("wlan0".to_owned()),
            7 => Some("zt0".to_owned()),
            _ => None,
        };
        let local = |peer: &str, at: &str| {
            is_local_peer(
                peer.parse().unwrap(),
                at.parse().unwrap(),
                &on_link,
                scope,
                physical,
            )
        };
        assert!(
            local("172.168.21.8:50000", "172.168.20.40:7731"),
            "the laptop on the office Wi-Fi"
        );
        assert!(
            local("127.0.0.1:50000", "127.0.0.1:7731"),
            "the owner's ssh tunnel"
        );
        assert!(
            !local("10.147.17.9:50000", "10.147.17.2:7731"),
            "a ZeroTier peer"
        );
        assert!(
            !local("172.168.21.8:50000", "10.147.17.2:7731"),
            "a wlan0-looking address that came in by zt0"
        );
        assert!(
            local("[fe80::1%3]:50000", "[fe80::2%3]:7731"),
            "link-local on wlan0"
        );
        assert!(
            !local("[fe80::1%7]:50000", "[fe80::2%7]:7731"),
            "link-local on zt0"
        );
        assert!(
            !local("[fe80::1]:50000", "[fe80::2]:7731"),
            "link-local with no scope"
        );
        assert!(!local("8.8.8.8:50000", "172.168.20.40:7731"));
    }

    #[test]
    fn the_lamps_own_subnets_are_its_network_whatever_their_addresses() {
        // lamp-75c9, 30 Oct: 172.168.20.0/23 on wlan0, a default route.
        let v4 = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                  wlan0\t00000000\t0114A8AC\t0003\t0\t0\t3006\t00000000\t0\t0\t0\n\
                  wlan0\t0014A8AC\t00000000\t0001\t0\t0\t3006\t00FEFFFF\t0\t0\t0\n";
        let v6 = "fd001234000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 wlan0\n\
                  00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo\n";
        let on_link = OnLink::parse(v4, v6, |iface| iface == "wlan0");
        let holds = |text: &str| on_link.holds(text.parse().unwrap());
        assert!(holds("172.168.21.8"), "the laptop beside 75c9");
        assert!(holds("172.168.20.1"));
        assert!(!holds("172.168.22.1"), "the next /23");
        assert!(!holds("8.8.8.8"), "the default route is no subnet");
        assert!(holds("fd00:1234::7"));
        assert!(!holds("fd00:1235::7"));
        assert!(!holds("::1"), "lo is left out; loopback is local by itself");
        assert_eq!(OnLink::parse("", "", |_| true), OnLink::default());
    }

    /// Thirteen's P2 on #4521: wg-quick adds an on-link route on `wg0`
    /// (no gateway), and a tailnet or ZeroTier one is the same: a peer on it
    /// may be anywhere, so it is not the lamp's own network, and gets no
    /// camera with `--remote` off. Only the physical LAN's subnets are.
    #[test]
    fn a_vpns_on_link_route_is_not_the_lamps_own_network() {
        let v4 = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                  wlan0\t0014A8AC\t00000000\t0001\t0\t0\t3006\t00FEFFFF\t0\t0\t0\n\
                  wg0\t0000000A\t00000000\t0001\t0\t0\t0\t000000FF\t0\t0\t0\n\
                  zt0\t0000C0A8\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n";
        let physical = |iface: &str| iface == "wlan0";
        let on_link = OnLink::parse(v4, "", physical);
        let holds = |text: &str| on_link.holds(text.parse().unwrap());
        assert!(holds("172.168.21.8"), "the physical LAN");
        assert!(!holds("10.0.0.2"), "a WireGuard peer");
        assert!(!holds("192.168.4.4"), "a ZeroTier peer");
        for name in [
            "lo",
            "wg0",
            "tun0",
            "tailscale0",
            "zt5u4y6",
            "tap0",
            "docker0",
            "veth1a",
            "br-0f",
        ] {
            assert!(!is_physical(name), "{name}");
        }
    }

    #[test]
    fn times_are_rfc3339_in_utc() {
        let at = std::time::UNIX_EPOCH + Duration::from_secs(1_793_090_401);
        assert_eq!(rfc3339_utc(at), "2026-10-27T08:40:01Z");
        assert_eq!(rfc3339_utc(std::time::UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            rfc3339_utc(std::time::UNIX_EPOCH + Duration::from_secs(951_782_400)),
            "2000-02-29T00:00:00Z"
        );
    }

    /// The pairing cue (#7471): never shown with its switch off; with it on,
    /// shown off the caller's thread; and one at a time: a second asked while
    /// one is being shown is dropped, never queued.
    #[tokio::test]
    async fn the_pairing_cue_is_off_by_default_and_one_at_a_time() {
        struct Counting {
            shown: Arc<std::sync::atomic::AtomicUsize>,
            // Each cue waits here for a token, so the test holds one open.
            release: std::sync::mpsc::Receiver<()>,
        }
        impl crate::session::Parts for Counting {
            fn act(
                &mut self,
                _: &str,
                _: u64,
                _: &crate::protocol::Op,
                _: u64,
            ) -> Result<Value, crate::protocol::Error> {
                Ok(Value::Null)
            }
            fn state(&self, _: crate::protocol::StateKind) -> Value {
                Value::Null
            }
            fn stop(&mut self, _: &str, _: u64) {}
            fn pair_cue(&mut self) {
                let _ = self.release.recv_timeout(Duration::from_secs(5));
                self.shown.fetch_add(1, Ordering::SeqCst);
            }
        }
        let door = Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        );
        let shown = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (release, wait) = std::sync::mpsc::channel();
        let shared = Shared::new(
            door,
            Box::new(Counting {
                shown: shown.clone(),
                release: wait,
            }),
            String::new(),
        );
        // Off by default: nothing is shown, and no slot is taken.
        shared.show_pair_cue();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(shown.load(Ordering::SeqCst), 0);
        assert!(!shared.cue_busy.load(Ordering::SeqCst));
        // On: the first cue is shown, and held open (it waits for a token).
        shared.set_pair_cue(true);
        shared.show_pair_cue();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            shared.cue_busy.load(Ordering::SeqCst),
            "the first is still being shown"
        );
        // A second, asked meanwhile, is dropped and never queued.
        shared.show_pair_cue();
        release.send(()).unwrap();
        release.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            shown.load(Ordering::SeqCst),
            1,
            "the second was dropped, not queued"
        );
        assert!(
            !shared.cue_busy.load(Ordering::SeqCst),
            "the slot is free again"
        );
        shared.show_pair_cue();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(shown.load(Ordering::SeqCst), 2, "and the next is shown");
    }
}

#[cfg(test)]
#[path = "server_action_reports_tests.rs"]
mod action_reports_tests;
