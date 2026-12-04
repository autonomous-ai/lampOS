//! One connection's conversation with the door, without the network
//! (docs/control.md): the transport hands each text frame to
//! [`Door::handle`] and sends back what it returns, in order.
//!
//! The order of the checks is the protocol's: the frame reads
//! ([`crate::protocol::parse`]); `hello` before anything but `pair`; the
//! owner's grants; a body lease where the op needs one, and no body move at
//! all while another client holds the body; the client's rate; then the
//! part. What the parts do is behind [`Parts`], so this is tested with a
//! fake and the routing to the lamp's sockets comes as its own piece.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ring::rand::SystemRandom;
use serde_json::{Value, json};

use crate::journal::{self, Journal};
use crate::lease::{Change, Leases, Refusal};
use crate::pairing::{self, Clients, Codes, PairRefused};
use crate::parts::Media;
use crate::protocol::{
    self, Error, ErrorCode, EventKind, Grant, LeaseWhy, Op, Part, StateKind, VERSION,
};
use crate::push::{self, Ask, Pushes, Step};
use crate::rate::{Class, Rates};

/// What the lamp's parts do for the door: each action, each piece of state,
/// and a client's `stop`.
pub trait Parts {
    /// Does `op` for `client`, request `re`: what the reply adds, or why
    /// the part refused. An action that ends later says so with a `done`
    /// event naming `re`.
    fn act(&mut self, client: &str, re: u64, op: &Op, now_us: u64) -> Result<Value, Error>;
    /// One piece of state, as `get` answers it.
    fn state(&self, kind: StateKind) -> Value;
    /// The `count` and `near` of the people in view now, for a computer that
    /// subscribes to `person.arrived` after they arrived; none when nobody is
    /// there or the last look is stale (a stopped camera leaves its count).
    fn arrival_now(&self) -> Option<Value> {
        None
    }
    /// Ends everything `client` asked for that is still going.
    fn stop(&mut self, client: &str, now_us: u64);
    /// Ends `client`'s camera or microphone stream, and nothing else of
    /// it: its pairing no longer grants that one (Thirteen's P2 on #4521).
    fn media_end(&mut self, _client: &str, _media: Media) {}
    /// `client`'s `agent` grant was taken away (its pairing kept): a task
    /// it asked that has not started never starts (the Reviewer's P2 on
    /// #9130). Revoked or gone, [`Parts::gone`] does the same.
    fn agent_taken(&mut self, _client: &str) {}
    /// A new computer was let in and the lamp should show it once
    /// (`LAMP_CONTROL_PAIR_CUE`): a soft pulse on the ring, nothing else. Called
    /// after the pairing's reply has been sent, never before it.
    fn pair_cue(&mut self) {}
    /// Whether `client`'s camera or microphone stream that made a frame
    /// still runs: a picture or a block already queued for it goes only then
    /// (Thirteen's P3 on #4521). With a `turn`, only that very stream: a
    /// newer one never carries an ended one's blocks (Second's P1 on #5839).
    fn streaming(&self, _client: &str, _media: Media, _turn: Option<u64>) -> bool {
        false
    }
    /// The turn of `client`'s newest camera or microphone stream, running or
    /// ended by itself, until its `off`: the writer tells an older stream's
    /// late end from that stream's own (`crate::camera::older_end`).
    fn newest_turn(&self, _client: &str, _media: Media) -> Option<u64> {
        None
    }
    /// Does `op` for `client`, as [`Parts::act`], where the reply may wait
    /// on the part: a `turn.end` or a `listen.set` the voice answers. What
    /// to run for it off the door's lock comes back as [`Reply::Later`].
    fn reply(&mut self, client: &str, re: u64, op: &Op, now_us: u64) -> Result<Reply, Error> {
        self.act(client, re, op, now_us).map(Reply::Now)
    }
    /// `client` is gone, its last connection closed or its pairing revoked:
    /// as its `stop`, and what it holds on the lamp (its mute) is let go,
    /// so a computer gone never leaves the lamp deaf.
    fn gone(&mut self, client: &str, now_us: u64) {
        self.stop(client, now_us);
    }
    /// Whether a `gesture`, `move` or feeling's move gets a `done` once
    /// the body says what became of it (#4209), told in hello's `limits`
    /// as `motion_done`.
    fn motion_done(&self) -> bool {
        false
    }
    /// The connection the next `act` or `reply` is for, told just before
    /// it: a part that tells an action's end later sends it there alone.
    fn asking(&mut self, _connection: Option<u64>) {}
    /// The installed app the request in hand came from, by the app
    /// socket's cgroup (its id and title), or none: an app's exact `say`
    /// names it to the voice (#8386's stopgap, `LAMP_APP_MEMORY`).
    fn asking_app(&mut self, _app: Option<(&str, &str)>) {}
    /// How many of `client`'s `say`s the voice said whole (`done` with
    /// `how: finished`) since it was last asked, taken: a skill's `run`
    /// step succeeds only when its run said at least one (#8158). A run's
    /// count is taken when its token ends (the admin `end`), so it never
    /// outlives the run. None counted by default.
    fn said_take(&mut self, _client: &str) -> u32 {
        0
    }
    /// [`Parts::said_take`] with the first finished say's words, one line
    /// of at most `crate::parts::SAID_FIRST_CHARS` (#8180: what a make's
    /// try is told it said). None kept by default.
    fn said_take_first(&mut self, client: &str) -> (u32, Option<String>) {
        (self.said_take(client), None)
    }
    /// A make's tried run's `say` (#8180), its words already checked as
    /// the voice checks them (`protocol::words`): answered at once as said
    /// whole and counted with its words for [`Parts::said_take_first`],
    /// never sent to the voice, whose turn waits on the very make that runs
    /// the try. Its words are not dropped: the person hears them after the
    /// make, in its tried line. Answered, uncounted, by default.
    fn say_tried(&mut self, _client: &str, _re: u64, _text: &str) -> Result<Value, Error> {
        Ok(json!({"to": "make"}))
    }
}

/// A part's answer: now, or what to run off the door's lock for it.
pub enum Reply {
    Now(Value),
    Later(Pending),
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Now(with) => write!(f, "Now({with})"),
            Self::Later(_) => write!(f, "Later"),
        }
    }
}

/// The part's own wait for its answer (the voice's), run on a thread of its
/// own: what the reply adds, or why the part refused.
pub type Pending = Box<dyn FnOnce() -> Result<Value, Error> + Send>;

/// A reply that comes later, to the asking connection only: the request,
/// its computer and op (for the journal), and the part's wait.
pub struct Later {
    pub re: u64,
    pub client: String,
    pub op: &'static str,
    pub run: Pending,
}

impl Later {
    /// The reply: the part's answer as the protocol says it.
    pub fn reply(self) -> Value {
        match (self.run)() {
            Ok(with) => protocol::ok(self.re, with),
            Err(error) => protocol::refused(Some(self.re), &error),
        }
    }
}

impl std::fmt::Debug for Later {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Later({} {} {})", self.re, self.client, self.op)
    }
}

impl PartialEq for Later {
    fn eq(&self, other: &Self) -> bool {
        (self.re, &self.client, self.op) == (other.re, &other.client, other.op)
    }
}

/// The parts before actions are routed to them: every action is refused
/// with a why, and state is not known yet.
pub struct Unrouted;

impl Parts for Unrouted {
    fn act(&mut self, _: &str, _: u64, _: &Op, _: u64) -> Result<Value, Error> {
        Err(Error::new(
            ErrorCode::Refused,
            "not routed to the lamp's parts yet",
        ))
    }
    fn state(&self, _: StateKind) -> Value {
        Value::Null
    }
    fn stop(&mut self, _: &str, _: u64) {}
}

/// What a revoke did: whether the computer was paired (or its revoke still
/// waited for the file), the lease changes to tell, and whether it reached
/// the file. Refused in memory either way. The caller tells the owner a
/// failed `saved`: a restart before a save succeeds brings the key back
/// (the Reviewer-lead's P3 on #3780).
#[must_use]
#[derive(Debug)]
pub struct Revoked {
    pub was: bool,
    pub changes: Vec<Change>,
    pub saved: std::io::Result<()>,
}

/// What [`Door::set_grants`] did.
#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub struct GrantsSet {
    /// The grants the computer has now.
    pub grants: BTreeSet<Grant>,
    pub added: Vec<Grant>,
    pub removed: Vec<Grant>,
    /// The streams its pairing no longer grants, to end at once.
    pub media: Vec<Media>,
}

/// Why [`Door::set_grants`] changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum SetGrantsRefused {
    NoSuchComputer,
    /// The file would not take it, so the computer keeps the grants it had.
    NotSaved(String),
}

/// One connection's own state.
#[derive(Debug)]
pub struct Session {
    nonce: [u8; 32],
    client: Option<String>,
    events: BTreeSet<EventKind>,
    phrases: Vec<String>,
    /// From beyond the lamp's own network (`--remote on`): never the camera
    /// or the microphone.
    remote: bool,
    /// The server's number for this connection, so an action's later word
    /// (a motion's `done`) goes to this connection alone, never another of
    /// the same computer's (Second's P2 on #5835).
    connection: Option<u64>,
    /// Set for a connection that came by the agent socket: the local agent's
    /// client id. Its `hello` names no key and signs nothing; the socket's
    /// peer check has already said who it is (docs/control.md, "The local
    /// agent").
    local: Option<String>,
    /// Set for a connection that came by the run socket: its `hello` must
    /// hold a one-run token (`crate::runs`), and says nothing else of who it
    /// is.
    run_socket: bool,
    /// Set for a connection that came by the app socket: the installed app
    /// whose cgroup the socket read (`crate::app_socket`). Its `hello` takes
    /// any well-formed client and signature; the grants are the manifest's.
    app: Option<crate::app_socket::AppPeer>,
    /// An in-process connection made for a ROS-style session's service
    /// calls (`crate::ros_door::ConnOps`): it is its client's, already
    /// helloed, and takes neither `hello`, `pair` nor `ros`.
    inside: bool,
}

/// What a computer beyond the lamp's own network is told when it asks for
/// the camera or the microphone, whatever it was granted.
pub const LOCAL_ONLY: &str = "local network only: the camera, the microphone and the speaker are never given beyond the lamp's own network";

impl Session {
    /// The app this connection is, by the app socket.
    pub fn app_name(&self) -> Option<&str> {
        self.app.as_ref().map(|app| app.name.as_str())
    }

    /// The installed app this connection is, as the socket named it.
    pub fn app_peer(&self) -> Option<&crate::app_socket::AppPeer> {
        self.app.as_ref()
    }

    /// Whether this connection is an app that has the `speak` grant: its
    /// `say` counts as taking a trigger offered it (`Live::took_by_say`).
    pub fn app_may_speak(&self) -> bool {
        self.app
            .as_ref()
            .is_some_and(|app| app.grants.contains(&crate::protocol::Grant::Speak))
    }

    /// This connection comes from beyond the lamp's own network.
    /// The server's number for this connection.
    pub fn set_connection(&mut self, connection: u64) {
        self.connection = Some(connection);
    }

    pub fn connection(&self) -> Option<u64> {
        self.connection
    }

    pub fn set_remote(&mut self) {
        self.remote = true;
    }

    /// Whether it comes from beyond the lamp's own network.
    pub fn remote(&self) -> bool {
        self.remote
    }

    /// The client it said `hello` as, if it has.
    pub fn client(&self) -> Option<&str> {
        self.client.as_deref()
    }

    /// The events it subscribed to.
    pub fn events(&self) -> &BTreeSet<EventKind> {
        &self.events
    }

    /// Whether it subscribed to `event`.
    pub fn wants(&self, event: EventKind) -> bool {
        self.events.contains(&event)
    }

    /// The phrases it listens for.
    pub fn phrases(&self) -> &[String] {
        &self.phrases
    }
}

/// What to send for one frame, and whether to close after it.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub send: Vec<Value>,
    pub close: bool,
    /// A request for the manage helper (a pushed skill installed, listed or
    /// removed), asked off the door's lock; its answer goes to the client.
    pub ask: Option<Ask>,
    /// A reply the part gives later (the voice's answer to a `turn.end` or
    /// a `listen.set`), waited for off the door's lock and sent to this
    /// connection only.
    pub later: Option<Later>,
    /// A computer was paired for the first time (a new key, not a re-pair)
    /// while no computer holds the light: the lamp may show it once, after
    /// this outcome's reply has gone (`LAMP_CONTROL_PAIR_CUE`).
    pub cue: bool,
    /// A `ros` was accepted (the gate of `crate::ros_door` passed): after
    /// this outcome's ok has gone, the connection stops reading door ops and
    /// speaks Foxglove frames (`crate::ros_door`). Only the connection may
    /// still refuse it, for the pairing's own cap.
    pub ros: bool,
}

/// The door: pairing, the paired clients, the leases and the rates, shared
/// by every connection.
pub struct Door {
    lamp: Value,
    /// The file the owner's language is read from at each welcome and hello
    /// (`language`); none, as in tests, says English.
    language_file: Option<PathBuf>,
    /// The lamp's build, said in the hello's `lamp` when known, never in the
    /// welcome (`crate::build`): the welcome goes to any connection before it
    /// is known, and the hello's answer only after the signature check.
    build: Option<String>,
    codes: Codes,
    /// The grants the owner chose with the code out.
    code_grants: BTreeSet<Grant>,
    /// A computer re-paired without the camera or the microphone: that
    /// stream is ended once the pairing is answered.
    media_dropped: Vec<(String, Media)>,
    /// A key paired again with other grants: every connection of it reads
    /// the new ones at once (the server takes them, [`Door::take_regranted`]),
    /// not only the connection that paired (the Reviewer's P2 on #9130).
    regranted: Vec<String>,
    clients: Clients,
    clients_path: Option<PathBuf>,
    leases: Leases,
    rates: Rates,
    open: BTreeMap<String, usize>,
    /// The phrases each client's connections listen for, by connection, so
    /// a client holds at most [`protocol::PHRASES_MAX`] across them all
    /// (Fourteen's P2 on #3868).
    phrases_held: BTreeMap<String, BTreeMap<[u8; 32], usize>>,
    random: SystemRandom,
    /// Revokes taken in memory but not yet in the file: written out by the
    /// next save that succeeds.
    unsaved_revokes: BTreeSet<String>,
    /// The skill runs going now, by their token (`crate::runs`).
    runs: crate::runs::Runs,
    /// The SHA-256 of the lamp's own TLS certificate, which every pairing
    /// proof is made over.
    pin: [u8; 32],
    /// The quiet hours, once wired: the lamp's local time, if known.
    quiet: Option<Quiet>,
    /// A skill run's say, sound and turn held in the lamp's quiet hours
    /// (#7625, `LAMP_CONTROL_QUIET_RUNS`, on unless exactly `off`), paired
    /// computers aside: a run speaks for itself only by day; at night its
    /// answer goes by the told path, which keeps the quiet hours.
    quiet_runs: bool,
    /// Where a pushed skill's package is kept for the manage helper: none,
    /// and skill push is off on this lamp.
    push_folder: Option<PathBuf>,
    /// The ROS-style session is on (`LAMP_CONTROL_ROS=on`, off unless set):
    /// `ros` is refused `off` otherwise (`crate::ros_door`).
    ros_on: bool,
    pushes: Pushes,
    /// Where a pushed app's package is staged for the apps' helper
    /// (`--apps-manage-socket`, [`crate::app_push`]): none, and app push is
    /// off on this lamp.
    apps_staging: Option<PathBuf>,
    /// Whether apps are on (`LAMP_STORE_APPS=on`, read once at the start).
    apps_on: bool,
    app_pushes: Pushes,
    /// The computers' own clips (`crate::sounds`): none, and `sound` plays
    /// the hum only.
    sounds: Option<crate::sounds::Sounds>,
    /// The computers' own notes, kept under the state folder's `notes`.
    notes: Option<crate::notes::Notes>,
    /// The recorded moves of the computers' pushed skills (`crate::
    /// pushed_moves`), kept beside the packages: with skill push on.
    moves: Option<crate::pushed_moves::Moves>,
    /// A skill run's linked services, with `LAMP_SKILL_TASKS=on`: none, and
    /// `service.read` and `service.write` are off (`crate::services`).
    services: Option<crate::services::Services>,
    /// Each computer's pairing generation, raised at its every pair,
    /// re-pair and revoke from one counter, so an install asked under one
    /// pairing knows when it's no longer the same (the same key gets the
    /// same id back: Fourteen's and Reviewer-two's P2 on #3910).
    revs: BTreeMap<String, u64>,
    last_rev: u64,
    /// Computers with a `skill.list` or `skill.remove` still with the
    /// helper: one each, and [`ASKING_MOST`] in all.
    asking: BTreeSet<String>,
    /// What the helper must be told of pairings, in order: drained by the
    /// server into one queue, so a later change is never served first.
    helper_changes: Vec<Value>,
    /// What the apps' helper must be told of pairings, in order, as
    /// `helper_changes` (Heron's P1 on #8358), with app push on.
    app_changes: Vec<Value>,
    /// Where those are kept until answered ([`crate::apps_owed`]): none in a
    /// door with no state folder.
    apps_owed: Option<PathBuf>,
    /// One line for every command and its answer ([`crate::journal`]).
    journal: Journal,
}

/// The most `skill.list` and `skill.remove` with the helper at once, all
/// computers together (Reviewer-two's P2 on #3910: each is a connection
/// to root's helper).
pub const ASKING_MOST: usize = 4;

/// The lamp's quiet hours on the door: off by default (the owner's "no
/// limits for developers", 30 Oct). Set (`--quiet-hours`, a
/// `lamp_local_time::QuietWindow`), `say` and `sound` are refused inside
/// this lamp's window and while the lamp's local time isn't known; never
/// with the window `off`, whatever the clock.
pub struct Quiet {
    /// The lamp's zone, or none when it couldn't be read.
    pub local_time: Option<std::sync::Arc<lamp_local_time::LocalTime>>,
    /// This lamp's window; none when its setting is `off`.
    pub window: Option<lamp_local_time::QuietWindow>,
    /// When each computer's refusal was last journaled (unix s), so the
    /// journal says it once a night.
    journaled: BTreeMap<String, u64>,
}

/// Before this, the clock isn't set (a lamp has no battery clock and boots
/// in the past): 2026-01-01 UTC.
pub const CLOCK_SET_AFTER_S: u64 = 1_767_225_600;

impl Quiet {
    pub fn new(local_time: Option<std::sync::Arc<lamp_local_time::LocalTime>>) -> Self {
        Self {
            local_time,
            window: None,
            journaled: BTreeMap::new(),
        }
    }

    /// This lamp's own window, or `None` for `off` (the default).
    pub fn with_window(mut self, window: Option<lamp_local_time::QuietWindow>) -> Self {
        self.window = window;
        self
    }

    /// Why `client`'s say or sound is refused at `wall_s`, if it is.
    fn refuses(&mut self, client: &str, wall_s: u64) -> Option<String> {
        // Off by this lamp's own setting: never quiet.
        let window = self.window?;
        let label = format!("{window} local, this lamp's setting");
        self.refuses_in(client, wall_s, &label, |minute| window.contains(minute))
    }

    /// Why a skill run's say or sound is refused at `wall_s`, if it is
    /// (#7625): the lamp's quiet hours exactly as lamp-skills and the told
    /// path read them (`lamp_local_time::quiet_hours`, today
    /// [`lamp_local_time::QuietWindow::DEFAULT`]; no owner's setting yet),
    /// never a window of lamp-control's own, nor the paired computers'
    /// `--quiet-hours`.
    fn refuses_run(&mut self, client: &str, wall_s: u64) -> Option<String> {
        let label = format!(
            "{} local, a skill's run",
            lamp_local_time::QuietWindow::DEFAULT
        );
        self.refuses_in(client, wall_s, &label, lamp_local_time::quiet_hours)
    }

    /// Why `client`'s say or sound is refused at `wall_s` by the quiet
    /// hours `quiet_at` (a local minute of the day: quiet), said as
    /// `label`; with the lamp's time unknown, quiet.
    fn refuses_in(
        &mut self,
        client: &str,
        wall_s: u64,
        label: &str,
        quiet_at: impl Fn(u16) -> bool,
    ) -> Option<String> {
        let why = match &self.local_time {
            Some(local) if wall_s >= CLOCK_SET_AFTER_S => {
                let minute = local.minute_of_day(wall_s.saturating_mul(1_000));
                if !quiet_at(minute) {
                    return None;
                }
                format!("quiet hours: {label}")
            }
            _ => "quiet hours: the lamp's local time isn't known".to_owned(),
        };
        let last = self.journaled.get(client).copied();
        if last.is_none_or(|last| wall_s.saturating_sub(last) >= 12 * 3_600) {
            eprintln!("lamp-control: {client}'s say or sound refused: {why}");
            self.journaled.insert(client.to_owned(), wall_s);
        }
        Some(why)
    }
}

impl Door {
    /// A door for the lamp `id` named `name`, its clients kept at
    /// `clients_path` (none: in memory only, for tests).
    /// A door for the lamp `id` named `name`, its certificate's SHA-256
    /// `pin`, its clients kept at `clients_path` (none: in memory only).
    pub fn new(
        id: &str,
        name: &str,
        pin: [u8; 32],
        clients: Clients,
        clients_path: Option<PathBuf>,
    ) -> Self {
        Self {
            lamp: json!({"id": id, "name": name, "v": VERSION}),
            language_file: None,
            build: None,
            codes: Codes::new(),
            code_grants: BTreeSet::new(),
            media_dropped: Vec::new(),
            regranted: Vec::new(),
            clients,
            clients_path,
            leases: Leases::new(),
            rates: Rates::new(),
            open: BTreeMap::new(),
            phrases_held: BTreeMap::new(),
            random: SystemRandom::new(),
            unsaved_revokes: BTreeSet::new(),
            runs: crate::runs::Runs::default(),
            pin,
            quiet: None,
            quiet_runs: false,
            push_folder: None,
            ros_on: false,
            pushes: Pushes::default(),
            apps_staging: None,
            apps_on: false,
            app_pushes: Pushes::apps(),
            sounds: None,
            notes: None,
            moves: None,
            services: None,
            revs: BTreeMap::new(),
            last_rev: 0,
            asking: BTreeSet::new(),
            helper_changes: Vec::new(),
            app_changes: Vec::new(),
            apps_owed: None,
            journal: Journal::default(),
        }
    }

    /// The door's lines handed to `journal`, not stderr (tests).
    pub fn with_journal(mut self, journal: Journal) -> Self {
        self.journal = journal;
        self
    }

    /// `client` by its id and paired name, as a line names it.
    fn who(&self, client: &str) -> String {
        journal::who(
            client,
            self.clients.get(client).map(|paired| paired.name.as_str()),
        )
    }

    /// A lease the lamp took back, or suspended, or held again
    /// (docs/control.md, "The journal").
    pub fn journal_lease(&mut self, change: &Change, now_us: u64) {
        let state = json!(change.state);
        let why = change
            .why
            .map(|why| format!(" ({})", json!(why).as_str().unwrap_or_default()))
            .unwrap_or_default();
        let line = format!(
            "{}: lease {} {}{why}",
            self.who(&change.client),
            change.lease,
            state.as_str().unwrap_or_default()
        );
        self.journal.line(&change.client, now_us, &line);
    }

    /// The door's tick: lines left out past a computer's second are said
    /// ([`Journal::tick`]).
    pub fn journal_tick(&mut self, now_us: u64) {
        self.journal.tick(now_us);
    }

    /// A reply that came later ([`Later`]): its op and how it ended, the
    /// refusal's code, never its why.
    pub fn journal_answer(&mut self, client: &str, op: &str, reply: &Value, now_us: u64) {
        let how = if reply["ok"] == json!(true) {
            "ok".to_owned()
        } else {
            format!(
                "refused: {}",
                reply["error"]["code"].as_str().unwrap_or("unknown")
            )
        };
        let line = format!("{}: {op}: answered {how}", self.who(client));
        self.journal.line(client, now_us, &line);
    }

    /// An event sent to `client`: its kind, never its fields.
    pub fn journal_event(&mut self, client: &str, kind: &str, now_us: u64) {
        let line = format!("{}: event {kind} sent", self.who(client));
        self.journal.line(client, now_us, &line);
    }

    /// The owner's language read from `file` (the product's
    /// `/etc/lampOS/setup/language`) for the welcome's and the hello's
    /// `lamp`, at each: `language` is `en` without it.
    pub fn with_language_file(mut self, file: PathBuf) -> Self {
        self.language_file = Some(file);
        self
    }

    /// The lamp's build for the hello's `lamp` (`build`), never the welcome's;
    /// none says nothing.
    pub fn with_build(mut self, build: Option<String>) -> Self {
        self.build = build;
        self
    }

    /// The `lamp` object the welcome carries: id, name, version and the
    /// owner's language (always one of [`crate::language::CODES`]). Never the
    /// build: any connection gets it before it is paired or signed.
    fn lamp_info(&self) -> Value {
        let mut lamp = self.lamp.clone();
        let language = self
            .language_file
            .as_deref()
            .map_or(crate::language::CODES[0], crate::language::read);
        lamp["language"] = json!(language);
        lamp
    }

    /// The `lamp` object the hello's answer carries, once the client is
    /// known: [`Door::lamp_info`] and, when known, the build.
    fn lamp_info_known(&self) -> Value {
        let mut lamp = self.lamp_info();
        if let Some(build) = &self.build {
            lamp["build"] = json!(build);
        }
        lamp
    }

    /// Every rate lifted but the refused actions' guard and the phrase
    /// changes (`--rates off`, lamp-control's default).
    pub fn with_rates_off(mut self) -> Self {
        self.rates = Rates::off();
        self
    }

    /// The quiet hours held on the door (lamp-control's `serve` always
    /// wires them; a door without, as in tests, holds none).
    /// The lamp's own date, `YYYY-MM-DD`, at `wall_s` (unix seconds): none
    /// while its zone is unknown or its clock is not set.
    pub fn local_day(&self, wall_s: u64) -> Option<String> {
        let local = self.quiet.as_ref()?.local_time.as_ref()?;
        (wall_s >= CLOCK_SET_AFTER_S)
            .then(|| lamp_msgs::doctor::day_string(local.day(wall_s.saturating_mul(1_000))))
    }

    pub fn with_quiet_hours(mut self, quiet: Quiet) -> Self {
        self.quiet = Some(quiet);
        self
    }

    /// A skill run's say, sound and turn held in the lamp's quiet hours
    /// (#7625): `serve` turns it on unless `LAMP_CONTROL_QUIET_RUNS` is
    /// exactly `off`; a door without, as in tests, holds runs only to the
    /// lamp's own window.
    pub fn with_quiet_runs(mut self, on: bool) -> Self {
        self.quiet_runs = on;
        self
    }

    /// The quiet hours a skill's run is held to, as its hello's `limits`
    /// says them: the lamp's own (lamp-skills' and the told path's) when
    /// runs are held, else this lamp's setting for computers.
    fn run_quiet_window(&self) -> Option<lamp_local_time::QuietWindow> {
        if self.quiet_runs {
            Some(lamp_local_time::QuietWindow::DEFAULT)
        } else {
            self.quiet.as_ref().and_then(|quiet| quiet.window)
        }
    }

    /// Skill push on, its packages kept in `folder` for the manage helper.
    /// The lamp's name, as `hello` says it (`serverInfo`'s name).
    pub fn lamp_name(&self) -> String {
        self.lamp["name"].as_str().unwrap_or("lamp").to_owned()
    }

    /// The ROS-style session on or off (`LAMP_CONTROL_ROS`).
    pub fn with_ros(mut self, on: bool) -> Self {
        self.ros_on = on;
        self
    }

    pub fn with_push_folder(mut self, folder: PathBuf) -> Self {
        self.moves = Some(crate::pushed_moves::Moves::new(
            folder.join(crate::pushed_moves::MOVES_FOLDER),
        ));
        self.push_folder = Some(folder);
        self
    }

    /// App push given its apps' helper, its packages staged in `staging`;
    /// `on` is `LAMP_STORE_APPS` ([`crate::app_push::on`]): off, every app
    /// op says apps are off.
    pub fn with_app_push(mut self, staging: PathBuf, on: bool) -> Self {
        self.apps_staging = Some(staging);
        self.apps_on = on;
        self
    }

    /// The changes the apps' helper is still owed kept in `path`
    /// (`--state-dir`'s [`crate::apps_owed::OWED`]), so a restart re-tells them.
    pub fn with_apps_owed(mut self, path: PathBuf) -> Self {
        self.apps_owed = Some(path);
        self
    }

    /// Where the apps' helper's owed changes are kept, if anywhere.
    pub fn apps_owed(&self) -> Option<&Path> {
        self.apps_owed.as_deref()
    }

    /// The apps' helper has answered `client`'s `app.push`, asked under
    /// pairing generation `rev` (or failed to): another may begin. The server
    /// removes the staged file. If the pairing changed while the install was
    /// with the helper, the apps' helper is told again what the computer may
    /// have now, after the install, as [`Door::push_installed`] does.
    pub fn app_push_installed(&mut self, client: &str, rev: u64) {
        self.app_pushes.installed(None);
        if self.rev_of(client) == rev {
            return;
        }
        match self.clients.get(client).map(|paired| paired.grants.clone()) {
            Some(grants) => self.tell_apps_grants(client, &grants),
            None => self.tell_apps_off(client),
        }
    }

    /// What the apps' helper must be told of pairings since the last call,
    /// in order; each kept on disk first when a state folder is given.
    pub fn take_app_changes(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.app_changes)
    }

    /// `client`'s pushed apps stopped (not removed), with app push given.
    fn tell_apps_off(&mut self, client: &str) {
        self.owe_apps(json!({ "off_pushed_by": client }));
    }

    /// `client`'s pushed apps held to `grants`: one asking a grant outside
    /// them is stopped.
    fn tell_apps_grants(&mut self, client: &str, grants: &BTreeSet<Grant>) {
        self.owe_apps(json!({ "grants_pushed_by": { "client": client, "grants": grants } }));
    }

    fn owe_apps(&mut self, change: Value) {
        if self.apps_staging.is_none() {
            return;
        }
        if let Some(path) = &self.apps_owed
            && let Err(why) = crate::apps_owed::keep(path, &change)
        {
            eprintln!("lamp-control: {why}: it is told now, but not again after a restart");
        }
        self.app_changes.push(change);
    }

    /// The computers' own notes, if kept.
    pub fn notes(&self) -> Option<&crate::notes::Notes> {
        self.notes.as_ref()
    }

    /// The computers' own notes kept under `folder` (the state folder's
    /// `notes`).
    pub fn with_notes_folder(mut self, folder: PathBuf) -> Self {
        self.notes = Some(crate::notes::Notes::new(folder));
        self
    }

    /// Where the kept moves are, and the package a push left for the
    /// helper, while skill push is on: the install's answer reads the
    /// package for its moves before the door deletes it.
    pub fn moves_folder(&self) -> Option<PathBuf> {
        self.push_folder
            .as_ref()
            .map(|folder| folder.join(crate::pushed_moves::MOVES_FOLDER))
    }

    /// The package a push left for the helper.
    pub fn pushed_package(&self) -> Option<PathBuf> {
        self.push_folder
            .as_ref()
            .map(|folder| folder.join(crate::push::PUSH_FOLDER).join("package.tar"))
    }

    /// The computers' own clips kept under `folder` (the state folder's
    /// `sounds`, which the voice plays from).
    pub fn with_sound_folder(mut self, folder: PathBuf) -> Self {
        self.sounds = Some(crate::sounds::Sounds::new(folder));
        self
    }

    /// A skill run's `service.read` and `service.write` sent on to
    /// lamp-services' tools socket at `socket` (`LAMP_SKILL_TASKS=on`).
    pub fn with_skill_services(mut self, socket: PathBuf) -> Self {
        self.services = Some(crate::services::Services::new(socket));
        self
    }

    /// The manage helper has answered `client`'s install, asked under
    /// pairing generation `rev` (or failed to): another may begin. If the
    /// pairing changed while the install was with the helper (a revoke, a
    /// re-pair, the same key paired again with other grants), the helper
    /// is told again what the computer may have now, after the install,
    /// whatever order it serves requests in (Fourteen's P2 on #3910).
    pub fn push_installed(&mut self, client: &str, rev: u64) {
        self.pushes.installed(self.push_folder.as_deref());
        if self.rev_of(client) == rev {
            return;
        }
        match self.clients.get(client).map(|paired| paired.grants.clone()) {
            Some(grants) => self.tell_helper_grants(client, &grants),
            None => self.tell_helper_off(client),
        }
    }

    /// The helper has answered `client`'s `skill.list` or `skill.remove`.
    pub fn helper_answered(&mut self, client: &str) {
        self.asking.remove(client);
    }

    /// What the helper must be told of pairings since the last call, in
    /// order.
    pub fn take_helper_changes(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.helper_changes)
    }

    /// The pairing generation of `client` now (0 if none): what an install
    /// was asked under, to see whether it still stands.
    pub fn rev_of(&self, client: &str) -> u64 {
        self.revs.get(client).copied().unwrap_or(0)
    }

    fn new_rev(&mut self, client: &str) {
        self.last_rev += 1;
        self.revs.insert(client.to_owned(), self.last_rev);
    }

    /// `client`'s pushed skills off (not deleted), with skill push on, and
    /// its pushed apps stopped, with app push given.
    fn tell_helper_off(&mut self, client: &str) {
        if self.push_folder.is_some() {
            self.helper_changes.push(json!({ "off_pushed_by": client }));
        }
        self.tell_apps_off(client);
    }

    /// `client`'s pushed skills held to `grants`: one asking a grant
    /// outside them is turned off (Eighth's `grants_pushed_by`).
    fn tell_helper_grants(&mut self, client: &str, grants: &BTreeSet<Grant>) {
        if self.push_folder.is_some() {
            self.helper_changes
                .push(json!({ "grants_pushed_by": { "client": client, "grants": grants } }));
        }
        self.tell_apps_grants(client, grants);
    }

    /// A new connection, and the `welcome` to send it first.
    pub fn open(&mut self) -> (Session, Value) {
        let nonce = pairing::nonce(&self.random);
        let session = Session {
            nonce,
            client: None,
            events: BTreeSet::new(),
            phrases: Vec::new(),
            remote: false,
            connection: None,
            local: None,
            run_socket: false,
            app: None,
            inside: false,
        };
        use base64::Engine as _;
        let welcome = json!({
            "ev": "welcome",
            "nonce": base64::engine::general_purpose::STANDARD.encode(nonce),
            "lamp": self.lamp_info(),
        });
        (session, welcome)
    }

    /// A connection that came by the agent socket, whose peer the socket
    /// has already checked: its `hello` is taken as the local agent `client`
    /// (a record [`Door::ensure_local`] made), with no key and no signature.
    pub fn open_local(&mut self, client: &str) -> (Session, Value) {
        let (mut session, welcome) = self.open();
        session.local = Some(client.to_owned());
        (session, welcome)
    }

    /// A connection that came by the run socket, whose peer the socket has
    /// already checked: its `hello` is taken only with a live one-run token.
    pub fn open_run(&mut self) -> (Session, Value) {
        let (mut session, welcome) = self.open();
        session.run_socket = true;
        (session, welcome)
    }

    /// A connection made inside the lamp for `client`'s ROS-style session, whose
    /// service calls it carries (`crate::ros_door::ConnOps`): its session is
    /// `client`'s, with the grants its pairing (or its app's manifest) holds,
    /// helloed without a key, for the one connection that already proved it.
    /// Everything after is the door's own: grants, leases, rates, quiet hours.
    pub fn begin_inside(&mut self, session: &mut Session, client: &str) {
        session.client = Some(client.to_owned());
        session.inside = true;
        *self.open.entry(client.to_owned()).or_default() += 1;
    }

    /// A connection that came by the app socket, whose peer the socket has
    /// already named by its cgroup.
    pub fn open_app(&mut self, app: crate::app_socket::AppPeer) -> (Session, Value) {
        let (mut session, welcome) = self.open();
        session.app = Some(app);
        (session, welcome)
    }

    /// A one-run token for run `run` of `skill`, with `grants` (what the
    /// owner's yes named), until `for_ms` from `now_us`: the run, and its
    /// client now known to the door. Another token for the same run replaces
    /// the first, and the connections of that run are told to close
    /// (the caller does it with [`crate::runs::Run::client`]).
    pub fn mint_run(
        &mut self,
        token: &str,
        run: &str,
        skill: &str,
        grants: BTreeSet<Grant>,
        for_ms: Option<u64>,
        now_us: u64,
    ) -> Result<crate::runs::Run, String> {
        let live = self.runs.mint(token, run, skill, grants, for_ms, now_us)?;
        self.clients
            .add_run(&live.client, skill, live.grants.clone(), now_us / 1_000_000);
        Ok(live)
    }

    /// Marks live run `run` as a make's tried run
    /// ([`crate::runs::Run::tried`], #8157).
    pub fn mark_tried(&mut self, run: &str) {
        self.runs.mark_tried(run);
    }

    /// Marks live run `run` as minted for the owner's named ask
    /// ([`crate::runs::Run::asked_aloud`], #8475).
    pub fn mark_asked_aloud(&mut self, run: &str) {
        self.runs.mark_asked_aloud(run);
    }

    /// Marks live run `run` as a skill's fixed write's, `write`
    /// ([`crate::runs::Run::fixed_write`]).
    pub fn mark_fixed_write(&mut self, run: &str, write: &crate::runs::FixedWrite) {
        self.runs.mark_fixed_write(run, write);
    }

    /// Ends run `run` (and, when `serial` is given, only if it is still that
    /// mint): the run, if it was going. Its client is gone from the door.
    pub fn end_run(&mut self, run: &str, serial: Option<u64>) -> Option<crate::runs::Run> {
        let ended = match serial {
            Some(serial) => self.runs.end_if(run, serial),
            None => self.runs.end(run),
        }?;
        self.clients.end_run(&ended.client);
        Some(ended)
    }

    /// Ends every run whose time is past: the runs, their clients gone.
    pub fn sweep_runs(&mut self, now_us: u64) -> Vec<crate::runs::Run> {
        let ended = self.runs.expire(now_us);
        for run in &ended {
            self.clients.end_run(&run.client);
        }
        ended
    }

    /// The run `token` holds now.
    fn run_of(&self, token: &str, now_us: u64) -> Option<crate::runs::Run> {
        self.runs.of(token, now_us).cloned()
    }

    /// The local agent `user`'s record, made on the first start with the
    /// first grants and kept as the owner's app changes it; its client id.
    pub fn ensure_local(&mut self, user: &str, wall_s: u64) -> std::io::Result<String> {
        let (id, made) = self.clients.ensure_local(user, wall_s);
        // Not kept: the record made in memory is taken out again, so a retry
        // makes and keeps it, and nothing runs on one the file never held;
        // the socket stays off (the caller says why).
        if made && let Err(error) = self.save() {
            self.clients.undo_add(&id, None);
            return Err(error);
        }
        Ok(id)
    }

    /// The owner's app asks for a pairing code with `grants`.
    pub fn issue_code(&mut self, mut grants: BTreeSet<Grant>, now_us: u64) -> String {
        // A linked service is a skill run's alone (the admin socket refuses
        // one in words first).
        grants.retain(|grant| !grant.is_service());
        self.code_grants = grants;
        self.codes.issue(&self.random, now_us)
    }

    /// The owner's app drops the code out, so nobody can pair with it:
    /// whether there was one.
    pub fn cancel_code(&mut self) -> bool {
        self.code_grants.clear();
        self.codes.cancel()
    }

    /// The owner's app takes the lamp back: every lease of `client`, or of
    /// every computer for `None`, is lost as `taken_by_owner_app`, told to
    /// its holder. The computers stay paired.
    pub fn take_back(&mut self, client: Option<&str>, now_us: u64) -> Vec<Change> {
        match client {
            Some(client) => self
                .leases
                .client_gone(client, LeaseWhy::TakenByOwnerApp, now_us),
            None => self.leases.lose(None, LeaseWhy::TakenByOwnerApp, now_us),
        }
    }

    /// The owner's app changes the grants of a paired computer to `grants`,
    /// whole, without a new code (`control.set_grants`): the owner's tap is the
    /// consent, as it is for a code; nothing else ever gives a pairing a grant.
    /// Saved at once (the old grants put back when the file won't take them);
    /// a stream whose grant goes is to end now, and its pushed skills are held
    /// to the new grants, as a re-pair does. The server closes the computer's
    /// connections so it reads its new grants at its next `hello`.
    pub fn set_grants(
        &mut self,
        client: &str,
        mut grants: BTreeSet<Grant>,
    ) -> Result<GrantsSet, SetGrantsRefused> {
        grants.retain(|grant| !grant.is_service());
        let Some((before, unknown)) = self.clients.set_grants(client, grants.clone()) else {
            return Err(SetGrantsRefused::NoSuchComputer);
        };
        let added: Vec<Grant> = grants.difference(&before).copied().collect();
        let removed: Vec<Grant> = before.difference(&grants).copied().collect();
        // Clearing grants this build does not know is a change too: it is saved.
        if added.is_empty() && removed.is_empty() && unknown.is_empty() {
            return Ok(GrantsSet {
                grants,
                added,
                removed,
                media: Vec::new(),
            });
        }
        if let Err(error) = self.save() {
            self.clients.restore_grants(client, (before, unknown));
            return Err(SetGrantsRefused::NotSaved(error.to_string()));
        }
        self.new_rev(client);
        self.tell_helper_grants(client, &grants);
        let media: Vec<Media> = [Media::Camera, Media::Microphone, Media::Speaker]
            .into_iter()
            .filter(|media| removed.contains(&media.grant()))
            .collect();
        Ok(GrantsSet {
            grants,
            added,
            removed,
            media,
        })
    }

    /// A made skill's notes forgotten (#7245): the skill `Some(name)`'s
    /// (its remove, `task_yes_forget`), or every made skill's (`None`,
    /// "forget everything"). How many skills' notes went; none with notes
    /// off.
    pub fn forget_skill_notes(&self, skill: Option<&str>) -> usize {
        let Some(notes) = &self.notes else {
            return 0;
        };
        match skill {
            Some(skill) => {
                notes.forget(&crate::runs::skill_notes_client(skill));
                1
            }
            None => notes.forget_skills(),
        }
    }

    /// The owner revokes `client`: its leases end, told. Whether it was
    /// paired. The server closes its connections at once; a frame that
    /// beats it is refused.
    pub fn revoke(&mut self, client: &str, now_us: u64) -> Revoked {
        let waiting = self.unsaved_revokes.contains(client);
        // At once in memory, whatever the disk does: the computer is refused
        // at its next frame and its leases and rates end (the Reviewer-lead's
        // P2 on #3780: a revoke that waited for a failing disk did nothing).
        let was = self.clients.revoke(client);
        let mut changes = Vec::new();
        if was {
            self.rates.forget(client);
            self.pushes.forget(client);
            self.app_pushes.forget(client);
            changes = self.leases.client_gone(client, LeaseWhy::Revoked, now_us);
            self.unsaved_revokes.insert(client.to_owned());
            self.new_rev(client);
        }
        // Its pushed skills off (not deleted), whether or not it had any;
        // its clips deleted (the local leader's 3 Nov).
        if was || waiting {
            self.tell_helper_off(client);
            if let Some(sounds) = &mut self.sounds {
                sounds.forget(client);
            }
            if let Some(notes) = &mut self.notes {
                notes.forget(client);
            }
            // Its recorded moves too: they were its own.
            if let Some(moves) = &self.moves {
                moves.forget(client);
            }
        }
        // To the file: now, or with the next save that succeeds (a retry,
        // a pairing), so a restart can't bring the key back once the disk
        // takes it (Reviewer-two's P2 on #3736).
        let saved = if was || waiting { self.save() } else { Ok(()) };
        Revoked {
            was: was || waiting,
            changes,
            saved,
        }
    }

    /// What the door kept for `client` beyond its record (its notes, clips
    /// and recorded moves), gone: an app that was removed, whose client id is
    /// its name's ([`crate::app_socket::app_client`]).
    pub fn forget_data(&mut self, client: &str) {
        if let Some(sounds) = &mut self.sounds {
            sounds.forget(client);
        }
        if let Some(notes) = &mut self.notes {
            notes.forget(client);
        }
        if let Some(moves) = &self.moves {
            moves.forget(client);
        }
    }

    /// Revokes taken but not yet written to the file.
    pub fn unsaved_revokes(&self) -> &BTreeSet<String> {
        &self.unsaved_revokes
    }

    /// A connection closed: when its client's last one goes, its leases end.
    pub fn closed(&mut self, session: &Session, now_us: u64) -> Vec<Change> {
        let Some(client) = &session.client else {
            return Vec::new();
        };
        // What the connection held, said once (#8126): the event names and
        // how many phrases it listened for, never a phrase, so a line "0
        // listening for 0 phrases" can be read against a close.
        let events: Vec<String> = session
            .events
            .iter()
            .filter_map(|kind| serde_json::to_value(kind).ok())
            .filter_map(|kind| kind.as_str().map(str::to_owned))
            .collect();
        let held = if events.is_empty() {
            "nothing subscribed".to_owned()
        } else {
            format!("{}, {} phrases", events.join(" "), session.phrases.len())
        };
        let line = format!("{}: connection closed ({held})", self.who(client));
        self.journal.line(client, now_us, &line);
        self.hold_phrases(client, session.nonce, 0);
        let left = self.open.get_mut(client).map(|count| {
            *count = count.saturating_sub(1);
            *count
        });
        if left == Some(0) {
            self.open.remove(client);
            // An app's record lives while it has a connection.
            if session.app.is_some() {
                self.clients.end_run(client);
            }
            return self.leases.client_gone(client, LeaseWhy::Released, now_us);
        }
        Vec::new()
    }

    /// Records how many phrases one connection of `client` listens for.
    fn hold_phrases(&mut self, client: &str, connection: [u8; 32], count: usize) {
        let held = self.phrases_held.entry(client.to_owned()).or_default();
        if count == 0 {
            held.remove(&connection);
        } else {
            held.insert(connection, count);
        }
        if held.is_empty() {
            self.phrases_held.remove(client);
        }
    }

    /// The phrases `client`'s other connections listen for.
    fn phrases_elsewhere(&self, client: &str, connection: [u8; 32]) -> usize {
        self.phrases_held.get(client).map_or(0, |held| {
            held.iter()
                .filter(|(other, _)| **other != connection)
                .map(|(_, count)| count)
                .sum()
        })
    }

    /// The paired computers.
    /// The keys paired again with other grants since last asked, with
    /// their grants now: every connection of each reads them at once.
    pub fn take_regranted(&mut self) -> Vec<(String, BTreeSet<Grant>)> {
        std::mem::take(&mut self.regranted)
            .into_iter()
            .map(|client| {
                let grants = self
                    .clients
                    .get(&client)
                    .map(|paired| paired.grants.clone())
                    .unwrap_or_default();
                (client, grants)
            })
            .collect()
    }

    pub fn clients(&self) -> &Clients {
        &self.clients
    }

    /// The lamp's own events for every lease: a conversation began or ended,
    /// a hand, privacy, a pause, sleep.
    pub fn leases(&mut self) -> &mut Leases {
        &mut self.leases
    }

    /// One frame of `session`'s.
    pub fn handle(
        &mut self,
        session: &mut Session,
        frame: &str,
        parts: &mut dyn Parts,
        now_us: u64,
        wall_s: u64,
    ) -> Outcome {
        let started = std::time::Instant::now();
        let before = session.client.clone();
        let (outcome, op, fields, went) = match protocol::parse(frame) {
            Ok(request) => {
                let (op, fields, went) = (
                    journal::op_name(&request.op),
                    self.journal.fields(&request.op),
                    journal::went(&request.op),
                );
                let outcome = self.answer(session, request, parts, now_us, wall_s);
                (outcome, op, fields, went)
            }
            Err(refused) => (
                reply_refused(refused.re, refused.error),
                "a frame it couldn't read",
                String::new(),
                "",
            ),
        };
        // The computer as it is after the command (a hello names it), or as
        // it was before (a revoke forgets it).
        let client = session.client.clone().or(before);
        let client = client.as_deref().unwrap_or(journal::NOBODY);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let head = format!(
            "{}: {op}{fields}: {}",
            self.who(client),
            answered(&outcome, went)
        );
        self.journal.command(client, now_us, &head, ms);
        outcome
    }

    /// One command's answer, `handle`'s own.
    fn answer(
        &mut self,
        session: &mut Session,
        request: protocol::Request,
        parts: &mut dyn Parts,
        now_us: u64,
        wall_s: u64,
    ) -> Outcome {
        let re = request.id;
        let refuse = |code: ErrorCode, why: String| reply_refused(Some(re), Error::new(code, why));
        let op = request.op;
        // A client revoked since its hello is gone at its next frame.
        if let Some(client) = &session.client
            && self.clients.get(client).is_none()
        {
            let mut outcome = refuse(
                ErrorCode::Unpaired,
                "this computer's pairing was revoked".to_owned(),
            );
            outcome.close = true;
            return outcome;
        }
        match &op {
            Op::Pair { .. } | Op::Ros {} if session.inside => {
                return reply_refused(
                    Some(re),
                    Error::new(
                        ErrorCode::BadRequest,
                        "this connection is the ROS-style session's own: it takes door ops, not pair or ros",
                    ),
                );
            }
            Op::Pair { .. }
                if session.local.is_some() || session.run_socket || session.app.is_some() =>
            {
                return reply_refused(
                    Some(re),
                    Error::new(
                        ErrorCode::BadRequest,
                        if session.run_socket {
                            "this socket is not for pairing: it is a skill run's"
                        } else if session.app.is_some() {
                            "this socket is not for pairing: it is an app's"
                        } else {
                            "this socket is not for pairing: it is the local agent's"
                        },
                    ),
                );
            }
            Op::Pair { name, key, proof } => {
                let outcome = self.pair(session, re, name, key, proof, now_us, wall_s);
                for (client, media) in std::mem::take(&mut self.media_dropped) {
                    parts.media_end(&client, media);
                }
                // Paired again without `agent`: a task it asked that has not
                // started never starts, as with a grant taken away in the
                // owner's app (the Reviewer's P2 on #9130).
                for client in &self.regranted {
                    if !self
                        .clients
                        .get(client)
                        .is_some_and(|paired| paired.grants.contains(&Grant::Agent))
                    {
                        parts.agent_taken(client);
                    }
                }
                return outcome;
            }
            Op::Hello { client, sig, token } => {
                return self.hello(
                    session,
                    re,
                    client,
                    (sig, token.as_deref()),
                    now_us,
                    parts.motion_done(),
                );
            }
            _ => {}
        }
        let Some(client) = session.client.clone() else {
            return refuse(ErrorCode::NoHello, "say hello first".to_owned());
        };
        // A skill run's linked services: off, nothing else is looked at.
        // A make's tried run's ops are done live within its grants, as its
        // real run's (#8180), but for its `say`: answered at once, below,
        // and said after the make (`Parts::say_tried`).
        if matches!(op, Op::ServiceRead { .. } | Op::ServiceWrite { .. }) && self.services.is_none()
        {
            return refuse(ErrorCode::Off, crate::services::OFF.to_owned());
        }
        let grants = self
            .clients
            .get(&client)
            .map(|paired| paired.grants.clone())
            .unwrap_or_default();
        let missing: Vec<String> = op
            .needs()
            .into_iter()
            .filter(|grant| !grant.held_in(&grants))
            .map(|grant| json!(grant).as_str().unwrap_or_default().to_owned())
            .collect();
        if !missing.is_empty() {
            return refuse(ErrorCode::NoGrant, not_granted(&missing));
        }
        if session.remote
            && op
                .needs()
                .iter()
                .any(|grant| matches!(grant, Grant::Camera | Grant::Microphone | Grant::Speaker))
        {
            return refuse(ErrorCode::Refused, LOCAL_ONLY.to_owned());
        }
        // The ROS-style session (docs/ros-door.md): the door's own gate, at
        // the top of the connection's life: `hello` said (above), `bus`
        // held (above), the layer on, and a paired computer's or an app's
        // connection (never the local agent's or a run's). The connection
        // answers the ok and hands itself over, or refuses past the
        // pairing's cap.
        // An installed app asks no model of the lamp yet.
        if matches!(op, Op::ThinkFast { .. }) && session.app.is_some() {
            return refuse(
                ErrorCode::NoGrant,
                crate::think_fast::NOT_FOR_APPS.to_owned(),
            );
        }
        if let Op::Ros {} = &op {
            if !self.ros_on {
                return refuse(ErrorCode::Off, crate::ros_door::OFF.to_owned());
            }
            if session.local.is_some() || session.run_socket {
                return refuse(
                    ErrorCode::BadRequest,
                    "this socket does not take ros: a paired computer's or an app's connection does"
                        .to_owned(),
                );
            }
            let mut held: Vec<String> = grants.iter().copied().map(Grant::wire).collect();
            held.sort();
            let mut outcome = ok(re, json!({"ros": crate::ros_door::ok(&held)}));
            outcome.ros = true;
            return outcome;
        }
        if let Op::ServiceRead { service, args } | Op::ServiceWrite { service, args } = &op {
            // Its grant is held (above); and it is a skill run's, by the run
            // socket, whose run is still going: sent on to lamp-services,
            // which answers off the door's lock.
            // A fixed write's run (LAMP_SKILL_WRITE_AGENT) names its run,
            // so lamp-services holds it to the owner's kept yes, once; its
            // write naming no content of its own is given the skill's
            // (`FixedWrite::covers`), so the run's words never carry it.
            let run = self
                .runs
                .of_client(&client, now_us)
                .filter(|_| session.run_socket)
                .map(|run| {
                    let fixed = run.fixed_write.clone().map(|held| (run.run.clone(), held));
                    (run.skill.clone(), run.run.clone(), fixed, run.asked_aloud)
                });
            let (Some((skill, run_id, fixed_write, asked_aloud)), Some(services)) =
                (run, self.services.clone())
            else {
                return refuse(ErrorCode::NoGrant, crate::services::RUNS_ONLY.to_owned());
            };
            let write = matches!(op, Op::ServiceWrite { .. });
            let mut line = match &fixed_write {
                Some((_, held)) if write && held.covers(args) => crate::services::Services::line(
                    &skill,
                    &run_id,
                    write,
                    held.service(),
                    &held.args(),
                ),
                _ => crate::services::Services::line(&skill, &run_id, write, service, args),
            };
            if let Some((run, _)) = fixed_write {
                line = crate::services::Services::fixed_write(&line, &run);
            }
            // A run minted for the owner's named ask (#8475): named so here,
            // by lamp-control alone, never from the run's own args, so
            // lamp-services may send its write with no yes when the voice's
            // record names its skill. Any other run's line has no mark.
            if asked_aloud {
                line = crate::services::Services::asked_aloud(&line, &run_id);
            }
            return Outcome {
                later: Some(Later {
                    re,
                    client,
                    op: journal::op_name(&op),
                    run: Box::new(move || services.call(&line)),
                }),
                ..Outcome::default()
            };
        }
        match &op {
            Op::Subscribe { events, phrases } => {
                if !phrases.is_empty() && *phrases != session.phrases {
                    // Across all its connections, and a change at most 6 a
                    // minute (Fourteen's P2 on #3868).
                    if self.phrases_elsewhere(&client, session.nonce) + phrases.len()
                        > protocol::PHRASES_MAX
                    {
                        return refuse(
                            ErrorCode::BadRequest,
                            format!(
                                "phrases: at most {} across this computer's connections",
                                protocol::PHRASES_MAX
                            ),
                        );
                    }
                    if let Err(retry_ms) = self.rates.check(&client, Class::Phrases, now_us) {
                        let mut error = Error::new(ErrorCode::Rate, Class::Phrases.says());
                        error.retry_ms = Some(retry_ms);
                        return reply_refused(Some(re), error);
                    }
                    self.rates.count(&client, Class::Phrases, now_us);
                    session.phrases = phrases.clone();
                    self.hold_phrases(&client, session.nonce, phrases.len());
                }
                let new_to_arrivals = !session.events.contains(&EventKind::PersonArrived)
                    && events.contains(&EventKind::PersonArrived);
                session.events.extend(events.iter().copied());
                let mut outcome = ok(re, json!({"events": session.events}));
                // `person.arrived` is an edge, sent once when a face is seen
                // after nobody was, to whoever subscribed then. A computer
                // that subscribes while someone is already there would wait
                // for them to leave and come back: it is told the presence
                // as it stands, once, as its reply goes (the first builder's
                // 1 Dec trace ask on #9075). The shape is the event's own.
                if new_to_arrivals && let Some(there) = parts.arrival_now() {
                    outcome.send.push(json!({
                        "ev": "person.arrived",
                        "at": crate::server::rfc3339_utc(std::time::SystemTime::now()),
                        "count": there["count"],
                        "near": there["near"],
                    }));
                }
                return outcome;
            }
            Op::Unsubscribe { events } => {
                for event in events {
                    session.events.remove(event);
                }
                if !session.events.contains(&EventKind::PhraseHeard) {
                    session.phrases.clear();
                    self.hold_phrases(&client, session.nonce, 0);
                }
                return ok(re, json!({"events": session.events}));
            }
            Op::Get { state } => {
                let mut answer = serde_json::Map::new();
                for kind in state {
                    answer.insert(
                        json!(kind).as_str().unwrap_or_default().to_owned(),
                        parts.state(*kind),
                    );
                }
                return ok(re, json!({"state": answer}));
            }
            Op::LeaseTake {
                parts: wanted,
                for_ms,
                ..
            } => {
                return match self.leases.take(&client, wanted, *for_ms, now_us) {
                    Ok(held) => ok(re, json!({"lease": held.lease, "for_ms": for_ms})),
                    Err(Refusal::Busy { part, holder }) if holder == client => {
                        let suspended = self.leases.has_suspended(&client, part, now_us);
                        reply_refused(Some(re), own_busy(part, suspended))
                    }
                    Err(refusal) => refused_by_lease(re, refusal),
                };
            }
            Op::LeaseRenew { lease, for_ms } => {
                return match self.leases.renew(&client, lease, *for_ms, now_us) {
                    Ok(held) => ok(
                        re,
                        json!({"lease": held.lease, "for_ms": (held.until_us - now_us).div_ceil(1_000)}),
                    ),
                    Err(refusal) => refused_by_lease(re, refusal),
                };
            }
            Op::LeaseRelease { lease } => {
                return match self.leases.release(&client, lease, now_us) {
                    Ok(()) => ok(re, Value::Null),
                    Err(refusal) => refused_by_lease(re, refusal),
                };
            }
            Op::Stop {} => {
                parts.stop(&client, now_us);
                return ok(re, Value::Null);
            }
            Op::SkillPush { .. } | Op::SkillList {} | Op::SkillRemove { .. }
                if self.push_folder.is_none() =>
            {
                return refuse(ErrorCode::Refused, PUSH_OFF.to_owned());
            }
            Op::SkillPush {
                name,
                sha256,
                size,
                part,
                parts: count,
                data,
            } => {
                // A push counts once, at its first part, whatever its parts.
                if *part == 0 {
                    if let Err(retry_ms) = self.rates.check(&client, Class::Push, now_us) {
                        let mut error = Error::new(ErrorCode::Rate, Class::Push.says());
                        error.retry_ms = Some(retry_ms);
                        return reply_refused(Some(re), error);
                    }
                    self.rates.count(&client, Class::Push, now_us);
                }
                // What the helper holds the skill to: this computer, and its
                // grants as they are now; the helper takes it only within
                // 60 s of `at_unix_ms` on its own clock (Eighth on #3504).
                let at_unix_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|since| since.as_millis())
                    .unwrap_or_default();
                let about = json!({
                    "client": client,
                    "client_name": self.clients.get(&client).map(|paired| paired.name.clone()),
                    "grants": grants,
                    "at_unix_ms": at_unix_ms,
                });
                let folder = self.push_folder.clone().expect("push on");
                let part = push::Part {
                    name,
                    sha256,
                    size: *size,
                    part: *part,
                    parts: *count,
                    data,
                };
                return match self
                    .pushes
                    .part(&client, &part, now_us, Some((&folder, &about)))
                {
                    Ok(Step::Got(got)) => ok(re, json!({"got": got})),
                    Ok(Step::Whole { sha256 }) => Outcome {
                        ask: Some(Ask {
                            rev: self.rev_of(&client),
                            ..Ask::install(re, &client, &sha256)
                        }),
                        ..Outcome::default()
                    },
                    Err(error) => reply_refused(Some(re), error),
                };
            }
            Op::AppPush { .. } | Op::AppList {} | Op::AppRemove { .. }
                if self.apps_staging.is_none() =>
            {
                return refuse(ErrorCode::Refused, crate::app_push::NOT_HERE.to_owned());
            }
            Op::AppPush { .. } | Op::AppList {} | Op::AppRemove { .. } if !self.apps_on => {
                return refuse(ErrorCode::Refused, crate::app_push::OFF.to_owned());
            }
            Op::AppPush {
                name,
                sha256,
                size,
                part,
                parts: count,
                data,
            } => {
                if *part == 0 {
                    if let Err(retry_ms) = self.rates.check(&client, Class::AppPush, now_us) {
                        let mut error = Error::new(ErrorCode::Rate, Class::AppPush.says());
                        error.retry_ms = Some(retry_ms);
                        return reply_refused(Some(re), error);
                    }
                    self.rates.count(&client, Class::AppPush, now_us);
                }
                let part = push::Part {
                    name,
                    sha256,
                    size: *size,
                    part: *part,
                    parts: *count,
                    data,
                };
                let (sha256, bytes) = match self.app_pushes.gather(&client, &part, now_us) {
                    Ok(push::Gathered::Got(got)) => return ok(re, json!({"got": got})),
                    Ok(push::Gathered::Whole { sha256, bytes }) => (sha256, bytes),
                    Err(error) => return reply_refused(Some(re), error),
                };
                // Checked here, before a byte is staged: the package as a
                // pushed app, and its grants against this pairing's now.
                let told = match crate::app_push::checked(&bytes, &sha256, name, &grants) {
                    Ok(told) => told,
                    Err(error) => {
                        self.app_pushes.not_installed();
                        return reply_refused(Some(re), error);
                    }
                };
                let staging = self.apps_staging.clone().expect("app push on");
                let path = match push::stage_app(&staging, &sha256, &bytes) {
                    Ok(path) => path,
                    Err(error) => {
                        self.app_pushes.not_installed();
                        eprintln!("lamp-control: app.push: staging the package: {error}");
                        return refuse(
                            ErrorCode::Refused,
                            "the lamp could not keep the package".to_owned(),
                        );
                    }
                };
                let client_name = self.clients.get(&client).map(|paired| paired.name.clone());
                return Outcome {
                    ask: Some(Ask {
                        rev: self.rev_of(&client),
                        ..Ask::app_install(re, &client, client_name.as_deref(), &path, told)
                    }),
                    ..Outcome::default()
                };
            }
            Op::AppList {} | Op::AppRemove { .. } => {
                if self.asking.contains(&client) {
                    return refuse(
                        ErrorCode::Busy,
                        "this computer's last request is still with the lamp's helper".to_owned(),
                    );
                }
                if self.asking.len() >= ASKING_MOST {
                    return refuse(
                        ErrorCode::Busy,
                        "the lamp's apps helper is busy: try again".to_owned(),
                    );
                }
                if let Err(retry_ms) = self.rates.check(&client, Class::AppManage, now_us) {
                    let mut error = Error::new(ErrorCode::Rate, Class::AppManage.says());
                    error.retry_ms = Some(retry_ms);
                    return reply_refused(Some(re), error);
                }
                self.rates.count(&client, Class::AppManage, now_us);
                self.asking.insert(client.clone());
                let ask = match &op {
                    Op::AppRemove { name } => Ask::app_remove(re, &client, name),
                    _ => Ask::app_list(re, &client),
                };
                return Outcome {
                    ask: Some(ask),
                    ..Outcome::default()
                };
            }
            Op::NotesSet { .. }
            | Op::NotesGet { .. }
            | Op::NotesDelete { .. }
            | Op::NotesList { .. }
                if self.notes.is_none() =>
            {
                return refuse(ErrorCode::Refused, NOTES_OFF.to_owned());
            }
            Op::NotesSet { .. }
            | Op::NotesGet { .. }
            | Op::NotesDelete { .. }
            | Op::NotesList { .. } => {
                // Each is a read or a write of the lamp's disk: held to its
                // rate, and counted once the notes took it.
                let class = Class::of(&op).expect("a notes op has a rate");
                if let Err(retry_ms) = self.rates.check(&client, class, now_us) {
                    let mut error = Error::new(ErrorCode::Rate, class.says());
                    error.retry_ms = Some(retry_ms);
                    return reply_refused(Some(re), error);
                }
                let notes = self.notes.as_ref().expect("notes on");
                // A made skill's run, with its switch (#7245): its notes are
                // its skill's, so its next run reads them back. Off, or no
                // live run, the run's own client as before.
                // The session's own client still takes the rate and the reply.
                let kept_as = if crate::runs::skill_notes_on() && session.run_socket {
                    self.runs
                        .of_client(&client, now_us)
                        .map_or(client.clone(), |run| {
                            crate::runs::skill_notes_client(&run.skill)
                        })
                } else {
                    client.clone()
                };
                // A write is kept off the door's lock (two fsyncs took 11 to
                // 15 ms on lamp-75c9, 10 Nov), its answer coming when it is;
                // a read is from memory.
                let answered = match &op {
                    Op::NotesSet { key, value } => notes.set(&kept_as, key, value),
                    Op::NotesDelete { key } => notes.delete(&kept_as, key),
                    Op::NotesGet { key } => notes.get(&kept_as, key).map(|found| {
                        crate::notes::Step::Now(match found {
                            Some(value) => json!({"key": key, "found": true, "value": value}),
                            None => json!({"key": key, "found": false}),
                        })
                    }),
                    Op::NotesList { prefix } => {
                        notes.list(&kept_as, prefix).map(crate::notes::Step::Now)
                    }
                    _ => unreachable!("a notes op"),
                };
                // A write counts whether or not it took: a failed write
                // still cost the disk a try (nine's P3 on banana/store).
                // A busy refusal cost the disk nothing: not counted.
                let busy = matches!(&answered, Err(error) if error.code == ErrorCode::Busy);
                if answered.is_ok() || (class == Class::NotesWrite && !busy) {
                    self.rates.count(&client, class, now_us);
                }
                return match answered {
                    Ok(crate::notes::Step::Now(with)) => ok(re, with),
                    Ok(crate::notes::Step::Later(run)) => Outcome {
                        later: Some(Later {
                            re,
                            client,
                            op: journal::op_name(&op),
                            run,
                        }),
                        ..Outcome::default()
                    },
                    Err(error) => reply_refused(Some(re), error),
                };
            }
            Op::SoundUpload { .. } | Op::SoundList {} | Op::SoundRemove { .. }
                if self.sounds.is_none() =>
            {
                return refuse(ErrorCode::Refused, SOUNDS_OFF.to_owned());
            }
            Op::SoundUpload {
                name,
                sha256,
                size,
                part,
                parts: count,
                data,
            } => {
                let part = crate::sounds::Part {
                    name,
                    sha256,
                    size: *size,
                    part: *part,
                    parts: *count,
                    data,
                };
                let sounds = self.sounds.as_mut().expect("sounds on");
                return match sounds.part(&client, &part, now_us) {
                    Ok(crate::sounds::Step::Got(got)) => ok(re, json!({"got": got})),
                    Ok(crate::sounds::Step::Kept(sound)) => ok(re, json!({"sound": sound})),
                    Err(error) => reply_refused(Some(re), error),
                };
            }
            Op::SoundList {} => {
                let sounds = self.sounds.as_ref().expect("sounds on");
                return ok(re, json!({"sounds": sounds.list(&client)}));
            }
            Op::SoundRemove { name } => {
                let sounds = self.sounds.as_ref().expect("sounds on");
                return match sounds.remove(&client, name) {
                    Ok(()) => ok(re, json!({"removed": name})),
                    Err(error) => reply_refused(Some(re), error),
                };
            }
            Op::SkillList {} | Op::SkillRemove { .. } => {
                // Bounded before the helper is asked: one at a time for each
                // computer, a few for the lamp, and a rate (Reviewer-two's
                // and Fourteen's P2 on #3910).
                if self.asking.contains(&client) {
                    return refuse(
                        ErrorCode::Busy,
                        "this computer's last skill request is still with the lamp's skill helper"
                            .to_owned(),
                    );
                }
                if self.asking.len() >= ASKING_MOST {
                    return refuse(
                        ErrorCode::Busy,
                        "the lamp's skill helper is busy: try again".to_owned(),
                    );
                }
                if let Err(retry_ms) = self.rates.check(&client, Class::Manage, now_us) {
                    let mut error = Error::new(ErrorCode::Rate, Class::Manage.says());
                    error.retry_ms = Some(retry_ms);
                    return reply_refused(Some(re), error);
                }
                self.rates.count(&client, Class::Manage, now_us);
                self.asking.insert(client.clone());
                let ask = match &op {
                    Op::SkillRemove { name } => Ask::remove(re, &client, name),
                    _ => Ask::list(re, &client),
                };
                return Outcome {
                    ask: Some(ask),
                    ..Outcome::default()
                };
            }
            _ => {}
        }
        // A body lease where the op needs one: `joints` names its lease; a
        // move, play or look needs this client to hold the body.
        if let Op::Joints { lease, .. } = &op {
            if let Err(refusal) = self.leases.may_act(&client, lease, Part::Body, now_us) {
                return refused_by_lease(re, refusal);
            }
        } else if op.needs_lease() == Some(Part::Body)
            && !self.leases.holds(&client, Part::Body, now_us)
        {
            // A lease a conversation suspended is still this client's: say
            // so, so a program waits for the `held` event instead of taking
            // a second lease (the lead's 4-lamp show, 10 Nov: `no_lease` on
            // about 1 turn in 6 while `Lease.state` still read held).
            if self.leases.has_suspended(&client, Part::Body, now_us) {
                return reply_refused(Some(re), own_busy(Part::Body, true));
            }
            return refuse(
                ErrorCode::NoLease,
                "take a lease on the body first".to_owned(),
            );
        }
        // No body move at all while another client holds the body, lease or
        // not: a gesture or a feeling would cut across its moves (the
        // Reviewer-lead's P3 on #3715).
        if op.needs().contains(&Grant::Body)
            && let Some(holder) = self.leases.holder(Part::Body, now_us)
            && holder != client
        {
            return refuse(
                ErrorCode::Busy,
                "another computer holds the body".to_owned(),
            );
        }
        // The quiet hours, before the rate, so a refusal isn't counted. A
        // turn meets them with or without a prompt: it opens the lamp to
        // talk.
        // A skill's run meets the lamp's quiet hours whatever a paired
        // computer's setting (#7625): a trigger's or a schedule's run could
        // otherwise talk at 3 a.m.; with the lamp's time unknown, quiet.
        if matches!(op, Op::Say { .. } | Op::Sound { .. } | Op::TurnStart { .. }) {
            let run = session.run_socket && self.quiet_runs;
            let why = match self.quiet.as_mut() {
                Some(quiet) if run => quiet.refuses_run(&client, wall_s),
                Some(quiet) => quiet.refuses(&client, wall_s),
                None if run => Some("quiet hours: the lamp's local time isn't known".to_owned()),
                None => None,
            };
            if let Some(why) = why {
                return refuse(ErrorCode::QuietHours, why);
            }
        }
        let class = Class::of(&op);
        if let Some(class) = class
            && let Err(retry_ms) = self.rates.check(&client, class, now_us)
        {
            let mut error = Error::new(ErrorCode::Rate, class.says());
            error.retry_ms = Some(retry_ms);
            return reply_refused(Some(re), error);
        }
        // A recorded move is sent as the move it is: the same lease, rate,
        // door pre-check and body check, and answer, as a `move`'s.
        let op = match op {
            Op::Play { name, skill } => {
                let Some(moves) = &self.moves else {
                    return refuse(ErrorCode::Refused, NO_MOVES.to_owned());
                };
                match moves.find(&client, &name, skill.as_deref()) {
                    Ok(kept) => Op::Move {
                        step_ms: u32::from(kept.step_ms),
                        frames: kept
                            .frames
                            .iter()
                            .map(|frame| frame.map(i32::from))
                            .collect(),
                        // A recorded move plays as asked today: it never waits.
                        queue: false,
                    },
                    Err(why) => return refuse(ErrorCode::Refused, why),
                }
            }
            op => op,
        };
        parts.asking(session.connection);
        parts.asking_app(
            session
                .app_peer()
                .map(|app| (app.name.as_str(), app.title.as_str())),
        );
        // A make's tried run's `say` is the one op of a try not done live
        // (#8180): the voice holds the make's turn open until the make
        // answers, and the make waits on its try, so a line sent to the
        // voice would wait on itself. It is answered at once and said after
        // the make, in its tried line.
        let tried_say = match &op {
            Op::Say { text, .. }
                if session.run_socket
                    && self
                        .runs
                        .of_client(&client, now_us)
                        .is_some_and(|run| run.tried) =>
            {
                Some(text.clone())
            }
            _ => None,
        };
        let answered = match &tried_say {
            Some(text) => parts.say_tried(&client, re, text).map(Reply::Now),
            None => parts.reply(&client, re, &op, now_us),
        };
        match answered {
            Ok(reply) => {
                // Counted only once the part took it.
                if let Some(class) = class {
                    self.rates.count(&client, class, now_us);
                }
                match reply {
                    Reply::Now(with) => ok(re, with),
                    Reply::Later(run) => Outcome {
                        later: Some(Later {
                            re,
                            client,
                            op: journal::op_name(&op),
                            run,
                        }),
                        ..Outcome::default()
                    },
                }
            }
            Err(error) => {
                let mut outcome = reply_refused(Some(re), error);
                // Past the refusals' bound the connection closes.
                outcome.close = self.rates.take(&client, Class::Refused, now_us).is_err();
                outcome
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pair(
        &mut self,
        session: &mut Session,
        re: u64,
        name: &str,
        key: &str,
        proof: &str,
        now_us: u64,
        wall_s: u64,
    ) -> Outcome {
        let refuse = |why: &str| reply_refused(Some(re), Error::new(ErrorCode::Unpaired, why));
        let (Some(key), Some(proof)) =
            (pairing::bytes_of::<32>(key), pairing::bytes_of::<32>(proof))
        else {
            return refuse("key or proof is not 32 bytes");
        };
        // Room first, so the owner's code is never spent on a lamp that
        // can't keep the computer.
        if !self.clients.has_room_for(&key) {
            return refuse("this lamp keeps as many computers as it can");
        }
        match self
            .codes
            .redeem(&self.pin, &key, &session.nonce, &proof, now_us)
        {
            Ok(()) => {}
            Err(PairRefused::NoCode) => {
                return refuse("no pairing code is out: ask for one in the app");
            }
            // A wrong proof closes its connection: one try each, and
            // never another on the same nonce (the Reviewer-lead's P3).
            Err(PairRefused::WrongProof) => {
                let mut outcome = refuse("the proof does not hold for the code out");
                outcome.close = true;
                return outcome;
            }
            Err(PairRefused::TooSoon(wait_us)) => {
                let mut error = Error::new(ErrorCode::Rate, "one pairing try a second");
                error.retry_ms = Some(wait_us.div_ceil(1_000));
                let mut outcome = reply_refused(Some(re), error);
                outcome.close = true;
                return outcome;
            }
            Err(PairRefused::Full) => return refuse("this lamp keeps as many computers as it can"),
        }
        let grants = std::mem::take(&mut self.code_grants);
        let (id, before) = match self.clients.add(name, &key, grants.clone(), wall_s) {
            Ok(added) => added,
            Err(_) => return refuse("this lamp keeps as many computers as it can"),
        };
        if let Err(error) = self.save() {
            // Memory and the file agree again: a re-paired key keeps its
            // old entry (the Reviewer-lead's P3).
            self.clients.undo_add(&id, before);
            return reply_refused(
                Some(re),
                Error::new(
                    ErrorCode::Refused,
                    format!("could not keep the pairing: {error}"),
                ),
            );
        }
        // A new pairing generation; and a key paired before, now with
        // other grants, has its pushed skills held to the new ones.
        self.new_rev(&id);
        if before
            .as_ref()
            .is_some_and(|before| before.grants != grants)
        {
            self.tell_helper_grants(&id, &grants);
            self.regranted.push(id.clone());
        }
        // Re-paired without the camera or the microphone: a stream it had
        // going ends now, not when it next asks (Thirteen's P2 on #4521).
        for media in [Media::Camera, Media::Microphone, Media::Speaker] {
            if before
                .as_ref()
                .is_some_and(|before| before.grants.contains(&media.grant()))
                && !grants.contains(&media.grant())
            {
                self.media_dropped.push((id.clone(), media));
            }
        }
        // A new key, and nobody holding the light: the lamp may glow once.
        let new_computer = before.is_none();
        let mut outcome = ok(re, json!({"client": id, "grants": grants}));
        outcome.cue = new_computer && self.leases.holder(Part::Light, now_us).is_none();
        outcome
    }

    fn hello(
        &mut self,
        session: &mut Session,
        re: u64,
        client: &str,
        proof: (&str, Option<&str>),
        now_us: u64,
        motion_done: bool,
    ) -> Outcome {
        let (sig, token) = proof;
        // One hello a connection, so its count of open connections stays
        // right (the Reviewer-lead's P3: a second id kept the first's
        // leases open after it closed).
        if session.client.is_some() {
            return reply_refused(
                Some(re),
                Error::new(ErrorCode::BadRequest, "hello once a connection"),
            );
        }
        // By the app socket: the app its cgroup named, with its manifest's
        // grants; the client and signature need only be well-formed, and a
        // token is no part of it.
        if let Some(app) = session.app.clone() {
            if token.is_some() || !crate::runs::plain(client) || sig.len() > 128 {
                let mut outcome = reply_refused(
                    Some(re),
                    Error::new(
                        ErrorCode::BadRequest,
                        "on this socket hello is a plain client id and a signature, no token",
                    ),
                );
                outcome.close = true;
                return outcome;
            }
            self.clients.add_run(
                &app.client,
                &app.name,
                app.grants.clone(),
                now_us / 1_000_000,
            );
            *self.open.entry(app.client.clone()).or_default() += 1;
            session.client = Some(app.client.clone());
            let limits = limits(
                self.quiet.as_ref().and_then(|quiet| quiet.window),
                self.rates.lifted(),
            );
            let mut said = json!({
                "client": app.client,
                "lamp": self.lamp_info(),
                "grants": app.said_grants(),
                "limits": limits,
                "app": app.name,
                "version": app.version,
            });
            // An app may answer the model's calls (`app.call`), said only
            // with `LAMP_APP_TOOLS` on, never a list (#8406).
            if crate::app_calls::on() {
                said["tools"] = json!(true);
            }
            return ok(re, said);
        }
        // By the run socket: a live one-run token and nothing else; the run's
        // own client and the grants the token names. Any other way in, a
        // token is no part of hello.
        if session.run_socket {
            // The hello an SDK sends here, exactly: the placeholder id and the
            // zero signature beside the token. A real client's id or signature
            // is not this socket's way in and is refused, not ignored.
            if client != crate::runs::HELLO_CLIENT || sig != crate::runs::hello_sig() {
                let mut outcome = reply_refused(
                    Some(re),
                    Error::new(
                        ErrorCode::BadRequest,
                        "on this socket hello is client c_0, a zero sig and the token",
                    ),
                );
                outcome.close = true;
                return outcome;
            }
            let run = token.and_then(|token| self.run_of(token, now_us));
            let Some(run) = run else {
                let mut outcome = reply_refused(
                    Some(re),
                    Error::new(ErrorCode::NoGrant, crate::runs::NO_TOKEN),
                );
                outcome.close = true;
                return outcome;
            };
            *self.open.entry(run.client.clone()).or_default() += 1;
            session.client = Some(run.client.clone());
            let limits = limits(self.run_quiet_window(), self.rates.lifted());
            return ok(
                re,
                json!({
                    "client": run.client,
                    "lamp": self.lamp,
                    "grants": run.grants,
                    "limits": limits,
                    "run": run.run,
                    "skill": run.skill,
                }),
            );
        }
        if token.is_some() {
            return reply_refused(
                Some(re),
                Error::new(ErrorCode::BadRequest, "token: only on a skill run's socket"),
            );
        }
        // By the agent socket: no key, no signature; the record the socket
        // named, with grants left (the owner may have taken them all away).
        let local = session
            .local
            .clone()
            .and_then(|id| self.clients.get(&id).filter(|c| c.is_local()).cloned());
        let (client, local_grants) = match (&session.local, local) {
            (Some(_), Some(record)) if !record.grants.is_empty() => {
                (record.id.clone(), Some(record.grants.clone()))
            }
            (Some(_), _) => {
                let mut outcome = reply_refused(
                    Some(re),
                    Error::new(
                        ErrorCode::Unpaired,
                        "the owner has not given the local agent anything: give it grants in the app",
                    ),
                );
                outcome.close = true;
                return outcome;
            }
            (None, _) => (client.to_owned(), None),
        };
        let client = client.as_str();
        let paired = match local_grants {
            Some(grants) => Some(grants),
            None => self
                .clients
                .hello(client, &session.nonce, sig)
                .map(|paired| paired.grants.clone()),
        };
        let Some(grants) = paired else {
            let mut outcome = reply_refused(
                Some(re),
                Error::new(
                    ErrorCode::Unpaired,
                    "not paired, or the signature does not hold",
                ),
            );
            outcome.close = true;
            return outcome;
        };
        *self.open.entry(client.to_owned()).or_default() += 1;
        session.client = Some(client.to_owned());
        let mut limits = limits(
            self.quiet.as_ref().and_then(|quiet| quiet.window),
            self.rates.lifted(),
        );
        // A gesture's, a move's and a feeling's move's `done` (#4209): told
        // so an SDK waits for it only where it comes.
        if motion_done {
            limits["motion_done"] = json!(true);
        }
        ok(
            re,
            // The connection's own id, as the door knows it (a pairing's, an
            // app's, a run's): a program names its `app/<id>/` topics with it.
            json!({
                "client": client,
                "lamp": self.lamp_info_known(),
                "grants": grants,
                "limits": limits,
            }),
        )
    }

    /// Writes the clients out; on success, every revoke not yet written is.
    fn save(&mut self) -> std::io::Result<()> {
        if let Some(path) = &self.clients_path {
            self.clients.save(path)?;
        }
        self.unsaved_revokes.clear();
        Ok(())
    }
}

/// Why a notes op is refused on a lamp that keeps no computer's notes.
pub const NOTES_OFF: &str = "this lamp keeps no computer's notes";

/// Why a clip op is refused on a lamp that keeps no clips.
pub const SOUNDS_OFF: &str = "this lamp keeps no computer's clips";

/// Why a skill op is refused on a lamp where skill push is off.
pub const PUSH_OFF: &str = "skill push is not on this lamp";
/// A `play` where no moves are kept, as skill push is off.
pub const NO_MOVES: &str = "recorded moves come with skill push, which is not on this lamp";

/// The rates and caps `hello` tells, so a client keeps inside them, and
/// this lamp's quiet hours (`"off"` when none). With the rates lifted
/// (`--rates off`) it says `"rates": "off"` and only the windows still held,
/// the refused actions' and the phrase changes', so a client doesn't pace
/// itself to rates the door doesn't hold.
pub fn limits(quiet: Option<lamp_local_time::QuietWindow>, rates_off: bool) -> Value {
    let class = |class: Class| -> Value {
        class
            .windows()
            .iter()
            .map(|(most, within)| json!({"most": most, "within_ms": within / 1_000}))
            .collect()
    };
    if rates_off {
        return json!({
            "rates": "off",
            "refused": class(Class::Refused),
            "phrases": class(Class::Phrases),
            "hold_max_ms": protocol::HOLD_MAX_MS,
            "lease_max_ms": protocol::LEASE_MAX_MS,
            "say_max_bytes": protocol::SAY_MAX_BYTES,
            "sounds": sounds_limits(),
            "notes": notes_limits(),
            "quiet_hours": quiet_hours_of(quiet),
            "ring": ring_limits(),
            "ros": crate::ros_door::limits(),
        });
    }
    json!({
        "joints": class(Class::Joints),
        "motion": class(Class::Motion),
        "light": class(Class::Light),
        "say": class(Class::Say),
        "express": class(Class::Express),
        "refused": class(Class::Refused),
        "phrases": class(Class::Phrases),
        "push": class(Class::Push),
        "manage": class(Class::Manage),
        "hold_max_ms": protocol::HOLD_MAX_MS,
        "lease_max_ms": protocol::LEASE_MAX_MS,
        "say_max_bytes": protocol::SAY_MAX_BYTES,
        "sounds": sounds_limits(),
        "notes": notes_limits(),
        "quiet_hours": quiet_hours_of(quiet),
        "ring": ring_limits(),
        "ros": crate::ros_door::limits(),
    })
}

/// A computer's notes, as hello tells them (`crate::notes`): what a key and
/// a value may be, how much each computer keeps, and the rates of writes and
/// reads.
fn notes_limits() -> Value {
    let class = |class: Class| -> Value {
        class
            .windows()
            .iter()
            .map(|(most, within)| json!({"most": most, "within_ms": within / 1_000}))
            .collect()
    };
    json!({
        "key_max_bytes": crate::notes::KEY_MOST_BYTES,
        "value_max_bytes": crate::notes::VALUE_MOST_BYTES,
        "keys_max": crate::notes::KEYS_MOST,
        "bytes_max": crate::notes::TOTAL_MOST_BYTES,
        "writes": class(Class::NotesWrite),
        "reads": class(Class::NotesRead),
    })
}

/// A computer's clips, as hello tells them (`crate::sounds`): a clip's
/// format and length, how it is sent, and the store each computer has.
fn sounds_limits() -> Value {
    json!({
        "rate_hz": crate::sounds::CLIP_RATE,
        "clip_max_ms": u64::from(crate::sounds::CLIP_MOST_FRAMES) * 1_000
            / u64::from(crate::sounds::CLIP_RATE),
        "clip_max_bytes": crate::sounds::CLIP_MOST_BYTES,
        "part_max_chars": protocol::SKILL_PART_MAX_CHARS,
        "parts_max": protocol::SOUND_PARTS_MAX,
        "clips_max": crate::sounds::CLIPS_MOST,
        "store_max_bytes": crate::sounds::STORE_MOST_BYTES,
    })
}

/// The ring as `light`'s `pixels` see it (docs/control.md, "The ring, pixel
/// by pixel"): how many pixels, in order around the ring from pixel 0, so a
/// computer never assumes the count.
fn ring_limits() -> Value {
    json!({"pixels": lamp_msgs::LightRequest::PIXELS})
}

/// A window as hello tells it: `{"from": "22:00", "to": "07:00"}`, or
/// `"off"`.
fn quiet_hours_of(quiet: Option<lamp_local_time::QuietWindow>) -> Value {
    let hhmm = |minute: u16| format!("{:02}:{:02}", minute / 60, minute % 60);
    match quiet {
        Some(window) => json!({"from": hhmm(window.from), "to": hhmm(window.to)}),
        None => json!("off"),
    }
}

/// Whether the rates are lifted, from `--rates off|default` first, then
/// `LAMP_CONTROL_RATES`, else off: lifted on every lamp, the person's
/// decision (30 Oct 02:1x, "remove the rate"), the refused actions' guard and the phrase
/// changes kept ([`crate::rate::Class::kept_when_off`]). `default` turns
/// the rates back on. A bad value stops lamp-control at its start.
pub fn rates_off_of(flag: Option<&str>, env: Option<&str>) -> Result<bool, String> {
    let (from, value) = match (flag, env) {
        (Some(flag), _) => ("--rates", flag),
        (None, Some(env)) => ("LAMP_CONTROL_RATES", env),
        (None, None) => return Ok(true),
    };
    match value.trim() {
        "off" => Ok(true),
        "default" => Ok(false),
        other => Err(format!("{from} {other:?}: off or default")),
    }
}

/// This lamp's quiet hours from its setting: `--quiet-hours` first, then
/// `LAMP_CONTROL_QUIET`, else off (the owner's "no limits for developers",
/// 30 Oct). A window turns them on; a bad value stops lamp-control at its
/// start.
pub fn quiet_window_of(
    flag: Option<&str>,
    env: Option<&str>,
) -> Result<Option<lamp_local_time::QuietWindow>, String> {
    match (flag, env) {
        (Some(flag), _) => {
            lamp_local_time::QuietWindow::parse(flag).map_err(|e| format!("--quiet-hours {e}"))
        }
        (None, Some(env)) => {
            lamp_local_time::QuietWindow::parse(env).map_err(|e| format!("LAMP_CONTROL_QUIET {e}"))
        }
        (None, None) => Ok(None),
    }
}

/// A lease change as the event its holder is told.
pub fn event_of(change: &Change) -> Value {
    protocol::lease_event(&change.lease, change.state, change.why)
}

/// How a command ended, for its line: `ok` and where it went, handed to the
/// skill helper, or the refusal's code, never its why (it may carry what was
/// asked).
fn answered(outcome: &Outcome, went: &str) -> String {
    let closing = if outcome.close { ", closing" } else { "" };
    if outcome.ask.is_some() {
        return format!("handed to the skill helper{closing}");
    }
    if outcome.later.is_some() {
        return format!("handed to {went}{closing}");
    }
    let Some(reply) = outcome.send.first() else {
        return format!("no answer{closing}");
    };
    if reply["ok"] == json!(true) {
        format!("ok, to {went}{closing}")
    } else {
        let code = reply["error"]["code"].as_str().unwrap_or("unknown");
        format!("refused: {code}{closing}")
    }
}

fn ok(re: u64, with: Value) -> Outcome {
    Outcome {
        send: vec![protocol::ok(re, with)],
        ..Outcome::default()
    }
}

fn reply_refused(re: Option<u64>, error: Error) -> Outcome {
    Outcome {
        send: vec![protocol::refused(re, &error)],
        ..Outcome::default()
    }
}

/// A take refused because this computer holds the part itself: by a lease
/// a conversation suspended (it comes back when they stop), or by one it
/// still has, not "another computer" (the lead's lamp run, 10 Nov).
fn own_busy(part: Part, suspended: bool) -> Error {
    let part = json!(part);
    let part = part.as_str().unwrap_or_default();
    Error::new(
        ErrorCode::Busy,
        if suspended {
            format!(
                "your lease on the {part} is suspended while someone talks to the lamp: it is yours again when they stop"
            )
        } else {
            format!("you already hold the {part}: use the lease you have")
        },
    )
}

fn refused_by_lease(re: u64, refusal: Refusal) -> Outcome {
    let error = match refusal {
        Refusal::Busy { part, .. } => Error::new(
            ErrorCode::Busy,
            format!(
                "another computer holds the {}",
                json!(part).as_str().unwrap_or_default()
            ),
        ),
        Refusal::NoLease => Error::new(ErrorCode::NoLease, "no such lease of this computer's"),
        Refusal::Lost(why) => Error::new(
            ErrorCode::LeaseLost,
            json!(why).as_str().unwrap_or_default(),
        ),
        Refusal::Suspended => {
            Error::new(ErrorCode::Busy, "suspended while someone talks to the lamp")
        }
        Refusal::BadHold => Error::new(
            ErrorCode::BadRequest,
            format!("for_ms: from 1 to {}", protocol::LEASE_MAX_MS),
        ),
    };
    reply_refused(Some(re), error)
}

/// What a refusal for a missing grant says. For `camera` and `microphone` it adds the honest way out: only the
/// owner can add them, with a new pairing code that names them or by changing the computer's grants
/// (`set_grants`, `lamp-control grants`, #6277); a developer's own edit of the pairing file is no way.
pub(crate) const APP_DOES_NOT_GRANT_HINT: &str = "only the owner can add it: with a new pairing code that names it, or by changing the grants of this computer";

fn not_granted(missing: &[String]) -> String {
    let said = format!("not granted: {}", missing.join(", "));
    if missing
        .iter()
        .any(|grant| grant == "camera" || grant == "microphone")
    {
        format!("{said} ({APP_DOES_NOT_GRANT_HINT})")
    } else {
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer refused its own body take says whose lease holds it
    /// (the lead's lamp run, 10 Nov: "another computer" for its own).
    #[test]
    fn a_take_refused_by_its_own_lease_does_not_blame_another_computer() {
        assert_eq!(
            own_busy(Part::Body, true).why,
            "your lease on the body is suspended while someone talks to the lamp: it is yours again when they stop"
        );
        assert_eq!(
            own_busy(Part::Body, false).why,
            "you already hold the body: use the lease you have"
        );
    }
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use ring::signature::{Ed25519KeyPair, KeyPair as _};

    const S: u64 = 1_000_000;
    const PIN: [u8; 32] = [7; 32];

    #[derive(Default)]
    struct Fake {
        did: Vec<String>,
        stopped: Vec<String>,
        media_ended: Vec<(String, Media)>,
        refuse_with: Option<Error>,
        /// The people the watch says are in view now, fresh: none, nobody.
        presence: Option<Value>,
    }

    impl Parts for Fake {
        fn act(&mut self, client: &str, _: u64, op: &Op, _: u64) -> Result<Value, Error> {
            if let Some(error) = self.refuse_with.clone() {
                return Err(error);
            }
            self.did.push(format!(
                "{client} {}",
                serde_json::to_value(op).unwrap()["op"].as_str().unwrap()
            ));
            Ok(Value::Null)
        }
        fn state(&self, kind: StateKind) -> Value {
            json!({"kind": kind})
        }
        fn arrival_now(&self) -> Option<Value> {
            self.presence
                .clone()
                .filter(|presence| presence["count"].as_u64().unwrap_or(0) > 0)
        }
        fn stop(&mut self, client: &str, _: u64) {
            self.stopped.push(client.to_owned());
        }
        fn media_end(&mut self, client: &str, media: Media) {
            self.media_ended.push((client.to_owned(), media));
        }
        fn say_tried(&mut self, client: &str, _: u64, text: &str) -> Result<Value, Error> {
            self.did.push(format!("{client} say_tried {text}"));
            Ok(json!({"to": "make"}))
        }
    }

    struct Computer {
        keys: Ed25519KeyPair,
    }

    impl Computer {
        fn new(seed: u8) -> Self {
            Self {
                keys: Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap(),
            }
        }
        fn key(&self) -> [u8; 32] {
            self.keys.public_key().as_ref().try_into().unwrap()
        }
        fn nonce_of(welcome: &Value) -> [u8; 32] {
            pairing::bytes_of(welcome["nonce"].as_str().unwrap()).unwrap()
        }
        fn pair_frame(&self, code: &str, welcome: &Value) -> String {
            let proof = pairing::pair_proof(code, &PIN, &self.key(), &Self::nonce_of(welcome));
            json!({"id": 1, "op": "pair", "name": "Dev's laptop", "key": STANDARD.encode(self.key()), "proof": STANDARD.encode(proof)}).to_string()
        }
        fn hello_frame(&self, welcome: &Value) -> String {
            let sig = self
                .keys
                .sign(&[pairing::HELLO_CONTEXT, &Self::nonce_of(welcome)].concat());
            json!({"id": 2, "op": "hello", "client": pairing::client_id(&self.key()), "sig": STANDARD.encode(sig)}).to_string()
        }
    }

    fn reply(outcome: &Outcome) -> &Value {
        assert_eq!(outcome.send.len(), 1, "{outcome:?}");
        &outcome.send[0]
    }

    fn code_of(outcome: &Outcome) -> Option<&str> {
        reply(outcome)["error"]["code"].as_str()
    }

    /// A door with `computer` paired with `grants`, and a session said hello.
    fn paired(computer: &Computer, grants: &[Grant]) -> (Door, Session, Fake) {
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let code = door.issue_code(grants.iter().copied().collect(), 0);
        let (mut session, welcome) = door.open();
        let outcome = door.handle(
            &mut session,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        let outcome = door.handle(
            &mut session,
            &computer.hello_frame(&welcome),
            &mut fake,
            S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        (door, session, fake)
    }

    /// The ROS-style session's gate (docs/ros-door.md): `ros` before
    /// `hello` is `no_hello`; without the `bus` grant `no_grant`; with the
    /// layer off (the default) `off`; with all three, ok and the hand-over
    /// flag, the grants held and the caps said. Only then, and `hello`'s
    /// `limits.ros` says the same caps.
    #[test]
    fn ros_is_refused_before_hello_without_bus_and_while_off_and_taken_otherwise() {
        let computer = Computer::new(81);
        let ros = r#"{"id":5,"op":"ros"}"#;
        // Before hello: no_hello, whatever the lamp's switch.
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None).with_ros(true);
        let mut fake = Fake::default();
        let (mut stranger, _) = door.open();
        let outcome = door.handle(&mut stranger, ros, &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_hello"), "{outcome:?}");
        assert!(!outcome.ros);
        // Said hello, without bus: no_grant, naming it.
        let (door_light, mut light, mut fake) = paired(&computer, &[Grant::Light]);
        let mut door_light = door_light.with_ros(true);
        let outcome = door_light.handle(&mut light, ros, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
        assert!(
            reply(&outcome)["error"]["why"]
                .as_str()
                .unwrap()
                .contains("bus")
        );
        assert!(!outcome.ros);
        // With bus, the layer off (the default): off.
        let (mut door_off, mut off, mut fake) = paired(&computer, &[Grant::Bus]);
        let outcome = door_off.handle(&mut off, ros, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&outcome), Some("off"), "{outcome:?}");
        assert!(!outcome.ros);
        // With bus and the layer on: ok, handed over, and its caps said.
        let (door_on, mut on, mut fake) = paired(&computer, &[Grant::Bus, Grant::Look]);
        let mut door_on = door_on.with_ros(true);
        let outcome = door_on.handle(&mut on, ros, &mut fake, 2 * S, 1);
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        assert!(outcome.ros, "the connection is handed over after the ok");
        assert_eq!(reply(&outcome)["re"], 5);
        assert_eq!(reply(&outcome)["ros"]["protocol"], "foxglove.websocket.v1");
        assert_eq!(reply(&outcome)["ros"]["grants"], json!(["bus", "look"]));
        assert_eq!(reply(&outcome)["ros"]["caps"], crate::ros_door::limits());
    }

    /// `hello`'s `limits` lists the ROS-style session's caps, in both the
    /// rates-on and the rates-off shapes, so an SDK keeps under them.
    #[test]
    fn hello_limits_list_the_ros_caps_with_the_rates_on_and_off() {
        for off in [false, true] {
            let told = limits(None, off);
            assert_eq!(told["ros"], crate::ros_door::limits(), "rates off: {off}");
            assert_eq!(told["ros"]["connections"], crate::server::PER_PEER_MAX);
        }
    }

    /// The pairing cue (#7471): a computer paired for the first time says the
    /// lamp may glow once; the same key paired again, with the same grants or
    /// others, does not; and neither does a new one while a computer holds the
    /// light. The reply is the same either way: the cue is no part of it.
    #[test]
    fn a_new_computer_asks_for_the_cue_and_a_re_pair_or_a_held_light_does_not() {
        let first = Computer::new(51);
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let pair =
            |door: &mut Door, fake: &mut Fake, computer: &Computer, grants: &[Grant], at: u64| {
                let code = door.issue_code(grants.iter().copied().collect(), at);
                let (mut session, welcome) = door.open();
                door.handle(
                    &mut session,
                    &computer.pair_frame(&code, &welcome),
                    fake,
                    at,
                    1,
                )
            };
        let new = pair(&mut door, &mut fake, &first, &[Grant::Light], S);
        assert_eq!(reply(&new)["ok"], true, "{new:?}");
        assert!(new.cue, "a key paired for the first time asks for the cue");
        // One pairing try a second: each a few seconds after the last.
        let again = pair(&mut door, &mut fake, &first, &[Grant::Light], 5 * S);
        assert_eq!(reply(&again)["ok"], true, "{again:?}");
        assert!(!again.cue, "the same key paired again asks for nothing");
        let changed = pair(
            &mut door,
            &mut fake,
            &first,
            &[Grant::Light, Grant::Speak],
            10 * S,
        );
        assert_eq!(reply(&changed)["ok"], true, "{changed:?}");
        assert!(!changed.cue, "nor with other grants: nobody new came in");
        // The reply says nothing of the cue: the same fields for a new key and a re-pair.
        let fields = |outcome: &Outcome| {
            reply(outcome)
                .as_object()
                .map(|reply| reply.keys().cloned().collect::<Vec<_>>())
        };
        assert_eq!(fields(&new), fields(&again));
        assert!(fields(&new).is_some_and(|keys| !keys.iter().any(|key| key.contains("cue"))));
        // A computer holds the light: a new one pairs, and the cue is not asked.
        let holder = pairing::client_id(&first.key());
        door.leases
            .take(&holder, &[Part::Light], 30_000, 15 * S)
            .unwrap();
        let second = Computer::new(52);
        let held = pair(&mut door, &mut fake, &second, &[Grant::Light], 20 * S);
        assert_eq!(reply(&held)["ok"], true, "{held:?}");
        assert!(!held.cue, "a held light is never taken for a cue");
    }

    /// Thirteen's P2 on #4521: a computer re-paired without the camera has
    /// its stream ended at once, and nothing else of it; re-paired keeping
    /// the camera, its stream goes on.
    #[test]
    fn a_re_pairing_that_drops_the_camera_ends_its_stream_at_once() {
        let computer = Computer::new(41);
        let (mut door, _, mut fake) = paired(&computer, &[Grant::Light, Grant::Camera]);
        let id = pairing::client_id(&computer.key());
        // One pairing try a second: each a few seconds after the last.
        let pair_again = |door: &mut Door, fake: &mut Fake, grants: &[Grant], at: u64| {
            let code = door.issue_code(grants.iter().copied().collect(), at);
            let (mut session, welcome) = door.open();
            let outcome = door.handle(
                &mut session,
                &computer.pair_frame(&code, &welcome),
                fake,
                at,
                1,
            );
            assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        };
        pair_again(&mut door, &mut fake, &[Grant::Light, Grant::Camera], 5 * S);
        assert!(
            fake.media_ended.is_empty(),
            "the camera kept, the stream goes on"
        );
        pair_again(&mut door, &mut fake, &[Grant::Light], 10 * S);
        assert_eq!(fake.media_ended, [(id, Media::Camera)]);
        assert!(
            fake.stopped.is_empty(),
            "only the camera, not its light or leases"
        );
    }

    /// The owner's app changes a paired computer's grants, whole, with no new
    /// code: a grant gained works at once for the computer's open connection
    /// (the lamp reads grants at each op), a grant lost is refused at once and
    /// its stream is to end, and the same list changes nothing.
    #[test]
    fn the_owners_app_changes_a_computers_grants_without_a_new_code() {
        let computer = Computer::new(43);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Light]);
        let id = pairing::client_id(&computer.key());
        let snapshot = r#"{"id":9,"op":"camera.snapshot"}"#;
        let refused = door.handle(&mut session, snapshot, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&refused), Some("no_grant"));
        // Camera gained.
        let set = door
            .set_grants(&id, [Grant::Light, Grant::Camera].into())
            .expect("a paired computer");
        assert_eq!(set.added, [Grant::Camera]);
        assert!(set.removed.is_empty() && set.media.is_empty());
        let after = door.handle(&mut session, snapshot, &mut fake, 3 * S, 1);
        assert_ne!(code_of(&after), Some("no_grant"), "{after:?}");
        // The same list: nothing changes.
        let same = door
            .set_grants(&id, [Grant::Light, Grant::Camera].into())
            .expect("a paired computer");
        assert!(same.added.is_empty() && same.removed.is_empty() && same.media.is_empty());
        // Camera lost, microphone gained: the camera's stream is to end.
        let set = door
            .set_grants(&id, [Grant::Light, Grant::Microphone].into())
            .expect("a paired computer");
        assert_eq!(set.added, [Grant::Microphone]);
        assert_eq!(set.removed, [Grant::Camera]);
        assert_eq!(set.media, [Media::Camera]);
        let refused = door.handle(&mut session, snapshot, &mut fake, 4 * S, 1);
        assert_eq!(code_of(&refused), Some("no_grant"));
        // Another computer's id, or none, is refused and nothing changes.
        assert_eq!(
            door.set_grants("c_nobody", [Grant::Body].into()),
            Err(SetGrantsRefused::NoSuchComputer)
        );
        assert_eq!(
            door.clients().clients[0].grants,
            [Grant::Light, Grant::Microphone].into()
        );
    }

    /// Grants this build does not know (a newer lamp-control's, kept in the file) are cleared by a change of grants,
    /// saved even when the known list is the same: "exactly that list", and none comes back with an update.
    #[test]
    fn a_change_of_grants_clears_the_ones_this_build_does_not_know() {
        let newer = pairing::Client {
            id: "c_newer".to_owned(),
            name: "laptop".to_owned(),
            key: "k".to_owned(),
            grants: [Grant::Light].into(),
            unknown_grants: ["teleport".to_owned()].into(),
            paired_at: 1,
        };
        let mut door = Door::new(
            "lamp-75c9",
            "Lamp",
            PIN,
            Clients {
                clients: vec![newer],
                ..Clients::default()
            },
            None,
        );
        // The same known list still clears the unknown one, and says what moved (nothing known).
        let same = door
            .set_grants("c_newer", [Grant::Light].into())
            .expect("a paired computer");
        assert!(same.added.is_empty() && same.removed.is_empty());
        assert!(door.clients().clients[0].unknown_grants.is_empty());
        let _ = door
            .set_grants("c_newer", [Grant::Body].into())
            .expect("a paired computer");
        let kept = &door.clients().clients[0];
        assert_eq!(kept.grants, [Grant::Body].into());
        assert!(kept.unknown_grants.is_empty());
    }

    /// A client with no key at all (the lamp's own local agent) has its grants
    /// changed like any other: `set_grants` reads and writes only the grants,
    /// never the key, and its key stays empty.
    #[test]
    fn a_client_with_an_empty_key_can_have_its_grants_changed() {
        let local = pairing::Client {
            id: "c_local".to_owned(),
            name: "local agent".to_owned(),
            key: String::new(),
            grants: [Grant::Light].into(),
            unknown_grants: BTreeSet::new(),
            paired_at: 1,
        };
        let mut door = Door::new(
            "lamp-75c9",
            "Lamp",
            PIN,
            Clients {
                clients: vec![local],
                ..Clients::default()
            },
            None,
        );
        let set = door
            .set_grants("c_local", [Grant::Light, Grant::Notes].into())
            .expect("a client with an empty key");
        assert_eq!(set.added, [Grant::Notes]);
        let kept = &door.clients().clients[0];
        assert_eq!(kept.key, "");
        assert_eq!(kept.grants, [Grant::Light, Grant::Notes].into());
    }

    /// The app taking `speaker` away lists the speaker's stream to end, as it does
    /// the camera's and the microphone's; a change that leaves it granted does not.
    #[test]
    fn the_apps_grant_change_that_drops_the_speaker_lists_its_stream_to_end() {
        let computer = Computer::new(44);
        let (mut door, _, _) = paired(&computer, &[Grant::Light, Grant::Speaker]);
        let id = pairing::client_id(&computer.key());
        let kept = door
            .set_grants(&id, [Grant::Light, Grant::Speaker, Grant::Body].into())
            .expect("a paired computer");
        assert_eq!(kept.added, [Grant::Body]);
        assert!(
            kept.media.is_empty(),
            "speaker still granted: {:?}",
            kept.media
        );
        let dropped = door
            .set_grants(&id, [Grant::Light, Grant::Body].into())
            .expect("a paired computer");
        assert_eq!(dropped.removed, [Grant::Speaker]);
        assert_eq!(dropped.media, [Media::Speaker]);
    }

    /// As the camera's: a computer re-paired without the microphone has its
    /// stream ended at once; one re-paired without both has both ended.
    #[test]
    fn a_re_pairing_that_drops_the_microphone_ends_its_stream_at_once() {
        let computer = Computer::new(42);
        let all = [Grant::Light, Grant::Camera, Grant::Microphone];
        let (mut door, _, mut fake) = paired(&computer, &all);
        let id = pairing::client_id(&computer.key());
        let pair_again = |door: &mut Door, fake: &mut Fake, grants: &[Grant], at: u64| {
            let code = door.issue_code(grants.iter().copied().collect(), at);
            let (mut session, welcome) = door.open();
            let outcome = door.handle(
                &mut session,
                &computer.pair_frame(&code, &welcome),
                fake,
                at,
                1,
            );
            assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        };
        pair_again(&mut door, &mut fake, &[Grant::Light, Grant::Camera], 5 * S);
        assert_eq!(fake.media_ended, [(id.clone(), Media::Microphone)]);
        pair_again(&mut door, &mut fake, &all, 10 * S);
        assert_eq!(fake.media_ended.len(), 1, "granted again, nothing ends");
        pair_again(&mut door, &mut fake, &[Grant::Light], 15 * S);
        assert_eq!(
            fake.media_ended[1..],
            [(id.clone(), Media::Camera), (id, Media::Microphone)]
        );
        assert!(fake.stopped.is_empty(), "only the streams, not its light");
    }

    /// docs/control.md, "The journal": one line a command, naming the
    /// computer by id and paired name, its op, how it ended and where it
    /// went, and the time it took; never a say's words, a phrase, a proof or
    /// a signature. Leases taken back and events sent are lines too.
    #[test]
    fn every_command_is_one_journal_line_with_nothing_it_carried() {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let into = lines.clone();
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None).with_journal(
            Journal::to(move |line| into.lock().unwrap().push(line.to_owned())),
        );
        let mut fake = Fake::default();
        let computer = Computer::new(3);
        let code = door.issue_code([Grant::Light, Grant::Speak, Grant::Hear].into(), 0);
        let (mut session, welcome) = door.open();
        let pair = computer.pair_frame(&code, &welcome);
        let hello = computer.hello_frame(&welcome);
        let said = "The build on desk two passed.";
        let frames = [
            pair.clone(),
            hello.clone(),
            r#"{"id":3,"op":"light","colour":"blue","level":2,"for_ms":10000}"#.to_owned(),
            json!({"id": 4, "op": "say", "text": said}).to_string(),
            r#"{"id":5,"op":"subscribe","events":["phrase.heard"],"phrases":["good night lamp"]}"#
                .to_owned(),
            r#"{"id":6,"op":"gesture","name":"nod"}"#.to_owned(),
            "not json".to_owned(),
        ];
        for (n, frame) in frames.iter().enumerate() {
            door.handle(&mut session, frame, &mut fake, S + n as u64, 1);
        }
        let client = pairing::client_id(&computer.key());
        // Its paired name, "Dev's laptop", isn't a plain word: the id names it.
        let who = format!("{client} (a name the door doesn't write)");
        door.journal_lease(
            &Change {
                client: client.clone(),
                lease: "l_9".into(),
                state: protocol::LeaseState::Lost,
                why: Some(protocol::LeaseWhy::Hand),
            },
            2 * S,
        );
        door.journal_event(&client, "phrase.heard", 2 * S);
        let lines = lines.lock().unwrap().clone();
        let shape = |line: &str| {
            // The time each took, then nothing after it.
            let (head, ms) = line.rsplit_once(", ").unwrap();
            assert!(
                ms.ends_with(" ms") && ms[..ms.len() - 3].parse::<f64>().is_ok(),
                "{line}"
            );
            head.to_owned()
        };
        assert_eq!(shape(&lines[0]), "lamp-control: -: pair: ok, to the door");
        assert_eq!(
            shape(&lines[1]),
            format!("lamp-control: {who}: hello: ok, to the door")
        );
        assert_eq!(
            shape(&lines[2]),
            format!(
                "lamp-control: {who}: light (blue, level 2, steady, for_ms 10000): ok, to the ring, by light/request"
            )
        );
        assert_eq!(
            shape(&lines[3]),
            format!(
                "lamp-control: {who}: say ({}, exact): ok, to the voice, by say.sock",
                door.journal.said(said)
            )
        );
        assert_eq!(
            shape(&lines[4]),
            format!("lamp-control: {who}: subscribe (phrase.heard): ok, to the door")
        );
        assert_eq!(
            shape(&lines[5]),
            format!("lamp-control: {who}: gesture (nod): refused: no_grant")
        );
        assert_eq!(
            shape(&lines[6]),
            format!("lamp-control: {who}: a frame it couldn't read: refused: bad_request")
        );
        assert_eq!(
            lines[7],
            format!("lamp-control: {who}: lease l_9 lost (hand)")
        );
        assert_eq!(
            lines[8],
            format!("lamp-control: {who}: event phrase.heard sent")
        );
        assert_eq!(lines.len(), 9);
        // Nothing a command carried is in any line.
        let pair: Value = serde_json::from_str(&pair).unwrap();
        let hello: Value = serde_json::from_str(&hello).unwrap();
        let carried = [
            said,
            "desk two",
            "good night lamp",
            pair["proof"].as_str().unwrap(),
            pair["key"].as_str().unwrap(),
            hello["sig"].as_str().unwrap(),
            code.as_str(),
            "Dev's laptop",
        ];
        for line in &lines {
            for secret in carried {
                assert!(!line.contains(secret), "{secret:?} in {line}");
            }
        }
    }

    /// Fourteen's P2 on #3868: a computer holds at most 16 phrases across
    /// all its connections, and changes them at most 6 times a minute; the
    /// same phrases again cost nothing.
    #[test]
    fn phrases_are_capped_across_connections_and_their_changes_are_rated() {
        let computer = Computer::new(1);
        let (mut door, mut first, mut fake) = paired(&computer, &[Grant::Hear]);
        let subscribe = |n: std::ops::Range<usize>| {
            let phrases: Vec<String> = n.map(|n| format!("\"phrase number {n}\"")).collect();
            format!(
                r#"{{"id":3,"op":"subscribe","events":["phrase.heard"],"phrases":[{}]}}"#,
                phrases.join(",")
            )
        };
        let ten = door.handle(&mut first, &subscribe(0..10), &mut fake, 2 * S, 1);
        assert_eq!(reply(&ten)["ok"], true, "{ten:?}");
        // The same ten again: no change, no rate.
        for _ in 0..8 {
            let again = door.handle(&mut first, &subscribe(0..10), &mut fake, 2 * S, 1);
            assert_eq!(reply(&again)["ok"], true, "{again:?}");
        }
        // A second connection of the same computer: 10 + 7 is past 16.
        let (mut second, welcome) = door.open();
        let hello = door.handle(
            &mut second,
            &computer.hello_frame(&welcome),
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&hello)["ok"], true, "{hello:?}");
        let over = door.handle(&mut second, &subscribe(10..17), &mut fake, 2 * S, 1);
        assert_eq!(code_of(&over), Some("bad_request"));
        assert!(
            reply(&over)["error"]["why"]
                .as_str()
                .unwrap()
                .contains("across")
        );
        let six = door.handle(&mut second, &subscribe(10..16), &mut fake, 2 * S, 1);
        assert_eq!(reply(&six)["ok"], true, "{six:?}");
        // The first connection closing gives its ten back.
        door.closed(&first, 3 * S);
        let more = door.handle(&mut second, &subscribe(10..26), &mut fake, 3 * S, 1);
        assert_eq!(reply(&more)["ok"], true, "{more:?}");
        // Changes: 3 so far; 3 more fit the minute, the seventh is rated.
        for n in 0..3 {
            let change = door.handle(&mut second, &subscribe(n..n + 2), &mut fake, 4 * S, 1);
            assert_eq!(reply(&change)["ok"], true, "{change:?}");
        }
        let rated = door.handle(&mut second, &subscribe(5..7), &mut fake, 4 * S, 1);
        assert_eq!(code_of(&rated), Some("rate"));
        assert_eq!(reply(&rated)["error"]["why"], "phrases: 6 changes a minute");
    }

    /// harness-reviewer's P2 on #4360: `--rates off` keeps the phrase
    /// changes at 6 a minute, a privacy bound on `hear`, not pacing.
    #[test]
    fn rates_off_still_rates_phrase_changes() {
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Hear]);
        let mut door = door.with_rates_off();
        let subscribe = |n: usize| {
            format!(
                r#"{{"id":3,"op":"subscribe","events":["phrase.heard"],"phrases":["phrase number {n}"]}}"#
            )
        };
        for n in 0..6 {
            let change = door.handle(&mut session, &subscribe(n), &mut fake, 2 * S, 1);
            assert_eq!(reply(&change)["ok"], true, "{n}: {change:?}");
        }
        let rated = door.handle(&mut session, &subscribe(6), &mut fake, 2 * S, 1);
        assert_eq!(code_of(&rated), Some("rate"));
        assert_eq!(reply(&rated)["error"]["why"], "phrases: 6 changes a minute");
    }

    #[test]
    fn a_computer_pairs_with_the_owners_code_then_says_hello_on_each_connection() {
        let computer = Computer::new(1);
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let (mut session, welcome) = door.open();
        assert_eq!(welcome["ev"], "welcome");
        assert_eq!(
            welcome["lamp"],
            json!({"id": "lamp-75c9", "name": "Lamp", "v": 1, "language": "en"})
        );
        // Before anything: only pair and hello.
        let outcome = door.handle(
            &mut session,
            r#"{"id":9,"op":"gesture","name":"nod"}"#,
            &mut fake,
            S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("no_hello"));
        // No code out yet.
        let outcome = door.handle(
            &mut session,
            &computer.pair_frame("12345678", &welcome),
            &mut fake,
            S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("unpaired"));
        let code = door.issue_code([Grant::Body, Grant::Light].into(), S);
        let outcome = door.handle(
            &mut session,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            2 * S,
            1,
        );
        let paired = reply(&outcome);
        assert_eq!(paired["client"], pairing::client_id(&computer.key()));
        assert_eq!(paired["grants"], json!(["body", "light"]));
        // Paired, but not hello'd on this connection yet.
        let outcome = door.handle(
            &mut session,
            r#"{"id":9,"op":"gesture","name":"nod"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("no_hello"));
        // A hello signed over another connection's nonce closes the connection.
        let (_, other_welcome) = door.open();
        let outcome = door.handle(
            &mut session,
            &computer.hello_frame(&other_welcome),
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("unpaired"));
        assert!(outcome.close);
        let outcome = door.handle(
            &mut session,
            &computer.hello_frame(&welcome),
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&outcome)["grants"], json!(["body", "light"]));
        assert_eq!(
            reply(&outcome)["client"],
            pairing::client_id(&computer.key())
        );
        assert_eq!(
            reply(&outcome)["limits"]["say"][0],
            json!({"most": 6, "within_ms": 60000})
        );
        let outcome = door.handle(
            &mut session,
            r#"{"id":9,"op":"gesture","name":"nod"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&outcome), &json!({"re": 9, "ok": true}));
        assert_eq!(
            fake.did,
            [format!("{} gesture", pairing::client_id(&computer.key()))]
        );
        // A second connection says hello with the same key and no new code.
        let (mut again, welcome) = door.open();
        let outcome = door.handle(
            &mut again,
            &computer.hello_frame(&welcome),
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true);
        // A stranger never gets in.
        let stranger = Computer::new(2);
        let (mut theirs, welcome) = door.open();
        let outcome = door.handle(
            &mut theirs,
            &stranger.hello_frame(&welcome),
            &mut fake,
            3 * S,
            1,
        );
        assert!(outcome.close);
    }

    /// harness-reviewer's P2 on #3778: an action the part refuses isn't
    /// counted against its rate.
    #[test]
    fn an_action_the_part_refuses_is_not_counted() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Body, Grant::Light]);
        fake.refuse_with = Some(Error::new(ErrorCode::Refused, "not routed"));
        let express = r#"{"id":3,"op":"express","feeling":"happy"}"#;
        let refused = door.handle(&mut session, express, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&refused), Some("refused"));
        fake.refuse_with = None;
        // Twenty a minute are taken (the refused one wasn't counted), and
        // the twenty-first in that minute is the rate's.
        for n in 0..20 {
            let taken = door.handle(&mut session, express, &mut fake, 3 * S + n, 1);
            assert_eq!(reply(&taken)["ok"], true, "{n}: {:?}", taken.send);
        }
        let again = door.handle(&mut session, express, &mut fake, 4 * S, 1);
        assert_eq!(code_of(&again), Some("rate"));
        assert_eq!(reply(&again)["error"]["why"], "express: 20 a minute");
        // A minute after the first, one has room again.
        let later = door.handle(&mut session, express, &mut fake, 63 * S, 1);
        assert_eq!(reply(&later)["ok"], true, "{:?}", later.send);
    }

    /// Fourteen's P3 on #3798: refused actions are bounded, 20 a second;
    /// past that the connection closes.
    #[test]
    fn spinning_refused_actions_closes_the_connection() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Light]);
        fake.refuse_with = Some(Error::new(ErrorCode::Refused, "no"));
        let light = r#"{"id":3,"op":"light","colour":"warm","level":3,"for_ms":1000}"#;
        for n in 0..20 {
            let outcome = door.handle(&mut session, light, &mut fake, 2 * S + n, 1);
            assert_eq!(code_of(&outcome), Some("refused"));
            assert!(!outcome.close, "closed at {n}");
        }
        let outcome = door.handle(&mut session, light, &mut fake, 2 * S + 20, 1);
        assert!(outcome.close);
        // A second later the window has room again.
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Light]);
        fake.refuse_with = Some(Error::new(ErrorCode::Refused, "no"));
        for n in 0..20 {
            door.handle(&mut session, light, &mut fake, 2 * S + n, 1);
        }
        let later = door.handle(&mut session, light, &mut fake, 3 * S + 20, 1);
        assert!(!later.close);
    }

    /// The quiet hours on the door (#3917, one definition in #3924): a
    /// computer's `say` and `sound` are refused `quiet_hours` from 22:00 to
    /// 07:00 local, and while the lamp's local time isn't known; the refusal
    /// reaches no part and isn't counted against the rate.
    #[test]
    fn say_and_sound_are_refused_in_the_quiet_hours_and_while_the_time_is_unknown() {
        let computer = Computer::new(1);
        let (door, mut session, mut fake) =
            paired(&computer, &[Grant::Speak, Grant::Light, Grant::Hear]);
        // UTC+7, as the lamps' own; 2026-10-28 at 00:00 UTC is 07:00 there.
        let utc7 = std::sync::Arc::new(lamp_local_time::LocalTime::Offset(7 * 60));
        let mut door = door.with_quiet_hours(
            Quiet::new(Some(utc7)).with_window(Some(lamp_local_time::QuietWindow::DEFAULT)),
        );
        const MIDNIGHT_UTC: u64 = 1_793_145_600;
        let at = |hour_local: u64| MIDNIGHT_UTC + ((hour_local + 24 - 7) % 24) * 3_600;
        macro_rules! send {
            ($door:expr, $frame:expr, $wall_s:expr) => {
                $door.handle(&mut session, $frame, &mut fake, 2 * S, $wall_s)
            };
        }
        let say = r#"{"id":3,"op":"say","text":"Hi."}"#;
        let sound = r#"{"id":4,"op":"sound","name":"hum"}"#;
        // A turn, with a prompt or without, opens the lamp to talk.
        let turn = r#"{"id":6,"op":"turn.start"}"#;
        let prompted = r#"{"id":7,"op":"turn.start","prompt":"Shall we go over the list?"}"#;
        for hour in [22, 23, 0, 3, 6] {
            for frame in [say, sound, turn, prompted] {
                let refused = send!(door, frame, at(hour));
                assert_eq!(
                    code_of(&refused),
                    Some("quiet_hours"),
                    "{hour}: {refused:?}"
                );
                assert_eq!(
                    reply(&refused)["error"]["why"],
                    "quiet hours: 22:00 to 07:00 local, this lamp's setting"
                );
            }
        }
        // Nothing reached a part, and a light at night is the ring's to clamp.
        let light = r#"{"id":5,"op":"light","colour":"warm","level":2,"for_ms":1000}"#;
        assert_eq!(reply(&send!(door, light, at(23)))["ok"], true);
        assert_eq!(fake.did.len(), 1, "{:?}", fake.did);
        assert!(fake.did[0].ends_with(" light"), "{:?}", fake.did);
        // By day it goes through, and the night's refusals weren't counted:
        // six says a minute is still the rate.
        for id in 0..6 {
            let frame = format!(r#"{{"id":{},"op":"say","text":"Hi."}}"#, 10 + id);
            assert_eq!(reply(&send!(door, &frame, at(12)))["ok"], true, "{id}");
        }
        // A clock that isn't set yet, or a zone that couldn't be read: quiet.
        let unset = send!(door, say, 1_000);
        assert_eq!(code_of(&unset), Some("quiet_hours"));
        assert_eq!(
            reply(&unset)["error"]["why"],
            "quiet hours: the lamp's local time isn't known"
        );
        let (door, mut session, mut fake) = paired(&Computer::new(2), &[Grant::Speak]);
        let mut door = door.with_quiet_hours(
            Quiet::new(None).with_window(Some(lamp_local_time::QuietWindow::DEFAULT)),
        );
        let unknown = door.handle(&mut session, say, &mut fake, 2 * S, at(12));
        assert_eq!(code_of(&unknown), Some("quiet_hours"));
        assert!(fake.did.is_empty());
    }

    /// A refusal for `camera` or `microphone` says the app doesn't grant it yet (only a code made on the lamp does); the others keep
    /// their short words.
    #[test]
    fn a_missing_camera_or_microphone_grant_says_the_app_does_not_grant_it() {
        let send = |door: &mut Door, session: &mut Session, fake: &mut Fake, frame: &str| {
            door.handle(session, frame, fake, 2 * S, 1)
        };
        let (mut door, mut session, mut fake) = paired(&Computer::new(1), &[Grant::Light]);
        let refused = send(
            &mut door,
            &mut session,
            &mut fake,
            r#"{"id":3,"op":"camera.snapshot"}"#,
        );
        assert_eq!(code_of(&refused), Some("no_grant"));
        assert_eq!(
            reply(&refused)["error"]["why"],
            "not granted: camera (only the owner can add it: with a new pairing code that names it, or by changing the grants of this computer)"
        );
        let refused = send(
            &mut door,
            &mut session,
            &mut fake,
            r#"{"id":4,"op":"microphone.stream","on":true}"#,
        );
        assert_eq!(
            reply(&refused)["error"]["why"],
            "not granted: microphone (only the owner can add it: with a new pairing code that names it, or by changing the grants of this computer)"
        );
        let refused = send(
            &mut door,
            &mut session,
            &mut fake,
            r#"{"id":5,"op":"say","text":"x"}"#,
        );
        assert_eq!(reply(&refused)["error"]["why"], "not granted: speak");
    }

    /// docs/control.md, "Turns and listening": `turn.start` needs `speak`
    /// and `hear`, `turn.end` `speak` and `listen.set` `hear`; a turn counts
    /// in say's rate; none needs a lease, and another computer's `voice`
    /// lease doesn't stop a turn, as it doesn't stop a say. The journal
    /// names a turn's prompt by its length and tag, never its words.
    #[test]
    fn turns_and_listening_need_their_grants_and_a_turn_counts_as_a_say() {
        let send = |door: &mut Door, session: &mut Session, fake: &mut Fake, frame: &str| {
            door.handle(session, frame, fake, 2 * S, 1)
        };
        let start = r#"{"id":3,"op":"turn.start"}"#;
        let end = r#"{"id":4,"op":"turn.end"}"#;
        let mute = r#"{"id":5,"op":"listen.set","on":false}"#;
        let (mut door, mut session, mut fake) = paired(&Computer::new(1), &[Grant::Speak]);
        let refused = send(&mut door, &mut session, &mut fake, start);
        assert_eq!(code_of(&refused), Some("no_grant"));
        assert_eq!(reply(&refused)["error"]["why"], "not granted: hear");
        assert_eq!(
            code_of(&send(&mut door, &mut session, &mut fake, mute)),
            Some("no_grant")
        );
        assert_eq!(
            reply(&send(&mut door, &mut session, &mut fake, end))["ok"],
            true
        );
        let (mut door, mut session, mut fake) = paired(&Computer::new(2), &[Grant::Hear]);
        let refused = send(&mut door, &mut session, &mut fake, start);
        assert_eq!(reply(&refused)["error"]["why"], "not granted: speak");
        assert_eq!(
            code_of(&send(&mut door, &mut session, &mut fake, end)),
            Some("no_grant")
        );
        assert_eq!(
            reply(&send(&mut door, &mut session, &mut fake, mute))["ok"],
            true
        );
        assert_eq!(fake.did.len(), 1, "{:?}", fake.did);

        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let into = lines.clone();
        let (door, mut session, mut fake) = paired(&Computer::new(3), &[Grant::Speak, Grant::Hear]);
        let mut door = door.with_journal(Journal::to(move |line| {
            into.lock().unwrap().push(line.to_owned())
        }));
        // Another computer holds the voice: a turn goes on, as a say would.
        door.leases()
            .take("c_other", &[Part::Voice], 30_000, 2 * S)
            .unwrap();
        let prompt = "Shall we go over today's list?";
        for id in 0..3 {
            let frame = json!({"id": 10 + id, "op": "turn.start", "prompt": prompt}).to_string();
            assert_eq!(
                reply(&send(&mut door, &mut session, &mut fake, &frame))["ok"],
                true
            );
            let frame = format!(r#"{{"id":{},"op":"say","text":"Hi."}}"#, 20 + id);
            assert_eq!(
                reply(&send(&mut door, &mut session, &mut fake, &frame))["ok"],
                true
            );
        }
        // Six in the minute: say's rate.
        let refused = send(&mut door, &mut session, &mut fake, start);
        assert_eq!(code_of(&refused), Some("rate"), "{refused:?}");
        let lines = lines.lock().unwrap();
        let turn = lines
            .iter()
            .find(|line| line.contains("turn.start ("))
            .expect("a turn's line");
        assert!(turn.contains("30 characters, tag "), "{turn}");
        assert!(turn.contains("ok, to the voice, by say.sock"), "{turn}");
        assert!(
            !lines.iter().any(|line| line.contains("today")),
            "{lines:?}"
        );
    }

    /// #8126: a second subscribe for `phrase.heard` replaces the connection's
    /// phrases (8, then 16), and the connection's close says once what it
    /// held (the event names and a phrase count, never a phrase), so a line
    /// "0 listening for 0 phrases" can be read without anyone's journal.
    #[test]
    fn a_closed_connection_says_what_it_held_and_a_second_subscribe_replaces_the_phrases() {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let into = lines.clone();
        let (door, mut session, mut fake) = paired(&Computer::new(4), &[Grant::Hear, Grant::Look]);
        let mut door = door.with_journal(Journal::to(move |line| {
            into.lock().unwrap().push(line.to_owned())
        }));
        let subscribe = |events: &str, n: usize| {
            let phrases: Vec<String> = (0..n).map(|n| format!("\"start workout {n}\"")).collect();
            format!(
                r#"{{"id":3,"op":"subscribe","events":[{events}],"phrases":[{}]}}"#,
                phrases.join(",")
            )
        };
        let eight = door.handle(
            &mut session,
            &subscribe("\"phrase.heard\"", 8),
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&eight)["ok"], true, "{eight:?}");
        assert_eq!(session.phrases().len(), 8);
        let sixteen = door.handle(
            &mut session,
            &subscribe("\"phrase.heard\"", 16),
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(reply(&sixteen)["ok"], true, "{sixteen:?}");
        assert_eq!(session.phrases().len(), 16);
        let person = r#"{"id":4,"op":"subscribe","events":["person.arrived"]}"#;
        assert_eq!(
            reply(&door.handle(&mut session, person, &mut fake, 4 * S, 1))["ok"],
            true
        );
        door.closed(&session, 5 * S);
        let lines = lines.lock().unwrap();
        let closed = lines
            .iter()
            .find(|line| line.contains("connection closed"))
            .unwrap_or_else(|| panic!("no close line in {lines:?}"));
        assert!(
            closed.contains("person.arrived phrase.heard") && closed.contains("16 phrases"),
            "{closed}"
        );
        assert!(!closed.contains("start workout"), "{closed}");
    }

    /// A lamp's own quiet hours (`--quiet-hours`): `off` refuses nothing,
    /// not even with the time unknown; a window within a day and one across
    /// midnight refuse inside it only, saying it; hello's limits tell it.
    #[test]
    fn a_lamps_own_quiet_hours_are_held_and_told() {
        use lamp_local_time::QuietWindow;
        let utc7 = std::sync::Arc::new(lamp_local_time::LocalTime::Offset(7 * 60));
        const MIDNIGHT_UTC: u64 = 1_793_145_600;
        let at = |minute_local: u64| MIDNIGHT_UTC + ((minute_local + 1_440 - 420) % 1_440) * 60;
        let say = r#"{"id":3,"op":"say","text":"Hi."}"#;
        let hello_limits = |door: &mut Door, fake: &mut Fake, computer: &Computer| {
            let (mut session, welcome) = door.open();
            let outcome = door.handle(&mut session, &computer.hello_frame(&welcome), fake, S, 1);
            reply(&outcome)["limits"]["quiet_hours"].clone()
        };
        // A window, local minutes and whether each is quiet, and hello's word.
        type Case = (Option<QuietWindow>, &'static [(u64, bool)], Value);
        let cases: [Case; 4] = [
            (None, &[(23 * 60, false), (3 * 60, false)], json!("off")),
            (
                Some(QuietWindow::DEFAULT),
                &[
                    (21 * 60 + 59, false),
                    (22 * 60, true),
                    (6 * 60 + 59, true),
                    (7 * 60, false),
                ],
                json!({"from": "22:00", "to": "07:00"}),
            ),
            (
                QuietWindow::parse("23:30-06:15").unwrap(),
                &[
                    (23 * 60 + 29, false),
                    (23 * 60 + 30, true),
                    (6 * 60 + 14, true),
                    (6 * 60 + 15, false),
                ],
                json!({"from": "23:30", "to": "06:15"}),
            ),
            (
                QuietWindow::parse("13:00-14:00").unwrap(),
                &[
                    (12 * 60 + 59, false),
                    (13 * 60, true),
                    (13 * 60 + 59, true),
                    (14 * 60, false),
                    (23 * 60, false),
                ],
                json!({"from": "13:00", "to": "14:00"}),
            ),
        ];
        for (n, (window, minutes, told)) in cases.into_iter().enumerate() {
            let computer = Computer::new(10 + n as u8);
            let (door, mut session, mut fake) = paired(&computer, &[Grant::Speak]);
            let mut door =
                door.with_quiet_hours(Quiet::new(Some(utc7.clone())).with_window(window));
            assert_eq!(
                hello_limits(&mut door, &mut fake, &computer),
                told,
                "{window:?}"
            );
            for (i, (minute, quiet)) in minutes.iter().enumerate() {
                // Each say a minute apart from the last, inside the rate.
                let outcome = door.handle(
                    &mut session,
                    say,
                    &mut fake,
                    (2 + 61 * i as u64) * S,
                    at(*minute),
                );
                if *quiet {
                    assert_eq!(
                        code_of(&outcome),
                        Some("quiet_hours"),
                        "{window:?} {minute}"
                    );
                    let why = format!(
                        "quiet hours: {} local, this lamp's setting",
                        window.unwrap()
                    );
                    assert_eq!(reply(&outcome)["error"]["why"], json!(why));
                } else {
                    assert_eq!(
                        reply(&outcome)["ok"],
                        true,
                        "{window:?} {minute}: {outcome:?}"
                    );
                }
            }
        }
        // Off holds even while the lamp's time isn't known.
        let (door, mut session, mut fake) = paired(&Computer::new(20), &[Grant::Speak]);
        let mut door = door.with_quiet_hours(Quiet::new(None).with_window(None));
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 2 * S, 1_000))["ok"],
            true
        );
    }

    /// Quiet hours are off by default (the owner's "no limits for
    /// developers", 30 Oct): a door wired as `serve` wires it with no
    /// setting refuses no say or sound, by night or with the lamp's time
    /// unknown, and hello says `off`, the lease bound and no say length.
    #[test]
    fn quiet_hours_are_off_by_default_and_a_say_at_an_unknown_time_goes_through() {
        let computer = Computer::new(30);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Speak]);
        let window = quiet_window_of(None, None).unwrap();
        let mut door = door.with_quiet_hours(Quiet::new(None).with_window(window));
        let say = r#"{"id":3,"op":"say","text":"Hi."}"#;
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 2 * S, 1_000))["ok"],
            true
        );
        let sound = r#"{"id":4,"op":"sound","name":"chime"}"#;
        assert_eq!(
            reply(&door.handle(&mut session, sound, &mut fake, 3 * S, 1_000))["ok"],
            true
        );
        // 23:00 at UTC+7 on 2026-10-28, the zone known, no window set: said.
        let utc7 = std::sync::Arc::new(lamp_local_time::LocalTime::Offset(7 * 60));
        let other = Computer::new(31);
        let (door, mut session, mut fake) = paired(&other, &[Grant::Speak]);
        let mut door = door.with_quiet_hours(Quiet::new(Some(utc7)));
        let night = 1_793_145_600 + 16 * 3_600;
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 2 * S, night))["ok"],
            true
        );
        let (mut session, welcome) = door.open();
        let hello = door.handle(&mut session, &other.hello_frame(&welcome), &mut fake, S, 1);
        let limits = &reply(&hello)["limits"];
        assert_eq!(limits["quiet_hours"], "off");
        assert_eq!(limits["hold_max_ms"], 30_000);
        assert_eq!(limits["lease_max_ms"], 600_000);
        assert_eq!(limits["say_max_bytes"], 900);
        assert!(limits.get("say_max_chars").is_none());
        assert!(limits.get("take_max_ms").is_none());
    }

    /// #7625 (lamp-9adf, 18 Nov): a skill's run spoke for itself 6 min 19 s
    /// after a night ask, through its own `say`, with quiet hours off for
    /// computers. A run's say, sound and turn meet the lamp's quiet hours
    /// whatever the computers' setting, and while the lamp's time is
    /// unknown; by day they go; a paired computer is as before; and with
    /// `LAMP_CONTROL_QUIET_RUNS=off` a run is as before too.
    #[test]
    fn a_skill_runs_say_is_held_in_the_lamps_quiet_hours_and_a_computers_is_not() {
        let utc7 = std::sync::Arc::new(lamp_local_time::LocalTime::Offset(7 * 60));
        const MIDNIGHT_UTC: u64 = 1_793_145_600;
        let at = |hour_local: u64| MIDNIGHT_UTC + ((hour_local + 24 - 7) % 24) * 3_600;
        let say = r#"{"id":3,"op":"say","text":"Here is your plan."}"#;
        let sound = r#"{"id":4,"op":"sound","name":"chime"}"#;
        let turn = r#"{"id":6,"op":"turn.start"}"#;
        // Quiet hours off for computers (the product's default), held for runs.
        let (door, mut session, mut fake) = run_door(&[Grant::Speak, Grant::Hear], None);
        let mut door = door
            .with_quiet_hours(Quiet::new(Some(utc7.clone())))
            .with_quiet_runs(true);
        for hour in [22, 23, 0, 3, 6] {
            for frame in [say, sound, turn] {
                let refused = door.handle(&mut session, frame, &mut fake, 2 * S, at(hour));
                assert_eq!(
                    code_of(&refused),
                    Some("quiet_hours"),
                    "{hour}: {refused:?}"
                );
                assert_eq!(
                    reply(&refused)["error"]["why"],
                    "quiet hours: 22:00 to 07:00 local, a skill's run"
                );
            }
        }
        assert!(fake.did.is_empty(), "{:?}", fake.did);
        // By day the run says it.
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 3 * S, at(12)))["ok"],
            true
        );
        // The lamp's time unknown: a run is quiet, as a computer is with a window.
        let unknown = door.handle(&mut session, say, &mut fake, 4 * S, 1_000);
        assert_eq!(code_of(&unknown), Some("quiet_hours"));
        let (door, mut session, mut fake) = run_door(&[Grant::Speak, Grant::Hear], None);
        let mut door = door.with_quiet_runs(true);
        let unwired = door.handle(&mut session, say, &mut fake, 2 * S, at(12));
        assert_eq!(
            code_of(&unwired),
            Some("quiet_hours"),
            "no zone wired: unknown"
        );
        // A paired computer at 23:00, quiet hours off for computers: said.
        let computer = Computer::new(40);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Speak, Grant::Hear]);
        let mut door = door
            .with_quiet_hours(Quiet::new(Some(utc7.clone())))
            .with_quiet_runs(true);
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 2 * S, at(23)))["ok"],
            true
        );
        // A run's hello says the window it is held to, never "off".
        let held =
            Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None).with_quiet_runs(true);
        assert_eq!(
            held.run_quiet_window(),
            Some(lamp_local_time::QuietWindow::DEFAULT)
        );
        let not = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        assert_eq!(not.run_quiet_window(), None);
        // One window for the whole lamp (the first builder's condition on
        // #7625): every minute of the day, a run is held exactly when
        // lamp-skills and the told path count the lamp's quiet hours
        // (`lamp_local_time::quiet_hours`), whatever a computer's setting.
        let (door, mut session, mut fake) = run_door(&[Grant::Speak, Grant::Hear], None);
        let mut door = door
            .with_quiet_hours(
                Quiet::new(Some(utc7.clone()))
                    .with_window(Some(lamp_local_time::QuietWindow { from: 60, to: 120 })),
            )
            .with_quiet_runs(true);
        let local = lamp_local_time::LocalTime::Offset(7 * 60);
        for minute in 0..1_440u64 {
            let wall_s = MIDNIGHT_UTC + ((minute + 1_440 - 7 * 60) % 1_440) * 60;
            let skills_quiet =
                lamp_local_time::quiet_hours(local.minute_of_day(wall_s.saturating_mul(1_000)));
            let held =
                code_of(&door.handle(&mut session, sound, &mut fake, 10 * S + minute, wall_s))
                    == Some("quiet_hours");
            assert_eq!(held, skills_quiet, "minute {minute}");
        }
        // The switch off: a run at 23:00 says it, as before #7625.
        let (door, mut session, mut fake) = run_door(&[Grant::Speak, Grant::Hear], None);
        let mut door = door
            .with_quiet_hours(Quiet::new(Some(utc7)))
            .with_quiet_runs(false);
        assert_eq!(
            reply(&door.handle(&mut session, say, &mut fake, 2 * S, at(23)))["ok"],
            true
        );
    }

    /// The welcome and the hello both say the owner's language, read at each
    /// connection: English with no file, the file's code with one, and a
    /// change shows on the next connection with no restart.
    #[test]
    fn welcome_and_hello_say_the_owners_language_read_at_each_connection() {
        let computer = Computer::new(41);
        let (door, _, mut fake) = paired(&computer, &[Grant::Light]);
        let mut door = door;
        fn said(door: &mut Door, computer: &Computer, fake: &mut Fake, at: u64) -> (Value, Value) {
            let (mut session, welcome) = door.open();
            let hello = door.handle(&mut session, &computer.hello_frame(&welcome), fake, S, at);
            (
                welcome["lamp"]["language"].clone(),
                reply(&hello)["lamp"]["language"].clone(),
            )
        }
        assert_eq!(
            said(&mut door, &computer, &mut fake, 1),
            ("en".into(), "en".into()),
            "no file"
        );
        let file =
            std::env::temp_dir().join(format!("lampos-door-language-{}", std::process::id()));
        std::fs::write(&file, "vi\n").unwrap();
        let mut door = door.with_language_file(file.clone());
        assert_eq!(
            said(&mut door, &computer, &mut fake, 2),
            ("vi".into(), "vi".into()),
            "vi"
        );
        std::fs::write(&file, "ko\n").unwrap();
        assert_eq!(
            said(&mut door, &computer, &mut fake, 3),
            ("ko".into(), "ko".into()),
            "changed"
        );
        std::fs::write(&file, "klingon\n").unwrap();
        assert_eq!(
            said(&mut door, &computer, &mut fake, 4),
            ("en".into(), "en".into()),
            "unknown"
        );
        let _ = std::fs::remove_file(&file);
    }

    /// The build, when the unit handed it in, is said in the hello's `lamp`
    /// only, after the signature check, and never in the welcome that any
    /// connection gets first (Heron's P2 on #7528); with none the field is
    /// not there at all (never null, never a made-up value), and nothing
    /// else in `lamp` changes.
    #[test]
    fn only_the_hello_says_the_build_and_only_when_it_is_known() {
        let computer = Computer::new(42);
        let (door, _, mut fake) = paired(&computer, &[Grant::Light]);
        let mut door = door;
        fn said(door: &mut Door, computer: &Computer, fake: &mut Fake, at: u64) -> (Value, Value) {
            let (mut session, welcome) = door.open();
            let hello = door.handle(&mut session, &computer.hello_frame(&welcome), fake, S, at);
            (welcome["lamp"].clone(), reply(&hello)["lamp"].clone())
        }
        let (welcome, hello) = said(&mut door, &computer, &mut fake, 1);
        for lamp in [&welcome, &hello] {
            assert!(lamp.get("build").is_none(), "no build, no field: {lamp}");
            assert!(lamp["id"].is_string() && lamp["v"] == 1, "{lamp}");
        }
        let mut door = door.with_build(Some("143+ab12cd34ef56".to_owned()));
        let (welcome, hello) = said(&mut door, &computer, &mut fake, 2);
        assert!(
            welcome.get("build").is_none(),
            "never before the signature: {welcome}"
        );
        assert_eq!(hello["build"], "143+ab12cd34ef56");
        // A hello that fails its signature does not say it either.
        let (mut session, welcome) = door.open();
        let bad = json!({"id": 9, "op": "hello", "client": pairing::client_id(&computer.key()), "sig": crate::runs::hello_sig()}).to_string();
        let refused = door.handle(&mut session, &bad, &mut fake, S, 2);
        assert!(welcome["lamp"].get("build").is_none());
        assert!(
            !reply(&refused).to_string().contains("143+ab12cd34ef56"),
            "{refused:?}"
        );
        let mut door = door.with_build(None);
        let (welcome, hello) = said(&mut door, &computer, &mut fake, 3);
        assert!(welcome.get("build").is_none() && hello.get("build").is_none());
    }

    /// Hello's `hold_max_ms` keeps its meaning, a light's longest `for_ms`
    /// (and a renewal an older client sizes from it), so a client written
    /// before `lease_max_ms` still works; `lease_max_ms` is the longest one
    /// lease take or renewal.
    #[test]
    fn hello_says_a_lights_hold_and_a_leases_and_each_is_taken() {
        for rates_off in [true, false] {
            let computer = Computer::new(40);
            let (door, _, mut fake) = paired(&computer, &[Grant::Light]);
            let mut door = if rates_off {
                door.with_rates_off()
            } else {
                door
            };
            let (mut session, welcome) = door.open();
            let hello = door.handle(
                &mut session,
                &computer.hello_frame(&welcome),
                &mut fake,
                S,
                1,
            );
            let limits = reply(&hello)["limits"].clone();
            let hold = limits["hold_max_ms"].as_u64().unwrap();
            let lease = limits["lease_max_ms"].as_u64().unwrap();
            assert_eq!((hold, lease), (30_000, 600_000), "{rates_off}");
            // An old-style client: a light for `hold_max_ms`, a lease taken
            // and renewed for it.
            let light =
                format!(r#"{{"id":3,"op":"light","colour":"warm","level":3,"for_ms":{hold}}}"#);
            let outcome = door.handle(&mut session, &light, &mut fake, 2 * S, 1);
            assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
            let take = format!(r#"{{"id":4,"op":"lease.take","parts":["light"],"for_ms":{hold}}}"#);
            let taken = door.handle(&mut session, &take, &mut fake, 3 * S, 1);
            assert_eq!(reply(&taken)["ok"], true, "{taken:?}");
            let id = reply(&taken)["lease"].as_str().unwrap().to_owned();
            let renew = format!(r#"{{"id":5,"op":"lease.renew","lease":"{id}","for_ms":{hold}}}"#);
            let renewed = door.handle(&mut session, &renew, &mut fake, 4 * S, 1);
            assert_eq!(reply(&renewed)["ok"], true, "{renewed:?}");
            // A new client: the lease for `lease_max_ms`.
            let renew = format!(r#"{{"id":6,"op":"lease.renew","lease":"{id}","for_ms":{lease}}}"#);
            let renewed = door.handle(&mut session, &renew, &mut fake, 5 * S, 1);
            assert_eq!(reply(&renewed)["ok"], true, "{renewed:?}");
            let release = format!(r#"{{"id":7,"op":"lease.release","lease":"{id}"}}"#);
            assert_eq!(
                reply(&door.handle(&mut session, &release, &mut fake, 6 * S, 1))["ok"],
                true
            );
            let take =
                format!(r#"{{"id":8,"op":"lease.take","parts":["light"],"for_ms":{lease}}}"#);
            let taken = door.handle(&mut session, &take, &mut fake, 7 * S, 1);
            assert_eq!(reply(&taken)["ok"], true, "{taken:?}");
        }
    }

    /// `--rates off`: hello says so and holds only the refused actions' and
    /// the phrase changes' windows; each class is lifted at the door, the refused guard still
    /// closes a connection; the setting is read as the quiet hours' is.
    #[test]
    fn rates_off_lifts_the_doors_rates_but_not_the_refused_guard() {
        let computer = Computer::new(30);
        let (door, mut session, mut fake) =
            paired(&computer, &[Grant::Body, Grant::Light, Grant::Speak]);
        let mut door = door.with_rates_off();
        let (mut hello_session, welcome) = door.open();
        let hello = door.handle(
            &mut hello_session,
            &computer.hello_frame(&welcome),
            &mut fake,
            S,
            1,
        );
        let limits = &reply(&hello)["limits"];
        assert_eq!(limits["rates"], "off");
        assert_eq!(
            limits["sounds"],
            json!({
                "rate_hz": 24_000,
                "clip_max_ms": 30_000,
                "clip_max_bytes": 1_444_140,
                "part_max_chars": 49_152,
                "parts_max": 64,
                "clips_max": 64,
                "store_max_bytes": 20_000_000,
            })
        );
        // The ring's pixel count, for `light`'s `pixels`.
        assert_eq!(limits["ring"], json!({"pixels": 32}));
        assert!(
            limits["motion"].is_null() && limits["express"].is_null(),
            "{limits}"
        );
        assert_eq!(limits["refused"][0], json!({"most": 20, "within_ms": 1000}));
        assert_eq!(
            limits["phrases"][0],
            json!({"most": 6, "within_ms": 60_000})
        );
        // Motion, express, light and say at any pace.
        for n in 0..10 {
            for frame in [
                r#"{"id":3,"op":"gesture","name":"nod"}"#,
                r#"{"id":4,"op":"express","feeling":"glad"}"#,
                r#"{"id":5,"op":"light","colour":"warm","level":2,"for_ms":1000}"#,
                r#"{"id":6,"op":"say","text":"Hi."}"#,
            ] {
                let outcome = door.handle(&mut session, frame, &mut fake, 2 * S + n, 1);
                assert_eq!(reply(&outcome)["ok"], true, "{n} {frame}: {outcome:?}");
            }
        }
        // The refused actions' guard still closes the connection.
        fake.refuse_with = Some(Error::new(ErrorCode::Refused, "no"));
        let light = r#"{"id":7,"op":"light","colour":"warm","level":2,"for_ms":1000}"#;
        for n in 0..20 {
            assert!(
                !door
                    .handle(&mut session, light, &mut fake, 3 * S + n, 1)
                    .close,
                "{n}"
            );
        }
        assert!(
            door.handle(&mut session, light, &mut fake, 3 * S + 20, 1)
                .close
        );
        // Off unless `default` turns them back on (the person's decision, 30 Oct).
        assert_eq!(rates_off_of(None, None), Ok(true));
        assert_eq!(rates_off_of(None, Some("default")), Ok(false));
        assert_eq!(rates_off_of(Some("off"), None), Ok(true));
        assert_eq!(rates_off_of(None, Some("off")), Ok(true));
        assert_eq!(rates_off_of(Some("default"), Some("off")), Ok(false));
        assert!(
            rates_off_of(Some("none"), None)
                .unwrap_err()
                .starts_with("--rates ")
        );
        assert!(
            rates_off_of(None, Some(""))
                .unwrap_err()
                .starts_with("LAMP_CONTROL_RATES ")
        );
    }

    /// The setting at start: the flag, else the environment, else off; a
    /// bad value stops lamp-control.
    #[test]
    fn the_quiet_hours_setting_is_read_at_start_and_a_bad_one_refused() {
        use lamp_local_time::QuietWindow;
        assert_eq!(quiet_window_of(None, None), Ok(None));
        assert_eq!(quiet_window_of(None, Some("off")), Ok(None));
        assert_eq!(quiet_window_of(Some("off"), None), Ok(None));
        assert_eq!(
            quiet_window_of(Some("23:00-06:00"), Some("off")),
            Ok(Some(QuietWindow {
                from: 23 * 60,
                to: 6 * 60
            }))
        );
        assert!(
            quiet_window_of(Some("22-07"), None)
                .unwrap_err()
                .starts_with("--quiet-hours ")
        );
        assert!(
            quiet_window_of(None, Some(""))
                .unwrap_err()
                .starts_with("LAMP_CONTROL_QUIET ")
        );
        assert!(quiet_window_of(Some("08:00-08:00"), None).is_err());
    }

    #[test]
    fn a_microphone_stream_is_journaled_on_and_off_and_never_given_beyond_the_lamps_network() {
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Microphone]);
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let into = lines.clone();
        let mut door = door.with_journal(Journal::to(move |line| {
            into.lock().unwrap().push(line.to_owned())
        }));
        for (n, frame) in [
            r#"{"id":3,"op":"microphone.stream","on":true}"#,
            r#"{"id":4,"op":"microphone.stream","on":false}"#,
        ]
        .into_iter()
        .enumerate()
        {
            let near = door.handle(&mut session, frame, &mut fake, 2 * S + n as u64 * S, 1);
            assert_eq!(code_of(&near), None, "{near:?}");
        }
        let client = pairing::client_id(&computer.key());
        door.journal_event(&client, "microphone.ended", 4 * S);
        let lines = lines.lock().unwrap().clone();
        let who = format!("{client} (a name the door doesn't write)");
        assert!(
            lines[0].starts_with(&format!(
                "lamp-control: {who}: microphone.stream (on): ok, to the ears, by mic1/audio, "
            )),
            "{lines:?}"
        );
        assert!(
            lines[1].starts_with(&format!(
                "lamp-control: {who}: microphone.stream (off): ok, to the ears, by mic1/audio, "
            )),
            "{lines:?}"
        );
        assert_eq!(
            lines[2],
            format!("lamp-control: {who}: event microphone.ended sent")
        );
        session.set_remote();
        let far = door.handle(
            &mut session,
            r#"{"id":5,"op":"microphone.stream","on":true}"#,
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(code_of(&far), Some("refused"));
        assert_eq!(reply(&far)["error"]["why"], LOCAL_ONLY);
    }

    /// The Reviewer-lead's P3 on S2: `speaker.stream` is refused without the
    /// `speaker` grant (the camera's and microphone's grants do not stand in
    /// for it) and never reaches the part from a computer beyond the lamp's own
    /// network, whatever it was granted.
    #[test]
    fn the_speaker_stream_needs_its_grant_and_is_never_given_beyond_the_lamps_network() {
        let computer = Computer::new(1);
        let on = r#"{"id":3,"op":"speaker.stream","on":true}"#;
        let (mut door, mut session, mut fake) =
            paired(&computer, &[Grant::Speak, Grant::Camera, Grant::Microphone]);
        let refused = door.handle(&mut session, on, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&refused), Some("no_grant"), "{refused:?}");
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Speaker]);
        let near = door.handle(&mut session, on, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&near), None, "{near:?}");
        session.set_remote();
        let far = door.handle(
            &mut session,
            r#"{"id":4,"op":"speaker.stream","on":true,"sample_rate":24000}"#,
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(code_of(&far), Some("refused"));
        assert_eq!(reply(&far)["error"]["why"], LOCAL_ONLY);
    }

    #[test]
    fn a_computer_beyond_the_lamps_own_network_never_gets_the_camera_whatever_it_was_granted() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Light, Grant::Camera]);
        // On the lamp's own network the camera reaches the part.
        let near = door.handle(
            &mut session,
            r#"{"id":3,"op":"camera.snapshot"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&near), None, "{near:?}");
        session.set_remote();
        for frame in [
            r#"{"id":4,"op":"camera.snapshot"}"#,
            r#"{"id":5,"op":"camera.stream","on":true}"#,
        ] {
            let far = door.handle(&mut session, frame, &mut fake, 3 * S, 1);
            assert_eq!(code_of(&far), Some("refused"));
            assert_eq!(reply(&far)["error"]["why"], LOCAL_ONLY);
        }
        // Everything else it was granted still goes.
        let light = door.handle(
            &mut session,
            r#"{"id":6,"op":"light","colour":"warm","level":2,"for_ms":1000}"#,
            &mut fake,
            4 * S,
            1,
        );
        assert_eq!(code_of(&light), None, "{light:?}");
    }

    /// `get` `body` says where the body is and what it may do: only with
    /// the body grant.
    #[test]
    fn get_body_needs_the_body_grant() {
        let get = r#"{"id":3,"op":"get","state":["body"]}"#;
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Light]);
        let refused = door.handle(&mut session, get, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&refused), Some("no_grant"));
        assert_eq!(reply(&refused)["error"]["why"], "not granted: body");
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Body]);
        let answered = door.handle(&mut session, get, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&answered), None, "{answered:?}");
    }

    /// #8610, El's P2.2 on #8651: the volume is not speaking. `volume` alone
    /// sets it and never says a line; `speak` still sets it, as before
    /// `volume` was its own; neither one sets it for a computer granted
    /// only the light.
    #[test]
    fn volume_needs_its_own_grant_or_speak() {
        let volume = r#"{"id":3,"op":"volume","to":30}"#;
        let say = r#"{"id":4,"op":"say","text":"Hi."}"#;
        for (at, grants) in [
            &[Grant::Volume][..],
            &[Grant::Speak],
            &[Grant::Light, Grant::Volume],
        ]
        .into_iter()
        .enumerate()
        {
            let (mut door, mut session, mut fake) = paired(&Computer::new(60 + at as u8), grants);
            let set = door.handle(&mut session, volume, &mut fake, 2 * S, 1);
            assert_eq!(reply(&set)["ok"], true, "{grants:?}: {set:?}");
            assert_eq!(fake.did.len(), 1, "{grants:?}: {:?}", fake.did);
            assert!(
                fake.did[0].ends_with(" volume"),
                "{grants:?}: {:?}",
                fake.did
            );
            let said = door.handle(&mut session, say, &mut fake, 2 * S, 1);
            assert_eq!(
                code_of(&said) == Some("no_grant"),
                !grants.contains(&Grant::Speak),
                "{grants:?}: {said:?}"
            );
        }
        let (mut door, mut session, mut fake) = paired(&Computer::new(70), &[Grant::Light]);
        let refused = door.handle(&mut session, volume, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&refused), Some("no_grant"));
        assert_eq!(reply(&refused)["error"]["why"], "not granted: volume");
    }

    #[test]
    fn grants_leases_the_body_holder_and_rates_are_checked_before_the_part() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Body, Grant::Light]);
        let say = door.handle(
            &mut session,
            r#"{"id":3,"op":"say","text":"Hi."}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&say), Some("no_grant"));
        assert_eq!(reply(&say)["error"]["why"], "not granted: speak");
        let subscribe = door.handle(
            &mut session,
            r#"{"id":3,"op":"subscribe","events":["person.arrived"]}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&subscribe), Some("no_grant"));
        let play = door.handle(
            &mut session,
            r#"{"id":4,"op":"play","name":"wave"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&play), Some("no_lease"));
        let take = door.handle(
            &mut session,
            r#"{"id":5,"op":"lease.take","parts":["body"],"for_ms":30000}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&take)["lease"], "l_1");
        let play = door.handle(
            &mut session,
            r#"{"id":6,"op":"gesture","name":"wave"}"#,
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(reply(&play)["ok"], true);
        // Motion is one each second.
        let again = door.handle(
            &mut session,
            r#"{"id":7,"op":"gesture","name":"nod"}"#,
            &mut fake,
            3 * S + 500_000,
            1,
        );
        assert_eq!(code_of(&again), Some("rate"));
        assert_eq!(reply(&again)["error"]["retry_ms"], 500);
        assert_eq!(reply(&again)["error"]["why"], "motion: 1 each second");
        let joints = door.handle(
            &mut session,
            r#"{"id":8,"op":"joints","lease":"l_9","targets":{"pitch":3},"within_ms":200}"#,
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(code_of(&joints), Some("no_lease"));
        let joints = door.handle(
            &mut session,
            r#"{"id":8,"op":"joints","lease":"l_1","targets":{"pitch":3},"within_ms":200}"#,
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(reply(&joints)["ok"], true);
        // A conversation suspends it; a hand loses it, and says how.
        door.leases()
            .suspend(Some(Part::Body), LeaseWhy::Conversation, 6 * S);
        let joints = door.handle(
            &mut session,
            r#"{"id":9,"op":"joints","lease":"l_1","targets":{"pitch":3},"within_ms":200}"#,
            &mut fake,
            6 * S,
            1,
        );
        assert_eq!(code_of(&joints), Some("busy"));
        door.leases().lose(Some(Part::Body), LeaseWhy::Hand, 7 * S);
        let joints = door.handle(
            &mut session,
            r#"{"id":9,"op":"joints","lease":"l_1","targets":{"pitch":3},"within_ms":200}"#,
            &mut fake,
            7 * S,
            1,
        );
        assert_eq!(code_of(&joints), Some("lease_lost"));
        assert_eq!(reply(&joints)["error"]["why"], "hand");
        // The part's own refusal comes back as it said it.
        fake.refuse_with = Some(Error::new(
            ErrorCode::Refused,
            "centre of gravity 27 mm > 22 mm",
        ));
        let gesture = door.handle(
            &mut session,
            r#"{"id":10,"op":"gesture","name":"nod"}"#,
            &mut fake,
            20 * S,
            1,
        );
        assert_eq!(
            reply(&gesture)["error"],
            json!({"code": "refused", "why": "centre of gravity 27 mm > 22 mm"})
        );
    }

    #[test]
    fn no_body_move_while_another_computer_holds_the_body() {
        let one = Computer::new(1);
        let two = Computer::new(2);
        let (mut door, mut first, mut fake) = paired(&one, &[Grant::Body, Grant::Light]);
        let code = door.issue_code([Grant::Body, Grant::Light].into(), S);
        let (mut second, welcome) = door.open();
        door.handle(
            &mut second,
            &two.pair_frame(&code, &welcome),
            &mut fake,
            2 * S,
            1,
        );
        door.handle(&mut second, &two.hello_frame(&welcome), &mut fake, S, 1);
        door.handle(
            &mut first,
            r#"{"id":5,"op":"lease.take","parts":["body"],"for_ms":30000}"#,
            &mut fake,
            2 * S,
            1,
        );
        let taken = door.handle(
            &mut second,
            r#"{"id":5,"op":"lease.take","parts":["body"],"for_ms":30000}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&taken), Some("busy"));
        for frame in [
            r#"{"id":6,"op":"gesture","name":"nod"}"#,
            r#"{"id":6,"op":"express","feeling":"glad"}"#,
        ] {
            let outcome = door.handle(&mut second, frame, &mut fake, 3 * S, 1);
            assert_eq!(code_of(&outcome), Some("busy"), "{frame}");
        }
        // The light alone isn't the body.
        let light = door.handle(
            &mut second,
            r#"{"id":7,"op":"light","colour":"warm","level":2,"for_ms":1000}"#,
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(reply(&light)["ok"], true);
        // The holder's last connection closing lets the body go.
        door.closed(&first, 4 * S);
        let gesture = door.handle(
            &mut second,
            r#"{"id":8,"op":"gesture","name":"nod"}"#,
            &mut fake,
            4 * S,
            1,
        );
        assert_eq!(reply(&gesture)["ok"], true);
    }

    /// A computer that subscribes to `person.arrived` while someone is
    /// already there is told so once, as its reply goes: the arrival it
    /// missed was an edge before it joined, and it would otherwise wait for
    /// the person to leave and come back.
    #[test]
    fn a_subscriber_who_joins_while_someone_is_present_is_told_of_them_once() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Look]);
        fake.presence = Some(json!({"count": 2, "near": 0.4, "facing": true}));
        let subscribe =
            |door: &mut Door, session: &mut Session, fake: &mut Fake, id: u64, events: &str| {
                door.handle(
                    session,
                    &format!(r#"{{"id":{id},"op":"subscribe","events":{events}}}"#),
                    fake,
                    2 * S,
                    1,
                )
            };
        let told = subscribe(
            &mut door,
            &mut session,
            &mut fake,
            3,
            r#"["person.arrived"]"#,
        );
        assert_eq!(told.send.len(), 2, "{:?}", told.send);
        assert_eq!(told.send[0]["re"], 3, "the reply goes first");
        assert_eq!(told.send[1]["ev"], "person.arrived");
        assert_eq!(told.send[1]["count"], 2);
        assert_eq!(told.send[1]["near"], 0.4);
        assert!(told.send[1]["at"].is_string());
        // Again, with it already wanted: no second arrival.
        let again = subscribe(
            &mut door,
            &mut session,
            &mut fake,
            4,
            r#"["person.arrived"]"#,
        );
        assert_eq!(again.send.len(), 1, "{:?}", again.send);
        // Another event told of nobody present.
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Look]);
        fake.presence = Some(json!({"count": 2, "near": 0.4, "facing": true}));
        let left = subscribe(&mut door, &mut session, &mut fake, 3, r#"["person.left"]"#);
        assert_eq!(left.send.len(), 1, "{:?}", left.send);
        // Nobody there: nothing to tell.
        fake.presence = Some(json!({"count": 0, "near": 0.0, "facing": false}));
        let empty = subscribe(
            &mut door,
            &mut session,
            &mut fake,
            4,
            r#"["person.arrived"]"#,
        );
        assert_eq!(empty.send.len(), 1, "{:?}", empty.send);
    }

    #[test]
    fn get_subscribe_stop_and_a_revoke() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Look, Grant::Hear]);
        let id = pairing::client_id(&computer.key());
        let outcome = door.handle(&mut session, r#"{"id":3,"op":"subscribe","events":["person.arrived","phrase.heard"],"phrases":["lights please"]}"#, &mut fake, 2 * S, 1);
        assert_eq!(
            reply(&outcome)["events"],
            json!(["person.arrived", "phrase.heard"])
        );
        assert!(session.wants(EventKind::PersonArrived));
        assert_eq!(session.phrases(), ["lights please"]);
        door.handle(
            &mut session,
            r#"{"id":4,"op":"unsubscribe","events":["phrase.heard"]}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert!(session.phrases().is_empty());
        let outcome = door.handle(
            &mut session,
            r#"{"id":5,"op":"get","state":["presence","lamp"]}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(
            reply(&outcome)["state"],
            json!({"presence": {"kind": "presence"}, "lamp": {"kind": "lamp"}})
        );
        let outcome = door.handle(&mut session, r#"{"id":6,"op":"stop"}"#, &mut fake, 2 * S, 1);
        assert_eq!(reply(&outcome)["ok"], true);
        assert_eq!(fake.stopped, std::slice::from_ref(&id));
        let revoked = door.revoke(&id, 3 * S);
        assert!(revoked.was && revoked.saved.is_ok());
        let outcome = door.handle(
            &mut session,
            r#"{"id":7,"op":"get","state":["lamp"]}"#,
            &mut fake,
            3 * S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("unpaired"));
        assert!(outcome.close);
    }

    /// A computer's own clips at the door (docs/control.md, "Sounds"): the
    /// speak grant, uploaded, listed and removed as its own, refused on a
    /// lamp keeping none, and deleted with its revoke.
    #[test]
    fn clips_are_uploaded_listed_removed_and_deleted_with_a_revoke() {
        use base64::Engine as _;
        use sha2::Digest as _;
        let folder =
            std::env::temp_dir().join(format!("lamp-control-door-clips-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut clip = std::io::Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut clip,
            hound::WavSpec {
                channels: 1,
                sample_rate: 24_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..2_400 {
            writer.write_sample(1_000_i16).unwrap();
        }
        writer.finalize().unwrap();
        let clip = clip.into_inner();
        let sha256: String = sha2::Sha256::digest(&clip)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let upload = format!(
            r#"{{"id":2,"op":"sound.upload","name":"chime","sha256":"{sha256}","size":{},"part":0,"parts":1,"data":"{}"}}"#,
            clip.len(),
            base64::engine::general_purpose::STANDARD.encode(&clip)
        );

        // No speak grant: refused.
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Look]);
        let mut door = door.with_sound_folder(folder.clone());
        let outcome = door.handle(&mut session, &upload, &mut fake, 2 * S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"));

        // A lamp keeping none: refused with why.
        let computer = Computer::new(2);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Speak]);
        let outcome = door.handle(&mut session, &upload, &mut fake, 2 * S, 1);
        assert_eq!(reply(&outcome)["error"]["why"], SOUNDS_OFF);

        let computer = Computer::new(3);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Speak]);
        let id = pairing::client_id(&computer.key());
        let mut door = door.with_sound_folder(folder.clone());
        let outcome = door.handle(&mut session, &upload, &mut fake, 2 * S, 1);
        assert_eq!(
            reply(&outcome)["sound"],
            json!({"name": "chime", "bytes": clip.len(), "ms": 100})
        );
        assert!(folder.join(&id).join("chime.wav").is_file());
        let outcome = door.handle(
            &mut session,
            r#"{"id":3,"op":"sound.list"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(
            reply(&outcome)["sounds"],
            json!([{"name": "chime", "bytes": clip.len(), "ms": 100}])
        );
        let outcome = door.handle(
            &mut session,
            r#"{"id":4,"op":"sound.remove","name":"chime"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&outcome)["removed"], "chime");
        assert!(!folder.join(&id).join("chime.wav").exists());

        // Kept again, then the computer revoked: its clips go with it.
        door.handle(&mut session, &upload, &mut fake, 2 * S, 1);
        assert!(folder.join(&id).join("chime.wav").is_file());
        assert!(door.revoke(&id, 3 * S).was);
        assert!(!folder.join(&id).exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A computer's own notes at the door (docs/control.md, "Notes"): the
    /// notes grant, set, read, listed and deleted as its own, refused on a
    /// lamp keeping none, a bad key refused, and deleted with its revoke.
    #[test]
    fn notes_are_set_read_listed_deleted_and_deleted_with_a_revoke() {
        let folder =
            std::env::temp_dir().join(format!("lamp-control-door-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let set = r#"{"id":2,"op":"notes.set","key":"mood","value":{"calm":true}}"#;

        // No notes grant: refused, for each op.
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Speak]);
        let mut door = door.with_notes_folder(folder.clone());
        for frame in [
            set,
            r#"{"id":2,"op":"notes.get","key":"mood"}"#,
            r#"{"id":2,"op":"notes.delete","key":"mood"}"#,
            r#"{"id":2,"op":"notes.list"}"#,
        ] {
            let outcome = door.handle(&mut session, frame, &mut fake, 2 * S, 1);
            assert_eq!(code_of(&outcome), Some("no_grant"), "{frame}");
        }

        // A lamp keeping none: refused with why.
        let computer = Computer::new(2);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Notes]);
        let outcome = door.handle(&mut session, set, &mut fake, 2 * S, 1);
        assert_eq!(reply(&outcome)["error"]["why"], NOTES_OFF);

        let computer = Computer::new(3);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Notes]);
        let id = pairing::client_id(&computer.key());
        let mut door = door.with_notes_folder(folder.clone());
        // A write's answer comes when its disk write has run, off the door's
        // lock: run it here.
        let mut ask = |door: &mut Door, frame: &str| {
            let mut outcome = door.handle(&mut session, frame, &mut fake, 2 * S, 1);
            match outcome.later.take() {
                Some(later) => later.reply(),
                None => reply(&outcome).clone(),
            }
        };
        let kept = ask(&mut door, set);
        assert_eq!(kept["key"], "mood");
        assert_eq!(kept["bytes"], 13);
        assert!(folder.join(format!("{id}.json")).is_file());
        let read = ask(&mut door, r#"{"id":3,"op":"notes.get","key":"mood"}"#);
        assert_eq!(
            (read["found"].clone(), read["value"].clone()),
            (json!(true), json!({"calm": true}))
        );
        let missing = ask(&mut door, r#"{"id":3,"op":"notes.get","key":"nope"}"#);
        assert_eq!(missing["found"], false);
        assert!(missing.get("value").is_none(), "{missing}");
        ask(
            &mut door,
            r#"{"id":4,"op":"notes.set","key":"mode","value":1}"#,
        );
        let listed = ask(&mut door, r#"{"id":5,"op":"notes.list","prefix":"mo"}"#);
        assert_eq!(
            listed["keys"],
            json!([{"key": "mode", "bytes": 1}, {"key": "mood", "bytes": 13}])
        );
        let all = ask(&mut door, r#"{"id":5,"op":"notes.list"}"#);
        assert_eq!(all["count"], 2);
        assert_eq!(all["keys_max"], 256);
        // A bad key or a missing value is a bad request, nothing kept.
        for frame in [
            r#"{"id":6,"op":"notes.set","key":"a b","value":1}"#,
            r#"{"id":6,"op":"notes.set","key":"","value":1}"#,
            r#"{"id":6,"op":"notes.set","key":"k"}"#,
            r#"{"id":6,"op":"notes.get","key":"../x"}"#,
            r#"{"id":6,"op":"notes.list","prefix":"a/b"}"#,
        ] {
            assert_eq!(
                ask(&mut door, frame)["error"]["code"],
                "bad_request",
                "{frame}"
            );
        }
        let deleted = ask(&mut door, r#"{"id":7,"op":"notes.delete","key":"mode"}"#);
        assert_eq!(deleted["deleted"], true);
        let again = ask(&mut door, r#"{"id":7,"op":"notes.delete","key":"mode"}"#);
        assert_eq!(again["deleted"], false);

        // The computer revoked: its notes go with it.
        assert!(door.revoke(&id, 3 * S).was);
        assert!(!folder.join(format!("{id}.json")).exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// nine's P3 on banana/store: a write the notes refused still cost the
    /// disk a try, so it counts in the rate; the 31st write in a minute is
    /// `rate` whether or not the earlier ones took.
    #[test]
    fn a_refused_notes_write_still_counts_in_the_rate() {
        let folder = std::env::temp_dir().join(format!(
            "lamp-control-door-notes-rate-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Notes]);
        let mut door = door.with_notes_folder(folder.clone());
        let too_big = format!(
            r#"{{"id":2,"op":"notes.set","key":"k","value":"{}"}}"#,
            "x".repeat(16_400)
        );
        for n in 0..30 {
            let outcome = door.handle(&mut session, &too_big, &mut fake, 2 * S + n, 1);
            assert_eq!(code_of(&outcome), Some("bad_request"), "{n}");
        }
        let outcome = door.handle(&mut session, &too_big, &mut fake, 2 * S + 40, 1);
        assert_eq!(code_of(&outcome), Some("rate"));
        // A read has its own, untouched window.
        let outcome = door.handle(
            &mut session,
            r#"{"id":3,"op":"notes.get","key":"k"}"#,
            &mut fake,
            2 * S + 50,
            1,
        );
        assert_eq!(reply(&outcome)["found"], false);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// eighth's P3 on banana/store: a write refused as busy (the last one
    /// is still being kept) costs the disk nothing, so it is not in the rate.
    #[test]
    fn a_busy_notes_write_does_not_count_in_the_rate() {
        let folder = std::env::temp_dir().join(format!(
            "lamp-control-door-notes-busy-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let computer = Computer::new(1);
        let (door, mut session, mut fake) = paired(&computer, &[Grant::Notes]);
        let mut door = door.with_notes_folder(folder.clone());
        let mut first = door.handle(
            &mut session,
            r#"{"id":2,"op":"notes.set","key":"k","value":1}"#,
            &mut fake,
            2 * S,
            1,
        );
        let kept = first.later.take().expect("a write is kept later");
        for n in 0..40 {
            let outcome = door.handle(
                &mut session,
                r#"{"id":3,"op":"notes.set","key":"j","value":1}"#,
                &mut fake,
                2 * S + n,
                1,
            );
            assert_eq!(code_of(&outcome), Some("busy"), "{n}");
        }
        assert_eq!(kept.reply()["key"], "k");
        // Forty busy tries later this computer is not rate-limited.
        let mut next = door.handle(
            &mut session,
            r#"{"id":4,"op":"notes.set","key":"j","value":1}"#,
            &mut fake,
            2 * S + 100,
            1,
        );
        assert_eq!(next.later.take().expect("kept").reply()["key"], "j");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_wrong_proof_or_a_try_too_soon_closes_and_a_second_hello_is_refused() {
        let computer = Computer::new(1);
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let code = door.issue_code([Grant::Body].into(), 0);
        let (mut session, welcome) = door.open();
        let outcome = door.handle(
            &mut session,
            &computer.pair_frame("00000000", &welcome),
            &mut fake,
            S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("unpaired"));
        assert!(outcome.close, "a wrong proof closes");
        let (mut again, welcome) = door.open();
        let outcome = door.handle(
            &mut again,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            S + 1,
            1,
        );
        assert_eq!(code_of(&outcome), Some("rate"));
        assert!(outcome.close);
        // A proof made for another lamp's certificate, through a host in the
        // middle, never pairs here.
        let (mut middle, welcome) = door.open();
        let nonce = Computer::nonce_of(&welcome);
        let proof = pairing::pair_proof(&code, &[1; 32], &computer.key(), &nonce);
        let frame = json!({"id": 1, "op": "pair", "name": "x", "key": STANDARD.encode(computer.key()), "proof": STANDARD.encode(proof)}).to_string();
        assert!(door.handle(&mut middle, &frame, &mut fake, 3 * S, 1).close);
        // The owner's code still stands for the real computer.
        let (mut real, welcome) = door.open();
        let outcome = door.handle(
            &mut real,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        let outcome = door.handle(
            &mut real,
            &computer.hello_frame(&welcome),
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true);
        let outcome = door.handle(
            &mut real,
            &computer.hello_frame(&welcome),
            &mut fake,
            5 * S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("bad_request"));
        // Its one connection closing ends its count: no lease left behind.
        door.handle(
            &mut real,
            r#"{"id":3,"op":"lease.take","parts":["body"],"for_ms":30000}"#,
            &mut fake,
            6 * S,
            1,
        );
        door.closed(&real, 7 * S);
        assert_eq!(door.leases().holder(Part::Body, 7 * S), None);
    }

    #[test]
    fn a_revoke_takes_effect_at_once_and_waits_for_the_file_when_its_save_fails() {
        let directory =
            std::env::temp_dir().join(format!("lamp-control-revoke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("clients.json");
        let computer = Computer::new(1);
        let mut door = Door::new(
            "lamp-75c9",
            "Lamp",
            PIN,
            Clients::default(),
            Some(path.clone()),
        );
        let mut fake = Fake::default();
        let code = door.issue_code([Grant::Body].into(), 0);
        let (mut session, welcome) = door.open();
        let outcome = door.handle(
            &mut session,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            S,
            1,
        );
        let id = reply(&outcome)["client"].as_str().unwrap().to_owned();
        door.handle(
            &mut session,
            &computer.hello_frame(&welcome),
            &mut fake,
            S,
            1,
        );
        door.handle(
            &mut session,
            r#"{"id":3,"op":"lease.take","parts":["body"],"for_ms":30000}"#,
            &mut fake,
            S,
            1,
        );
        // The save is blocked: the revoke still takes effect at once (the
        // Reviewer-lead's P2 on #3780): its lease ends, told, and its next
        // frame is refused. Only the file is behind, and the revoke waits.
        std::fs::create_dir_all(directory.join("clients.json.new")).unwrap();
        let revoked = door.revoke(&id, 2 * S);
        assert!(revoked.was);
        assert!(revoked.saved.is_err());
        assert_eq!(revoked.changes.len(), 1);
        assert!(door.clients().get(&id).is_none());
        assert!(door.unsaved_revokes().contains(&id));
        let outcome = door.handle(
            &mut session,
            r#"{"id":4,"op":"get","state":["lamp"]}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(code_of(&outcome), Some("unpaired"));
        assert!(outcome.close);
        assert!(
            Clients::load(&path).unwrap().get(&id).is_some(),
            "the file is behind"
        );
        // Unblocked, a retry writes it out, and a restart keeps it gone.
        std::fs::remove_dir_all(directory.join("clients.json.new")).unwrap();
        let retried = door.revoke(&id, 3 * S);
        assert!(retried.was && retried.saved.is_ok());
        assert!(door.unsaved_revokes().is_empty());
        assert!(Clients::load(&path).unwrap().get(&id).is_none());
        // Any later save writes a waiting revoke out too: another
        // computer's pairing.
        let code = door.issue_code([Grant::Body].into(), 6 * S);
        let (mut again, welcome) = door.open();
        door.handle(
            &mut again,
            &computer.pair_frame(&code, &welcome),
            &mut fake,
            6 * S,
            1,
        );
        let id = door.clients().clients[0].id.clone();
        std::fs::create_dir_all(directory.join("clients.json.new")).unwrap();
        assert!(door.revoke(&id, 7 * S).saved.is_err());
        std::fs::remove_dir_all(directory.join("clients.json.new")).unwrap();
        let other = Computer::new(2);
        let code = door.issue_code([Grant::Body].into(), 8 * S);
        let (mut theirs, welcome) = door.open();
        let outcome = door.handle(
            &mut theirs,
            &other.pair_frame(&code, &welcome),
            &mut fake,
            8 * S,
            1,
        );
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        assert!(door.unsaved_revokes().is_empty());
        let kept = Clients::load(&path).unwrap();
        assert!(kept.get(&id).is_none());
        assert!(kept.get(&pairing::client_id(&other.key())).is_some());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_bad_frame_is_answered_with_its_id_when_read() {
        let computer = Computer::new(1);
        let (mut door, mut session, mut fake) = paired(&computer, &[Grant::Body]);
        let outcome = door.handle(&mut session, "not json", &mut fake, 2 * S, 1);
        assert_eq!(reply(&outcome)["re"], Value::Null);
        assert_eq!(code_of(&outcome), Some("bad_request"));
        let outcome = door.handle(
            &mut session,
            r#"{"id":4,"op":"gesture","name":"Idle"}"#,
            &mut fake,
            2 * S,
            1,
        );
        assert_eq!(reply(&outcome)["re"], 4);
        assert!(fake.did.is_empty());
    }

    // --- An installed app's socket (#7415 3b) ---

    fn app_peer(grants: &[Grant]) -> crate::app_socket::AppPeer {
        crate::app_socket::AppPeer {
            name: "demo".to_owned(),
            title: "Demo".to_owned(),
            version: "1.2.3".to_owned(),
            client: crate::app_socket::app_client("demo"),
            grants: grants.iter().copied().collect(),
            remember: false,
            net: false,
            doctor: Default::default(),
        }
    }

    /// The ROS-style session on the app socket (docs/ros-door.md): the same
    /// op after the app's hello, its grants the manifest's. Before hello
    /// `no_hello`; a manifest without `bus` `no_grant`; with `bus` and the
    /// layer on, ok and handed over, `bus` among the grants it says; with the
    /// layer off, `off`.
    #[test]
    fn an_app_takes_ros_only_with_bus_in_its_manifest_after_hello_and_with_the_layer_on() {
        let hello =
            json!({"id": 1, "op": "hello", "client": "c_0", "sig": crate::runs::hello_sig()})
                .to_string();
        let ros = r#"{"id":2,"op":"ros"}"#;
        let run = |ros_on: bool, grants: &[Grant], say_hello: bool| {
            let mut door =
                Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None).with_ros(ros_on);
            let (mut session, _) = door.open_app(app_peer(grants));
            if say_hello {
                let said = door.handle(&mut session, &hello, &mut Fake::default(), S, 2);
                assert_eq!(reply(&said)["ok"], true);
            }
            door.handle(&mut session, ros, &mut Fake::default(), 2 * S, 2)
        };
        let early = run(true, &[Grant::Bus], false);
        assert_eq!(code_of(&early), Some("no_hello"), "{early:?}");
        let without = run(true, &[Grant::Light], true);
        assert_eq!(code_of(&without), Some("no_grant"), "{without:?}");
        let off = run(false, &[Grant::Bus], true);
        assert_eq!(code_of(&off), Some("off"), "{off:?}");
        let taken = run(true, &[Grant::Bus, Grant::Look], true);
        assert_eq!(reply(&taken)["ok"], true, "{taken:?}");
        assert!(taken.ros);
        assert_eq!(reply(&taken)["ros"]["grants"], json!(["bus", "look"]));
    }

    /// `remember` is an app's own grant: said in hello beside the door's,
    /// never one the door's ops read.
    #[test]
    fn an_apps_hello_says_its_remember_grant() {
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let mut peer = app_peer(&[Grant::Speak, Grant::Light]);
        peer.remember = true;
        let (mut session, _) = door.open_app(peer);
        let hello =
            json!({"id": 1, "op": "hello", "client": "c_0", "sig": crate::runs::hello_sig()})
                .to_string();
        let outcome = door.handle(&mut session, &hello, &mut fake, S, 2);
        assert_eq!(
            reply(&outcome)["grants"],
            json!(["light", "speak", "remember"])
        );
        assert!(session.app_peer().is_some_and(|app| app.remember));
    }

    /// #8406: hello tells an app it may answer the model's calls only with
    /// `LAMP_APP_TOOLS` on, as `"tools": true`, never a list.
    #[test]
    fn an_apps_hello_says_tools_only_with_app_tools_on() {
        let hello_tools = |on: bool| {
            crate::app_calls::set_on_for_test(Some(on));
            let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
            let mut fake = Fake::default();
            let (mut session, _) = door.open_app(app_peer(&[Grant::Speak]));
            let hello =
                json!({"id": 1, "op": "hello", "client": "c_0", "sig": crate::runs::hello_sig()})
                    .to_string();
            let outcome = door.handle(&mut session, &hello, &mut fake, S, 2);
            let said = reply(&outcome).clone();
            crate::app_calls::set_on_for_test(None);
            assert_eq!(said["ok"], true, "{said}");
            said.get("tools").cloned()
        };
        assert_eq!(hello_tools(false), None);
        assert_eq!(hello_tools(true), Some(json!(true)));
    }

    #[test]
    fn an_app_says_hello_with_its_manifests_grants_and_is_told_its_name_and_version() {
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        let mut fake = Fake::default();
        let (mut session, _) = door.open_app(app_peer(&[Grant::Light]));
        // No pairing here, and no hello yet.
        let pair =
            json!({"id": 1, "op": "pair", "name": "x", "key": "k", "proof": "p"}).to_string();
        assert_eq!(
            code_of(&door.handle(&mut session, &pair, &mut fake, S, 1)),
            Some("bad_request")
        );
        let early = json!({"id": 2, "op": "gesture", "name": "nod"}).to_string();
        assert_eq!(
            code_of(&door.handle(&mut session, &early, &mut fake, S, 1)),
            Some("no_hello")
        );
        // A token is no part of it; a client that is not plain is refused.
        let token =
            json!({"id": 3, "op": "hello", "client": "c_1", "sig": crate::runs::hello_sig(), "token": "T"})
            .to_string();
        assert_eq!(
            code_of(&door.handle(&mut session, &token, &mut fake, S, 1)),
            Some("bad_request")
        );
        let hello =
            json!({"id": 4, "op": "hello", "client": "c_0", "sig": crate::runs::hello_sig()})
                .to_string();
        let outcome = door.handle(&mut session, &hello, &mut fake, S, 2);
        let said = reply(&outcome);
        assert_eq!(said["ok"], true, "{outcome:?}");
        assert_eq!(said["app"], "demo");
        assert_eq!(said["version"], "1.2.3");
        // Its client is the door's for the app, never the c_0 it said.
        assert_eq!(said["client"], crate::app_socket::app_client("demo"));
        assert_eq!(said["grants"], json!(["light"]));
        // A grant the manifest did not have is refused as the door refuses it.
        let gesture = json!({"id": 5, "op": "gesture", "name": "nod"}).to_string();
        assert_eq!(
            code_of(&door.handle(&mut session, &gesture, &mut fake, S, 3)),
            Some("no_grant")
        );
        // The record lives while a connection does.
        assert!(
            door.clients()
                .get(&crate::app_socket::app_client("demo"))
                .is_some()
        );
        door.closed(&session, 4);
        assert!(
            door.clients()
                .get(&crate::app_socket::app_client("demo"))
                .is_none()
        );
    }

    // --- A skill run's linked services (#6432) ---

    fn service(code: &str, access: protocol::Access) -> Grant {
        Grant::Service(protocol::ServiceGrant::of(code, access).unwrap())
    }

    /// A door (its services sent to `services`, or off) with run `r1` of
    /// skill `mail-count` holding `grants`, said hello on the run socket.
    fn run_door(grants: &[Grant], services: Option<PathBuf>) -> (Door, Session, Fake) {
        let mut door = Door::new("lamp-75c9", "Lamp", PIN, Clients::default(), None);
        if let Some(socket) = services {
            door = door.with_skill_services(socket);
        }
        let token = "T".repeat(43);
        door.mint_run(
            &token,
            "r1",
            "mail-count",
            grants.iter().copied().collect(),
            None,
            0,
        )
        .unwrap();
        let mut fake = Fake::default();
        let (mut session, _) = door.open_run();
        let hello = json!({"id": 1, "op": "hello", "client": crate::runs::HELLO_CLIENT,
            "sig": crate::runs::hello_sig(), "token": token})
        .to_string();
        let outcome = door.handle(&mut session, &hello, &mut fake, S, 1);
        assert_eq!(reply(&outcome)["ok"], true, "{outcome:?}");
        (door, session, fake)
    }

    fn read_frame(service: &str) -> String {
        json!({"id": 3, "op": "service.read", "service": service,
            "args": {"what": "search", "query": "is:unread"}})
        .to_string()
    }

    fn write_frame(service: &str) -> String {
        json!({"id": 4, "op": "service.write", "service": service,
            "args": {"action": "send", "to": ["ann@example.com"], "text": "hi"}})
        .to_string()
    }

    #[test]
    fn with_the_switch_off_a_runs_service_call_is_off_and_nothing_is_sent() {
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Read)], None);
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("off"), "{outcome:?}");
        assert_eq!(
            reply(&outcome)["error"]["why"],
            crate::services::OFF,
            "{outcome:?}"
        );
        assert!(outcome.later.is_none() && fake.did.is_empty());
    }

    #[test]
    fn a_run_without_the_services_grant_is_refused() {
        let socket = PathBuf::from("/nonexistent/call.sock");
        let (mut door, mut session, mut fake) = run_door(&[Grant::Light], Some(socket.clone()));
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
        assert_eq!(
            reply(&outcome)["error"]["why"],
            not_granted(&["gmail-read".to_owned()])
        );
        // Another service's grant is not this one's.
        let (mut door, mut session, mut fake) = run_door(
            &[service("google_calendar", protocol::Access::Read)],
            Some(socket),
        );
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
        assert!(outcome.later.is_none());
    }

    #[test]
    fn a_read_grant_is_no_write_and_a_write_grant_no_read() {
        let socket = PathBuf::from("/nonexistent/call.sock");
        let (mut door, mut session, mut fake) = run_door(
            &[service("gmail", protocol::Access::Read)],
            Some(socket.clone()),
        );
        let outcome = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
        assert_eq!(
            reply(&outcome)["error"]["why"],
            not_granted(&["gmail-write".to_owned()])
        );
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], Some(socket));
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
        // A write that tries to send is no request at all.
        let send = json!({"id": 5, "op": "service.write", "service": "gmail",
            "args": {"action": "send", "send_id": "s1", "said": "send"}})
        .to_string();
        let outcome = door.handle(&mut session, &send, &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("bad_request"), "{outcome:?}");
        assert_eq!(reply(&outcome)["error"]["why"], protocol::RUN_PREPARES_ONLY);
        assert!(outcome.later.is_none());
    }

    #[test]
    fn a_paired_computer_never_holds_a_services_grant() {
        let computer = Computer::new(61);
        let (mut door, mut session, mut fake) = paired(
            &computer,
            &[Grant::Light, service("gmail", protocol::Access::Read)],
        );
        door = door.with_skill_services(PathBuf::from("/nonexistent/call.sock"));
        let id = pairing::client_id(&computer.key());
        assert_eq!(
            door.clients().get(&id).unwrap().grants,
            [Grant::Light].into()
        );
        let set = door
            .set_grants(&id, [service("gmail", protocol::Access::Write)].into())
            .unwrap();
        assert!(set.grants.is_empty(), "{set:?}");
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&outcome), Some("no_grant"), "{outcome:?}");
    }

    #[test]
    fn a_granted_read_goes_to_lamp_services_off_the_lock_with_the_runs_skill() {
        use std::io::{BufRead as _, Write as _};
        let dir =
            std::env::temp_dir().join(format!("lamp-control-run-read-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket = dir.join("call.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap();
            writeln!(stream, r#"{{"ok":true,"result":{{"items":[],"count":0}}}}"#).unwrap();
            line
        });
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Read)], Some(socket));
        // `gmail-app` is granted as `gmail`.
        let outcome = door.handle(&mut session, &read_frame("gmail-app"), &mut fake, S, 1);
        assert!(outcome.send.is_empty(), "{outcome:?}");
        let later = outcome.later.expect("answered off the lock");
        assert_eq!(later.op, "service.read");
        let answered = later.reply();
        assert_eq!(
            answered,
            json!({"re": 3, "ok": true, "result": {"items": [], "count": 0}})
        );
        let asked: Value = serde_json::from_str(&served.join().unwrap()).unwrap();
        assert_eq!(
            asked,
            json!({"op": "call", "name": "service_read", "skill": "mail-count", "run": "r1",
                "args": {"what": "search", "query": "is:unread", "service": "gmail-app"}})
        );
        // Once the run ends, its connection holds nothing.
        door.end_run("r1", None);
        let outcome = door.handle(&mut session, &read_frame("gmail"), &mut fake, S, 1);
        assert!(outcome.later.is_none(), "{outcome:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// LAMP_SKILL_WRITE_AGENT: a run minted for a skill's fixed write names
    /// its run beside its write, so lamp-services holds it to the owner's
    /// kept yes, once; any other run's write goes as before.
    #[test]
    fn a_fixed_writes_run_names_its_run_to_lamp_services() {
        use std::io::{BufRead as _, Write as _};
        let dir =
            std::env::temp_dir().join(format!("lamp-control-run-fixed-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket = dir.join("call.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, r#"{{"ok":true,"result":{{"sent":true}}}}"#).unwrap();
                lines.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            lines
        });
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], Some(socket));
        let outcome = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        outcome.later.expect("answered off the lock").reply();
        door.mark_fixed_write("r1", &arrival_write());
        let outcome = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        outcome.later.expect("answered off the lock").reply();
        let lines = served.join().unwrap();
        assert!(lines[0].get("fixed_write_run").is_none(), "{}", lines[0]);
        assert_eq!(lines[1]["fixed_write_run"], "r1", "{}", lines[1]);
        assert_eq!(lines[1]["args"], lines[0]["args"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8475 (the first builder's P1 on #8550): a run minted for the
    /// owner's named ask names its own run to lamp-services as
    /// `asked_aloud_run` beside its write; any other run's line carries no
    /// mark, even when the run's script puts one in its own args, where it
    /// stays as the args' and never the line's. Fails on the old
    /// `handle`, whose line was `Services::line` alone, with no mark for
    /// any run.
    #[test]
    fn only_a_run_minted_for_the_named_ask_is_marked_to_lamp_services() {
        use std::io::{BufRead as _, Write as _};
        let dir =
            std::env::temp_dir().join(format!("lamp-control-run-asked-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket = dir.join("call.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, r#"{{"ok":true,"result":{{"sent":true}}}}"#).unwrap();
                lines.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            lines
        });
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], Some(socket));
        // The run's script names a mark of its own: the args', never the line's.
        let forged = json!({"id": 4, "op": "service.write", "service": "gmail",
            "args": {"action": "send", "to": ["ann@example.com"], "text": "hi",
                lamp_services::task_no_yes::ASKED_ALOUD_RUN: "r1"}})
        .to_string();
        let outcome = door.handle(&mut session, &forged, &mut fake, S, 1);
        outcome.later.expect("answered off the lock").reply();
        door.mark_asked_aloud("r1");
        let outcome = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        outcome.later.expect("answered off the lock").reply();
        let lines = served.join().unwrap();
        let mark = lamp_services::task_no_yes::ASKED_ALOUD_RUN;
        assert!(lines[0].get(mark).is_none(), "{}", lines[0]);
        assert_eq!(lines[1][mark], "r1", "{}", lines[1]);
        assert_eq!(lines[1]["run"], "r1", "{}", lines[1]);
        assert!(lines[1]["args"].get(mark).is_none(), "{}", lines[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A skill's fixed write as lamp-control holds it for its run.
    fn arrival_write() -> crate::runs::FixedWrite {
        crate::runs::FixedWrite::of(&json!({"service": "gmail-app", "action": "send_mail",
            "to": ["boss@work.test"], "subject": "In", "text": "I'm at my desk."}))
        .unwrap()
    }

    /// The Reviewer-lead's P2 on #6824 and #6879: a fixed write's run is
    /// never told its write in words. Its `service_write` names the service
    /// alone (or its action too) and is given the skill's write, held from
    /// the mint, beside its run's id: lamp-services sends that only as the
    /// owner's kept yes has it, once a run. A write naming any content of
    /// its own goes as asked, so lamp-services still refuses a changed one;
    /// another run's contentless write is given nothing.
    #[test]
    fn a_fixed_writes_contentless_call_is_given_the_skills_write() {
        use std::io::{BufRead as _, Write as _};
        let dir =
            std::env::temp_dir().join(format!("lamp-control-run-given-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket = dir.join("call.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, r#"{{"ok":true,"result":{{"sent":true}}}}"#).unwrap();
                lines.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            lines
        });
        let frame = |service: &str, args: Value| {
            json!({"id": 4, "op": "service.write", "service": service, "args": args}).to_string()
        };
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], Some(socket));
        // Another run's: nothing is given.
        let outcome = door.handle(&mut session, &frame("gmail", json!({})), &mut fake, S, 1);
        outcome.later.expect("answered off the lock").reply();
        door.mark_fixed_write("r1", &arrival_write());
        let mut changed = arrival_write().args();
        changed.insert("text".into(), json!("I'm at my desk, call me."));
        let mut extra = serde_json::Map::new();
        extra.insert("action".into(), json!("send_mail"));
        extra.insert("bcc".into(), json!(["eve@else.test"]));
        for args in [
            json!({}),
            json!({"action": "send_mail"}),
            Value::Object(changed.clone()),
            Value::Object(extra.clone()),
        ] {
            let outcome = door.handle(&mut session, &frame("gmail", args), &mut fake, S, 1);
            outcome.later.expect("answered off the lock").reply();
        }
        let lines = served.join().unwrap();
        assert_eq!(
            lines[0]["args"],
            json!({"service": "gmail"}),
            "{}",
            lines[0]
        );
        assert!(lines[0].get("fixed_write_run").is_none(), "{}", lines[0]);
        let given = json!({"op": "call", "name": "service_write", "skill": "mail-count",
            "fixed_write_run": "r1", "run": "r1",
            "args": {"service": "gmail-app", "action": "send_mail", "to": ["boss@work.test"],
                     "subject": "In", "text": "I'm at my desk."}});
        assert_eq!(lines[1], given);
        assert_eq!(lines[2], given);
        changed.insert("service".into(), json!("gmail"));
        assert_eq!(lines[3]["args"], Value::Object(changed), "{}", lines[3]);
        assert_eq!(lines[3]["fixed_write_run"], "r1");
        extra.insert("service".into(), json!("gmail"));
        assert_eq!(lines[4]["args"], Value::Object(extra), "{}", lines[4]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8180 (the dev's ruling): a make's tried run's ops are done live
    /// within its grants, as its real run's: it plays a sound, moves,
    /// lights, and captures from the camera, the microphone and the
    /// speaker stream; none is stubbed or refused for being a try. Its
    /// `say` alone is answered at once
    /// (`a_tried_runs_say_alone_is_answered_at_once_not_sent_to_the_voice`).
    #[test]
    fn a_tried_runs_ops_are_live_within_its_grants() {
        let grants = [
            Grant::Speak,
            Grant::Body,
            Grant::Light,
            Grant::Camera,
            Grant::Microphone,
            Grant::Speaker,
        ];
        let frames = [
            json!({"op": "sound", "name": "hum"}),
            json!({"op": "gesture", "name": "nod"}),
            json!({"op": "light", "colour": "warm", "level": 2, "for_ms": 1000}),
            json!({"op": "camera.snapshot"}),
            json!({"op": "microphone.stream", "on": true}),
            json!({"op": "speaker.stream", "on": true}),
        ];
        for frame in frames {
            let (mut door, mut session, mut fake) = run_door(&grants, None);
            door.mark_tried("r1");
            let mut sent = frame.clone();
            sent["id"] = json!(7);
            let outcome = door.handle(&mut session, &sent.to_string(), &mut fake, S, 1);
            let answered = reply(&outcome);
            assert_eq!(answered["ok"], true, "{frame} {answered}");
            assert!(!answered.to_string().contains("\"tried\""), "{answered}");
            let op = frame["op"].as_str().unwrap();
            assert!(
                fake.did.iter().any(|did| did.ends_with(&format!(" {op}"))),
                "{frame}: done by the lamp's parts {:?}",
                fake.did
            );
        }
    }

    /// #8180: a make's tried run's `say` (exact or rephrased) is answered
    /// at once by `Parts::say_tried`, never sent to the voice, whose turn
    /// waits on the make that runs the try; an untried run's goes to the
    /// voice, as before.
    #[test]
    fn a_tried_runs_say_alone_is_answered_at_once_not_sent_to_the_voice() {
        let says = [
            json!({"id": 7, "op": "say", "text": "Low tide at six."}),
            json!({"id": 7, "op": "say", "text": "Low tide at six.", "rephrase": true}),
        ];
        for say in says {
            for tried in [true, false] {
                let (mut door, mut session, mut fake) = run_door(&[Grant::Speak], None);
                if tried {
                    door.mark_tried("r1");
                }
                let outcome = door.handle(&mut session, &say.to_string(), &mut fake, S, 1);
                assert_eq!(reply(&outcome)["ok"], true, "{say} {outcome:?}");
                let client = crate::runs::run_client("r1");
                let expected = if tried {
                    format!("{client} say_tried Low tide at six.")
                } else {
                    format!("{client} say")
                };
                assert_eq!(fake.did, [expected], "tried {tried}: {say}");
            }
        }
    }

    /// #8180: a make's tried run's `service.write` goes on to
    /// lamp-services live, as its real run's, and with linked services off
    /// it is off, as any run's: no stub answers it.
    #[test]
    fn a_tried_runs_write_is_sent_live_as_a_runs() {
        use std::io::{BufRead as _, Write as _};
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], None);
        door.mark_tried("r1");
        let off = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        assert_eq!(code_of(&off), Some("off"), "{off:?}");
        let dir =
            std::env::temp_dir().join(format!("lamp-control-run-tried-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket = dir.join("call.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap();
            writeln!(stream, r#"{{"ok":true,"result":{{"sent":true}}}}"#).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        });
        let (mut door, mut session, mut fake) =
            run_door(&[service("gmail", protocol::Access::Write)], Some(socket));
        door.mark_tried("r1");
        let outcome = door.handle(&mut session, &write_frame("gmail"), &mut fake, S, 1);
        let answered = outcome.later.expect("sent on to lamp-services").reply();
        assert!(!answered.to_string().contains("\"tried\""), "{answered}");
        let line = served.join().unwrap();
        assert_eq!(line["name"], "service_write", "{line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8180: a make's tried run's notes are real notes: what it keeps
    /// stays on the lamp after its end, as an untried run's.
    #[test]
    fn a_tried_runs_notes_are_kept_after_its_end() {
        let folder =
            std::env::temp_dir().join(format!("lamp-control-tried-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for tried in [true, false] {
            let (door, _session, _fake) = run_door(&[Grant::Notes], None);
            let mut door = door.with_notes_folder(folder.clone());
            let client = door
                .runs
                .of(&"T".repeat(43), 1)
                .expect("a live run")
                .client
                .clone();
            let notes = door.notes().expect("notes");
            let kept = notes
                .set(&client, "k", &json!(1))
                .and_then(|step| step.wait());
            assert!(kept.is_ok(), "{kept:?}");
            let file = crate::notes::Notes::path(&folder, &client).unwrap();
            if tried {
                door.mark_tried("r1");
            }
            assert!(door.end_run("r1", None).is_some());
            assert!(file.exists(), "tried {tried}: {}", file.display());
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
}
