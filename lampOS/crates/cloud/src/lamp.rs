//! The lamp the answers read from, through the parts that own each thing:
//! the volume through `lamp-actions`' socket (its only writer), the
//! microphones and health from the bus, the person's light asked of the
//! ring on the bus as anyone asks it, the build from `lamp-update`'s
//! state and status, the network and the host from `/proc` and `/sys`. Nothing here
//! needs root.
use crate::answer::{Lamp, Mic, PREVIEW_HOLDS, Volume};
use lamp_bus::{Bus, Publisher, Subscriber};
use lamp_msgs::{ChatIn, ChatOut, Claim, Light, LightRequest, MessageOut, Priority};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, UdpSocket};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long `lamp-actions` has to answer: its own callers get a second.
const ACTIONS_WAIT: Duration = Duration::from_secs(2);
/// The name `lamp-cloud` asks for the light under (`light/command`'s
/// publishers, a preview's `claim.source`).
pub const SOURCE: &str = "cloud";
/// A preview's priority: over a skill's glow, under the person's own light,
/// so "make your light blue" said at the lamp ends a preview at once and it
/// stays given way while the drag goes on (the reviewer on #1464; the ring
/// gives way every request below `person` to the person's light).
pub const PREVIEW_PRIORITY: Priority = Priority::Conversation;
/// How long the ring has to show the light asked for: it looks every
/// 50 ms (`ring_light`), and the runtime that waits also drives the
/// broker's keepalive.
pub const SHOWN_WITHIN: Duration = Duration::from_secs(1);
const NO_RING: &str = "the lamp's light is not running";

/// Kept while `lamp-setup recover` runs with its switch on (#3020): the
/// same path as `lamp_setup::recover::ON_FILE`, which a test holds equal.
pub const RECOVERY_ON: &str = "/run/lampos-setup-recover/on";

/// Where each part is read.
#[derive(Clone, Debug)]
pub struct Places {
    /// `lamp-actions`' socket (`/run/lampos-actions/call.sock`).
    pub actions: PathBuf,
    /// `/proc`, `/sys` and `/etc`, as the host has them; a test's own.
    pub proc: PathBuf,
    pub sys: PathBuf,
    pub etc: PathBuf,
    /// `/run`, as the host has it; a test's own.
    pub run: PathBuf,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            actions: "/run/lampos-actions/call.sock".into(),
            proc: "/proc".into(),
            sys: "/sys".into(),
            etc: "/etc".into(),
            run: "/run".into(),
        }
    }
}

pub struct Real {
    pub places: Places,
    pub bus: Option<Bus>,
    /// The backend's device id.
    pub device_id: String,
    /// The build the lamp runs ([`Running`]): `version` in every reply and
    /// the ping, the app's About and the reports say [`Real::build_now`].
    pub build: Running,
    /// The Wi-Fi's name, asked of `iw` within a bound and kept a while.
    pub wifi: Wifi,
    /// The light asked of the ring.
    pub ring: Ring,
    /// Texts from the app and the answers to them (#1673).
    pub texts: Texts,
    /// Health and crash reports, with `LAMP_REPORTS=on` (#1683).
    pub reports: Option<std::sync::Arc<crate::reports::Shared>>,
    /// Where the app's skills page reads the skills, with
    /// `LAMP_SKILLS_PAGE=on` (#1722).
    pub skills: Option<crate::skills::Places>,
    /// Names and the time zone changed after setup, with
    /// `LAMP_SETTINGS_CHANGE=on` (#1959).
    pub changes: Option<std::sync::Arc<crate::settings::Changes>>,
    /// Where a face from the app's photo goes, with `LAMP_PHOTO_FACES=on`
    /// (#1968, `crate::photos`).
    pub photos: Option<crate::photos::Place>,
    /// The eyes asked for the faces they know and to forget one, with
    /// `LAMP_FACES_PAGE=on` (#2192, `crate::faces`).
    pub faces: Option<crate::faces::Eyes>,
    /// The face photos from four angles at setup, chosen in the app, with
    /// `LAMP_FACE_ANGLES=on` (`crate::face_capture`).
    pub face_photos: Option<std::sync::Arc<crate::face_capture::Photos>>,
    /// The lamp's timers and reminders for the app, with
    /// `LAMP_APP_SCHEDULE=on` (#2195, `crate::schedule`).
    pub schedule: Option<lamp_actions::schedule::Adapter>,
    /// The lamp's software update for the app, with `LAMP_APP_UPDATE=on`
    /// (#2194, `crate::update`).
    pub update_page: bool,
    /// The app's checks for an update asked of lamp-update, with the same
    /// switch (#4153, `crate::update::Checks`), and its installs of a
    /// missing agent with `LAMP_APP_ENGINES=on` too (#6240).
    pub update_checks: crate::update::Checks,
    /// Setup's change helper's socket ([`crate::settings::SOCKET`]), asked
    /// to restart the lamp, with `LAMP_APP_RESTART=on` (#2193,
    /// `system.reboot`).
    pub restart: Option<PathBuf>,
    /// Setup's change helper asked to turn the lamp off, with
    /// `LAMP_SHUTDOWN=on` (#3697, `system.shutdown`).
    pub shutdown: Option<Shutdown>,
    /// lamp-skills' call socket, for guard mode from the owner's app, with
    /// `LAMP_GUARD_FROM_APP=on` (#2562, `crate::guard`).
    pub guard: Option<PathBuf>,
    /// lamp-tasks' app socket, for Harness signed in from the owner's app,
    /// and the backend the code is handed to over HTTPS, with
    /// `LAMP_TASKS_SIGN_IN_APP=on` (#5198, `crate::harness_sign_in`).
    pub harness_sign_in: Option<crate::harness_sign_in::Place>,
    /// lamp-voice's app-make socket, for a skill typed in the owner's app,
    /// with `LAMP_APP_MAKE_SKILL=on` and the skills page (#2813,
    /// `crate::make_skill`).
    pub make_skill: Option<PathBuf>,
    /// lamp-voice's app-make socket, for a skill written in the owner's
    /// app, with `LAMP_SKILL_WRITTEN=on` and the skills page
    /// (`crate::make_skill::write`).
    pub write_skill: Option<PathBuf>,
    /// The Skills Store's owner upload, for a made skill sent there
    /// (`LAMP_SKILLS_SHARE=on` with the skills page, fourteen-P13).
    pub share: Option<crate::share::Store>,
    /// The person's own services linked from the app, with
    /// `LAMP_SERVICES=on` (Queue #4710, `crate::services`).
    pub services: Option<std::sync::Arc<crate::services::Services>>,
    /// A skill added from a file in the owner's app, with
    /// `LAMP_SKILL_UPLOAD=on` and the skills page (`crate::upload`).
    pub upload: Option<std::sync::Arc<crate::upload::Uploads>>,
    /// A photo or a text from the owner's app for the spoken turn, with
    /// `LAMP_ATTACHMENTS=on` (#7659, `crate::attach`).
    pub attachments: Option<std::sync::Arc<crate::attach::Attachments>>,
    /// lamp-control's admin socket, for the developer door from the owner's
    /// app, with `--control-admin-socket` (#5299, `crate::control`).
    pub control: Option<crate::control::Door>,
    /// The owner's face expressions and room sounds yeses from the app,
    /// with `LAMP_APP_CONSENT=on` (#5500, `crate::consent`).
    pub consent: Option<crate::consent::Place>,
    /// The owner's desk noticing switch from the app, with
    /// `LAMP_SEEN_ACTIVITY=on` (#6543, `crate::consent::DESK_KINDS`).
    pub desk_noticing: Option<crate::consent::Place>,
    /// The privacy light's look from the app, with
    /// `LAMP_PRIVACY_LIGHT=on` on a lamp with a slide (#8696,
    /// `crate::privacy_light`).
    pub privacy_light: Option<crate::privacy_light::Place>,
    /// The owner's dev monitor, with `LAMP_APP_MONITOR=on` (#5883,
    /// `crate::monitor`).
    pub monitor: Option<crate::monitor::Place>,
    /// The owner's desk and Hydrate bottles through the cloud, with
    /// `LAMP_DEVICES=on` (#7470, `crate::devices`).
    pub devices: Option<crate::devices::Link>,
    /// The owner's installed apps, with `LAMP_STORE_APPS=on` (#7415 piece 4, `crate::apps`).
    pub apps: Option<std::sync::Arc<crate::apps::Apps>>,
}

/// `on` takes the app's `system.reboot` (#2193), with `LAMP_CLOUD=on`.
pub const RESTART_ENVIRONMENT: &str = "LAMP_APP_RESTART";

/// The app's `system.shutdown` (#3697): setup's change helper's socket, and
/// its yes once given, with the moment it lapses ([`YES_KEPT`] on), so an
/// app that asks again before then is answered the same and the helper is
/// asked once.
#[derive(Debug, Default)]
pub struct Shutdown {
    pub socket: PathBuf,
    pub accepted: Option<(Value, Instant)>,
}

/// How long the helper's yes to a shutdown is kept: a lamp turns off well
/// within it. One still on after it was refused by the runner (an update
/// took the lock first), so the helper is asked again, and the app hears
/// why instead of a `success` that does nothing (the Reviewer-lead's P3 on
/// #3735).
pub const YES_KEPT: Duration = Duration::from_secs(60);

/// `on` takes the app's `system.shutdown` (#3697): `lamp_setup::shutdown::SWITCH`,
/// named here as lamp-cloud doesn't build `lamp-setup`.
pub const SHUTDOWN_ENVIRONMENT: &str = "LAMP_SHUTDOWN";

impl Shutdown {
    /// Asked on setup's change helper's socket, with `LAMP_SHUTDOWN=on`.
    pub fn from_environment() -> Option<Self> {
        let value = std::env::var(SHUTDOWN_ENVIRONMENT).ok();
        crate::reports::switched_on(value.as_deref()).then(|| Self {
            socket: crate::settings::SOCKET.into(),
            accepted: None,
        })
    }
}

/// One restart or shutdown request to setup's change helper, in its line
/// protocol (`lamp_keeper::restart`'s requests).
fn ask_power(socket: &std::path::Path, request: &str) -> Result<Value, String> {
    crate::settings::ask(socket, request, RESTART_WAIT).map(Option::unwrap_or_default)
}

/// The helper reads one line and checks one lock before it answers: bounded
/// short, as the broker's loop waits on it (`crate::photos::DEADLINE`).
pub const RESTART_WAIT: Duration = Duration::from_secs(2);

/// Texts from the app (`crate::chat`, #1673): whether they are taken, the
/// bus's `chat/in` and `chat/out`, made at first use, and the runs waited
/// on.
#[derive(Default)]
pub struct Texts {
    pub on: bool,
    /// Skills' lines only (`LAMP_SKILL_MESSAGES=on`, #1685): `messages/out`
    /// goes up with `on` off, and nothing else of the texts does.
    pub skill_lines: bool,
    input: Option<Publisher>,
    output: Option<Subscriber>,
    stream: crate::chat::Stream,
    /// The skills' lines for the phone (`messages/out`, `crate::unasked`),
    /// listened for from the start, and those waiting to go.
    unasked: Option<Subscriber>,
    outbox: crate::unasked::Outbox,
    /// The eyes' known file (`LAMP_CLOUD_KNOWN_FILE`): beside it, their
    /// `tellable`, read as a named text goes (#2562). None: no text goes
    /// named.
    known_file: Option<PathBuf>,
}

/// Where the eyes' known file is read from, for guard mode's named texts
/// (#2562): the same file as `lamp-skills`' `LAMP_SKILLS_KNOWN_FILE`.
pub const KNOWN_FILE_ENVIRONMENT: &str = "LAMP_CLOUD_KNOWN_FILE";

impl Texts {
    /// Taken, or not, as `LAMP_MESSAGES` says (skills' lines with them).
    pub fn on(on: bool) -> Self {
        Self {
            on,
            ..Self::default()
        }
    }

    /// Skills' lines carried, or not, as `LAMP_SKILL_MESSAGES` says: with
    /// texts not taken, only these go up.
    pub fn carrying_skill_lines(mut self, skill_lines: bool) -> Self {
        self.skill_lines = skill_lines;
        self
    }

    /// The eyes' known file, beside which their `tellable` is read as a
    /// named text goes.
    pub fn knowing(mut self, known_file: Option<PathBuf>) -> Self {
        self.known_file = known_file;
        self
    }
}

/// What `lamp-cloud` has asked of the ring: its publishers, made at first
/// use, and the preview it shows until given back.
#[derive(Default)]
pub struct Ring {
    command: Option<Publisher>,
    request: Option<Publisher>,
    previewing: Option<Light>,
}

/// How long `iw` has to say the Wi-Fi's name: the runtime that asks also
/// drives the broker's keepalive, so a hung `iw` must not hold it (Fourth on
/// #1404).
pub const IW_WITHIN: Duration = Duration::from_millis(500);
/// How long a killed `iw` has to be gone before it is left for a later ask.
pub const KILL_GONE_WITHIN: Duration = Duration::from_millis(20);
/// How long a name `iw` said is kept before it is asked again.
pub const SSID_KEPT: Duration = Duration::from_secs(60);

/// The Wi-Fi's name, from `program` (`iw`), bounded by `within` and kept for
/// [`SSID_KEPT`] per interface.
#[derive(Debug)]
pub struct Wifi {
    pub program: PathBuf,
    pub within: Duration,
    kept: Option<(Instant, String, String)>,
    /// An `iw` killed but not yet gone. One asleep in the Wi-Fi driver
    /// (waiting on `rtnl_lock` or the wiphy mutex) cannot die until the
    /// driver lets it go, so it is never waited for: it is looked at again
    /// at each ask, and while it is there no other is started (the reviewer
    /// on #1423).
    stuck: Option<Child>,
}

impl Default for Wifi {
    fn default() -> Self {
        Self {
            program: "iw".into(),
            within: IW_WITHIN,
            kept: None,
            stuck: None,
        }
    }
}

impl Wifi {
    /// The name for `iface`: kept if asked within [`SSID_KEPT`], else asked
    /// again. An `iw` that does not answer in time is killed and the name is
    /// empty, and kept as such, so it is not asked again until then. Never
    /// waits past `within`: a killed `iw` still there is reaped at a later
    /// ask, and until then the name is empty and no `iw` is started.
    pub fn ssid(&mut self, iface: &str, now: Instant) -> String {
        if let Some(child) = self.stuck.as_mut()
            && !matches!(child.try_wait(), Ok(None))
        {
            self.stuck = None;
        }
        if let Some((at, kept_iface, name)) = &self.kept
            && kept_iface == iface
            && now.saturating_duration_since(*at) < SSID_KEPT
        {
            return name.clone();
        }
        if self.stuck.is_some() {
            return String::new();
        }
        let name = match ssid(&self.program, iface, self.within) {
            Ok(name) => name,
            Err(killed) => {
                self.stuck = Some(killed);
                String::new()
            }
        };
        self.kept = Some((now, iface.to_owned(), name.clone()));
        name
    }
}

/// The build from `lamp-update`'s `state.json`: `<sequence>+<commit>`, the
/// commit's first twelve; empty when there is none.
pub fn build(state: &str) -> String {
    let Ok(state) = serde_json::from_str::<Value>(state) else {
        return String::new();
    };
    let installed = &state["installed"];
    match (installed["sequence"].as_u64(), installed["commit"].as_str()) {
        (Some(sequence), Some(commit)) => said(sequence, commit),
        _ => String::new(),
    }
}

/// A build as `version` says it: `<sequence>+<commit>`, the commit's first
/// twelve.
fn said(sequence: u64, commit: &str) -> String {
    format!("{sequence}+{}", commit.get(..12).unwrap_or(commit))
}

/// The build `lamp-update`'s status says the lamp runs, said as [`build`]
/// says it; none when the status was said in another boot, cannot be read,
/// says a phase it could not have said, or names no build. A status that
/// has only gone quiet (older than its 180 s) still says what is installed:
/// only `lamp-update` changes that, and it says each change.
pub fn running_build(status: &lamp_bus::Message, now: &lamp_bus::Now<'_>) -> Option<String> {
    if status.header.stamp_clock(now) == lamp_bus::StampClock::OtherBoot {
        return None;
    }
    let status = status.parse::<lamp_msgs::UpdateStatus>().ok()?;
    if !lamp_msgs::UpdateStatus::NOW.contains(&status.now.as_str()) {
        return None;
    }
    let running = status.running?;
    (!running.commit.is_empty()).then(|| said(running.sequence, &running.commit))
}

/// The build the lamp runs now (#8874, #8884), shared by the identity, the
/// app's About and the reports: the one `lamp-update` last said on
/// `update/status` in this boot, so an update shows without a restart of
/// lamp-cloud. When what is on the bus now cannot be read, the last build
/// read this boot is kept; before any, the build in `state.json` when
/// lamp-cloud started. `/run`, where the bus keeps its values, is emptied
/// at boot.
#[derive(Clone, Default)]
pub struct Running {
    bus: Option<Bus>,
    started: String,
    last: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl Running {
    pub fn new(bus: Option<Bus>, started: String) -> Self {
        Self {
            bus,
            started,
            last: Default::default(),
        }
    }

    /// The build as `version` says it, `<sequence>+<commit>`.
    pub fn now(&self) -> String {
        let said = self.bus.as_ref().and_then(|bus| {
            let status = bus.latest(lamp_msgs::UpdateStatus::TOPIC).ok().flatten()?;
            running_build(&status, &bus.now())
        });
        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(build) = said {
            last.replace(build.clone());
            return build;
        }
        last.clone().unwrap_or_else(|| self.started.clone())
    }
}

/// A build with no bus to look at: always the one given.
impl From<&str> for Running {
    fn from(started: &str) -> Self {
        Self::new(None, started.to_owned())
    }
}

/// Looks at `lamp` again every `every` and sends its [`Real::identity`]
/// on when it changed, for `info` and the ping; never ends.
pub async fn look(
    identity: tokio::sync::watch::Sender<crate::wire::Identity>,
    lamp: Real,
    every: Duration,
) {
    loop {
        tokio::time::sleep(every).await;
        identity.send_if_modified(|me| {
            let now = lamp.identity();
            let changed = *me != now;
            *me = now;
            changed
        });
    }
}

/// A lamp with only its places, bus, device id and the build it started
/// with, for tests.
#[cfg(test)]
pub(crate) fn bare(places: Places, bus: Option<Bus>, build: &str) -> Real {
    Real {
        places,
        build: Running::new(bus.clone(), build.into()),
        bus,
        device_id: "d-42".into(),
        wifi: Wifi::default(),
        ring: Ring::default(),
        texts: Texts::default(),
        reports: None,
        skills: None,
        changes: None,
        photos: None,
        faces: None,
        face_photos: None,
        schedule: None,
        update_page: false,
        update_checks: Default::default(),
        restart: None,
        guard: None,
        harness_sign_in: None,
        make_skill: None,
        write_skill: None,
        share: None,
        services: None,
        control: None,
        consent: None,
        desk_noticing: None,
        privacy_light: None,
        monitor: None,
        devices: None,
        apps: None,
        upload: None,
        attachments: None,
        shutdown: None,
    }
}

/// The default route's interface and gateway, from `/proc/net/route`.
pub fn default_route(route: &str) -> Option<(String, Ipv4Addr)> {
    route.lines().skip(1).find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (iface, destination, gateway) = (fields.first()?, fields.get(1)?, fields.get(2)?);
        if *destination != "00000000" {
            return None;
        }
        let gateway = u32::from_str_radix(gateway, 16).ok()?;
        Some(((*iface).to_owned(), Ipv4Addr::from(gateway.swap_bytes())))
    })
}

/// The address the lamp reaches `gateway` from: a UDP socket connected to
/// it says which, and sends nothing.
fn source_for(gateway: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect((gateway, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Whether `child` is gone within `within`, looking every millisecond and
/// never waiting past it: reaped if so, else handed back.
fn gone_within(mut child: Child, within: Duration) -> Result<(), Child> {
    let given_up = Instant::now() + within;
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < given_up => std::thread::sleep(Duration::from_millis(1)),
            Ok(None) => return Err(child),
            _ => return Ok(()),
        }
    }
}

/// The Wi-Fi's name, as `program` (`iw`) says it within `within`; empty on
/// ethernet or without `iw`. One that does not answer in time is killed and
/// handed back unless it is already gone: it is not waited for.
fn ssid(program: &Path, iface: &str, within: Duration) -> Result<String, Child> {
    let Ok(mut child) = Command::new(program)
        .args(["dev", iface, "link"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Ok(String::new());
    };
    let deadline = Instant::now() + within;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            Ok(None) => {
                // A killed process is gone within a moment, unless the
                // driver holds it: that one is handed back, not waited for.
                let _ = child.kill();
                return gone_within(child, KILL_GONE_WITHIN).map(|()| String::new());
            }
            // Not known whether it is still there: killed, and handed back
            // to be looked at again (El on #1423).
            Err(_) => {
                let _ = child.kill();
                return Err(child);
            }
        }
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut stdout, &mut out);
    }
    Ok(out
        .lines()
        .find_map(|line| line.trim().strip_prefix("SSID: ").map(str::to_owned))
        .unwrap_or_default())
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

impl Real {
    /// What every reply and the ping say of the lamp: its build, address
    /// and zone as they are now.
    pub fn identity(&self) -> crate::wire::Identity {
        crate::wire::Identity {
            device: "lamp".into(),
            version: self.build_now(),
            id: self.device_id.clone(),
            mac: self.hostname(),
            timezone: self.timezone(),
            local_ip: self.local_ip(),
        }
    }

    /// The build the lamp runs now ([`Running::now`]).
    pub fn build_now(&self) -> String {
        self.build.now()
    }

    pub fn hostname(&self) -> String {
        read(&self.places.proc.join("sys/kernel/hostname"))
    }

    /// The lamp's name in the app: the one the person gave it after setup
    /// (`device.rename`, #1959), else the host's name, as before.
    pub fn device_name(&self) -> String {
        crate::settings::display_name(&read(&self.places.etc.join("lampOS/setup/display-name")))
            .unwrap_or_else(|| self.hostname())
    }

    pub fn timezone(&self) -> String {
        read(&self.places.etc.join("timezone"))
    }

    /// The owner's language (#4473), always said: `en` with no file, so the
    /// app tells English from a lamp too old to say (Mobile on #4473).
    pub fn language(&self) -> &'static str {
        crate::settings::language(&read(&self.places.etc.join("lampOS/setup/language")))
    }

    /// The default route's own address, for `local_ip`.
    pub fn local_ip(&self) -> String {
        default_route(&read(&self.places.proc.join("net/route")))
            .and_then(|(_, gateway)| source_for(gateway))
            .map(|ip| ip.to_string())
            .unwrap_or_default()
    }

    /// One call on `lamp-actions`' socket: its answer, `ok` or not.
    fn actions(&self, name: &str, args: Value) -> Result<Value, String> {
        let gone = || "the lamp's actions are not running".to_owned();
        let mut stream = UnixStream::connect(&self.places.actions).map_err(|_| gone())?;
        stream
            .set_read_timeout(Some(ACTIONS_WAIT))
            .map_err(|_| gone())?;
        stream
            .set_write_timeout(Some(ACTIONS_WAIT))
            .map_err(|_| gone())?;
        let mut line = json!({"op": "call", "name": name, "args": args}).to_string();
        line.push('\n');
        stream.write_all(line.as_bytes()).map_err(|_| gone())?;
        let mut answer = String::new();
        BufReader::new(stream)
            .read_line(&mut answer)
            .map_err(|_| "the lamp's actions did not answer".to_owned())?;
        let answer: Value = serde_json::from_str(&answer)
            .map_err(|_| "the lamp's actions said nonsense".to_owned())?;
        if answer["ok"] == true {
            Ok(answer)
        } else {
            Err(answer["error"].as_str().unwrap_or("not done").to_owned())
        }
    }

    fn level(answer: &Value) -> Result<Volume, String> {
        serde_json::from_value::<Level>(answer["level"].clone())
            .map(|level| Volume {
                volume: level.volume,
                raw: level.raw,
                max_volume: level.max_volume,
            })
            .map_err(|_| "the lamp's actions said nonsense".to_owned())
    }

    fn latest(&self, topic: &str) -> Option<lamp_bus::Message> {
        self.bus.as_ref()?.latest(topic).ok().flatten()
    }

    /// `skills/events`' last message: its publisher's boot and seq, and the
    /// run (#6076).
    fn skill_run(&self) -> Option<crate::onboarding_page::Run> {
        let message = self.latest(lamp_msgs::SkillEvent::TOPIC)?;
        let run = message.parse::<lamp_msgs::SkillEvent>().ok()?;
        Some(((message.header.boot.clone(), message.header.seq), run))
    }

    /// `voice/turn`'s last turn said to the lamp: its publisher's boot and
    /// seq, never its words (#6353).
    fn answered_turn(&self) -> Option<crate::onboarding_page::Key> {
        let message = self.latest(lamp_msgs::VoiceTurn::TOPIC)?;
        let turn = message.parse::<lamp_msgs::VoiceTurn>().ok()?;
        (turn.verdict == lamp_msgs::TurnVerdict::Answered)
            .then(|| (message.header.boot.clone(), message.header.seq))
    }

    /// The host's boot, the clock a preview's claim is on (the ring's own).
    fn boot(&self) -> Result<String, String> {
        Some(read(&self.places.proc.join("sys/kernel/random/boot_id")))
            .filter(|boot| !boot.is_empty())
            .ok_or("the host's boot cannot be read".to_owned())
    }

    /// Asks the ring for `light` over the person's until `until_us` on the
    /// host's monotonic clock; a time already passed gives it back.
    fn request(&mut self, light: &Light, until_us: u64) -> Result<(), String> {
        let clock_id = self.boot()?;
        let bus = self.bus.as_ref().ok_or(NO_RING)?;
        let out = match &mut self.ring.request {
            Some(out) => out,
            empty => empty.insert(
                bus.publisher_declared(LightRequest::TOPIC, &LightRequest::declaration(), SOURCE)
                    .map_err(|_| "the light cannot be asked for here".to_owned())?,
            ),
        };
        let request = LightRequest {
            claim: Claim {
                source: SOURCE.into(),
                priority: PREVIEW_PRIORITY,
                clock_id,
                until_us,
            },
            light: light.clone(),
            pattern: None,
            fade_ms: None,
            pixels: None,
        };
        out.publish_json(lamp_ipc::monotonic_us(), &request)
            .map(|_| ())
            .map_err(|_| "the light could not be asked for".to_owned())
    }
}

/// `system.info`'s `reset` from the controls' pins at `pins` (#2937):
/// `hold` with a `reset` line (a product lamp), `none` without (a lamp moved
/// from V1, whose pins never carry one); none for a file that can't be read
/// as an object, so the app reads it as before.
fn reset_of(pins: &std::path::Path) -> Option<&'static str> {
    let pins: serde_json::Map<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(pins).ok()?).ok()?;
    Some(if pins.contains_key("reset") {
        "hold"
    } else {
        "none"
    })
}

#[derive(serde::Deserialize)]
struct Level {
    volume: u8,
    raw: u8,
    max_volume: u8,
}

impl Lamp for Real {
    fn versions(&mut self) -> Value {
        // `firmware` is what the app's About reads (Fourth on #1404): the
        // build the lamp runs now, as `build` and the ping also say (#8884).
        let build = self.build_now();
        json!({"firmware": build, "build": build, "lamp-cloud": env!("CARGO_PKG_VERSION")})
    }

    fn network(&mut self) -> Value {
        let route = default_route(&read(&self.places.proc.join("net/route")));
        let (iface, gateway) = route
            .clone()
            .map_or((String::new(), String::new()), |(i, g)| (i, g.to_string()));
        let mac = if iface.is_empty() {
            String::new()
        } else {
            read(
                &self
                    .places
                    .sys
                    .join("class/net")
                    .join(&iface)
                    .join("address"),
            )
        };
        json!({
            "private_ip": route.and_then(|(_, gateway)| source_for(gateway)).map(|ip| ip.to_string()).unwrap_or_default(),
            "interface": iface,
            "mac": mac,
            "ssid": if iface.is_empty() { String::new() } else { self.wifi.ssid(&iface, Instant::now()) },
            "gateway": gateway,
        })
    }

    fn host(&mut self) -> Value {
        let uptime = read(&self.places.proc.join("uptime"))
            .split_whitespace()
            .next()
            .and_then(|seconds| seconds.parse::<f64>().ok())
            .map_or(0, |seconds| seconds as u64);
        let hostname = self.hostname();
        json!({
            "hostname": hostname,
            "device_id": self.device_id,
            "device_name": self.device_name(),
            "uptime_seconds": uptime,
            "timezone": self.timezone(),
            "language": self.language(),
        })
    }

    fn volume(&mut self) -> Result<Volume, String> {
        Self::level(&self.actions("volume_level", json!({}))?)
    }

    fn set_volume(&mut self, volume: u8) -> Result<Volume, String> {
        Self::level(&self.actions("volume_to", json!({"volume": volume}))?)
    }

    /// The voice's say socket (`LAMP_SAY_SOCKET`, else lamp-voice's
    /// default), `{"skill":"app","listen":true}` (#9036): answered at once,
    /// `lifted` once asked.
    fn clear_mute(&mut self) -> Result<(), String> {
        let socket = std::env::var_os("LAMP_SAY_SOCKET")
            .unwrap_or_else(|| crate::settings::SAY_SOCKET.into());
        let mut stream =
            UnixStream::connect(&socket).map_err(|_| "the voice is not running".to_owned())?;
        let bound = Some(Duration::from_secs(2));
        let _ = stream.set_write_timeout(bound);
        let _ = stream.set_read_timeout(bound);
        stream
            .write_all(b"{\"skill\":\"app\",\"listen\":true}\n")
            .map_err(|_| "the voice did not take the ask".to_owned())?;
        let mut answer = String::new();
        BufReader::new(stream)
            .read_line(&mut answer)
            .map_err(|_| "the voice did not answer".to_owned())?;
        let outcome: Value = serde_json::from_str(answer.trim())
            .map_err(|_| "the voice did not answer".to_owned())?;
        match outcome["outcome"].as_str() {
            Some("lifted") => Ok(()),
            _ => Err(outcome["why"]
                .as_str()
                .unwrap_or("the voice refused it")
                .to_owned()),
        }
    }

    fn mic(&mut self) -> Result<Mic, String> {
        let privacy = self
            .latest(lamp_msgs::MicrophonePrivacy::TOPIC)
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<lamp_msgs::MicrophonePrivacy>().ok());
        let mute = self
            .latest(lamp_msgs::VoiceMute::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::VoiceMute>().ok())
            .filter(|mute| mute.muted);
        // Who or what muted it (#4332), only while muted; a voice before
        // `muted_by` still says a sleep's reason.
        let muted_by = mute.and_then(|mute| {
            mute.muted_by
                .or(mute.asleep().then_some(lamp_msgs::MutedBy::Sleep))
        });
        Ok(Mic {
            muted: mute.is_some(),
            hw_switch_muted: privacy.as_ref().and_then(|privacy| privacy.physical_muted),
            // The voice renews its lease every 10 ms while it runs.
            available: privacy.is_some(),
            muted_by,
            // A sleep that still listens for its name (migrate-P2): said
            // only by a voice whose `voice/mute` checks.
            hears_name: mute.is_some_and(|mute| mute.hears_name && mute.check().is_ok()),
        })
    }

    fn light(&mut self) -> Result<Light, String> {
        self.latest(Light::TOPICS[1])
            .filter(|message| !message.expired)
            .ok_or(NO_RING)?
            .parse::<Light>()
            .map_err(|_| "the lamp's light said something unreadable".to_owned())
    }

    /// A preview still shown is given back first, so the light saved is the
    /// one seen (V1's save cancels its preview).
    fn set_light(&mut self, light: &Light) -> Result<Light, String> {
        if let Some(shown) = self.ring.previewing.take() {
            let _ = self.request(&shown, lamp_ipc::monotonic_us().saturating_sub(1));
        }
        let bus = self.bus.as_ref().ok_or(NO_RING)?;
        let out = match &mut self.ring.command {
            Some(out) => out,
            empty => empty.insert(
                bus.publisher_declared(Light::TOPICS[0], &Light::declaration(), SOURCE)
                    .map_err(|_| "the light cannot be asked for here".to_owned())?,
            ),
        };
        out.publish_json(lamp_ipc::monotonic_us(), light)
            .map_err(|_| "the light could not be asked for".to_owned())?;
        let asked = Instant::now();
        loop {
            if self.light().as_ref() == Ok(light) {
                return Ok(light.clone());
            }
            if asked.elapsed() >= SHOWN_WITHIN {
                return Err("the light was asked for, but the ring did not show it".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Only where the ring takes lights that lapse (`LAMP_LIGHT_REQUESTS=on`,
    /// the product's): elsewhere a preview would show nothing, and is
    /// refused.
    fn preview_light(&mut self, light: &Light) -> Result<(), String> {
        let bus = self.bus.as_ref().ok_or(NO_RING)?;
        let taken = bus
            .subscribers(LightRequest::TOPIC)
            .is_ok_and(|listeners| listeners.iter().any(|listener| listener.listening));
        if !taken {
            return Err("this lamp's light takes no previews".into());
        }
        let until_us = lamp_ipc::monotonic_us() + PREVIEW_HOLDS.as_micros() as u64;
        self.request(light, until_us)?;
        self.ring.previewing = Some(light.clone());
        Ok(())
    }

    fn health(&mut self) -> Result<Value, String> {
        let message = self
            .latest(lamp_msgs::Health::TOPIC)
            .ok_or("lamp-health is not reporting")?;
        let health = message
            .parse::<lamp_msgs::Health>()
            .map_err(|_| "lamp-health said something unreadable".to_owned())?;
        Ok(json!({
            "level": health.level,
            "message": health.message,
            "stale": message.expired,
            // Every part, worst first, and the parts never heard from, for
            // the app's Lamp health page (#7447).
            "items": health.items,
            "missing": health.missing,
        }))
    }

    fn air(&mut self) -> Result<Value, String> {
        let bus = self.bus.as_ref().ok_or("the lamp's bus is not open")?;
        let now = bus.now();
        let reading = self.latest(lamp_msgs::AirState::TOPIC).and_then(|message| {
            let age_ms = match message.header.stamp_clock(&now) {
                lamp_bus::StampClock::Monotonic => {
                    now.monotonic_us.saturating_sub(message.header.at_us) / 1_000
                }
                lamp_bus::StampClock::OtherBoot => return None,
                lamp_bus::StampClock::Wall => now.unix_ms.saturating_sub(message.header.at_unix_ms),
            };
            let air = message.parse::<lamp_msgs::AirState>().ok()?;
            Some((air, message.header.at_unix_ms, age_ms))
        });
        let health = self
            .latest(lamp_msgs::Health::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::Health>().ok());
        let item = health
            .as_ref()
            .and_then(|health| health.items.iter().find(|item| item.name == "air"));
        crate::air::status(
            reading.as_ref().map(|(air, at, age)| (air, *at, *age)),
            item,
        )
    }

    fn account(&mut self) -> Option<&'static str> {
        if !crate::signed_out::told_to_the_app() {
            return None;
        }
        self.latest(lamp_msgs::AccountState::TOPIC)
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<lamp_msgs::AccountState>().ok())
            .filter(|state| state.signed_out)
            .map(|_| "signed_out")
    }

    fn recovery(&self) -> bool {
        self.places
            .run
            .join(RECOVERY_ON.trim_start_matches("/run/"))
            .exists()
    }

    fn reset(&self) -> Option<&'static str> {
        reset_of(&self.places.etc.join("lampOS/controls/controls-pins.json"))
    }

    fn texting(&self) -> bool {
        self.texts.on && self.bus.is_some()
    }

    fn skill_lines(&self) -> bool {
        (self.texts.on || self.texts.skill_lines) && self.bus.is_some()
    }

    fn offline_will(&self) -> bool {
        std::env::var(crate::online::OFFLINE_WILL_ENVIRONMENT).is_ok_and(|value| value == "on")
    }

    fn reports(&self) -> Option<std::sync::Arc<crate::reports::Shared>> {
        self.reports.clone()
    }

    fn skills(&self) -> Option<crate::skills::Places> {
        let mut places = self.skills.clone()?;
        // The parts this lamp lacks, read as lamp-skills reads them (#9668).
        if std::env::var(lamp_skills::NEEDS_ENVIRONMENT).is_ok_and(|value| value == "on")
            && let Some(health) = self
                .latest(lamp_msgs::Health::TOPIC)
                .and_then(|message| message.parse::<lamp_msgs::Health>().ok())
        {
            places.lacked = lamp_skills::parts_lacked(&health);
        }
        Some(places)
    }

    fn changes(&self) -> Option<std::sync::Arc<crate::settings::Changes>> {
        self.changes.clone()
    }

    fn photos(&self) -> Option<crate::photos::Place> {
        self.photos.clone()
    }

    fn faces(&self) -> Option<crate::faces::Eyes> {
        self.faces.clone()
    }

    fn face_photos(&self) -> Option<std::sync::Arc<crate::face_capture::Photos>> {
        self.face_photos.clone()
    }

    fn face_capture_now(&self) -> Option<lamp_msgs::face_angles::FaceCapture> {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .and_then(|pending| pending.face_capture)
    }

    fn name_offers_now(&self) -> (Option<u64>, Vec<lamp_msgs::NameOffered>) {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .map_or((None, Vec::new()), |pending| (pending.walk_id, pending.name_offers))
    }

    fn face_app_said(&mut self, said: &lamp_msgs::face_angles::FaceApp) -> Result<(), String> {
        crate::face_capture::tell_voice(&crate::face_capture::voice_socket(), said)
    }

    fn onboarding_app_leads(&self) -> bool {
        std::env::var(crate::onboarding_step::APP_LEADS_ENVIRONMENT)
            .ok()
            .as_deref()
            == Some("on")
    }

    fn onboarding_app_ask(&mut self, walk: &Value) -> Result<Value, String> {
        crate::face_capture::ask_voice(&crate::face_capture::voice_socket(), walk)
    }

    fn onboarding_app_walk(&self) -> Option<lamp_msgs::AppWalk> {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .and_then(|pending| pending.app_walk)
    }

    fn schedule(&self) -> Option<&lamp_actions::schedule::Adapter> {
        self.schedule.as_ref()
    }

    fn update_page(&self) -> bool {
        self.update_page
    }

    fn restarts(&self) -> bool {
        self.restart.is_some()
    }

    fn shuts_down(&self) -> bool {
        self.shutdown.is_some()
    }

    fn guard(&self) -> Option<PathBuf> {
        self.guard.clone()
    }

    fn harness_sign_in(&self) -> Option<crate::harness_sign_in::Place> {
        self.harness_sign_in.clone()
    }

    fn onboarding(&self) -> Option<u64> {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)?
            .parse::<lamp_msgs::OnboardingPending>()
            .ok()?
            .done_at_unix_ms
    }

    fn onboarding_done(&self) -> Option<PathBuf> {
        crate::onboarding_done::kept_in()
    }

    fn onboarding_steps(&self) -> Option<(u64, Vec<lamp_msgs::OnboardingStepEnded>)> {
        let pending = self
            .latest(lamp_msgs::OnboardingPending::TOPIC)?
            .parse::<lamp_msgs::OnboardingPending>()
            .ok()?;
        Some((pending.walk_id?, pending.steps_ended))
    }

    fn onboarding_asking(&self) -> Option<lamp_msgs::OnboardingStepAsked> {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .and_then(|pending| pending.asking)
    }

    fn onboarding_walk_steps(&self) -> Vec<String> {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .map(|pending| pending.walk_steps)
            .unwrap_or_default()
    }

    fn onboarding_page(&mut self, data: &Value) -> Result<Value, String> {
        let light = self.light().ok();
        let run = self.skill_run();
        let turn = self.answered_turn();
        // The installed skills, read for an Add page's taps only (#6353).
        let catalogue = (data["page"] == "add")
            .then(|| self.skills())
            .flatten()
            .and_then(|places| crate::skills::list(&places).ok());
        let seen = crate::onboarding_page::Seen {
            light: light.as_ref(),
            run: run.as_ref(),
            turn: turn.as_ref(),
        };
        crate::onboarding_page::PAGES
            .lock()
            .map_err(|_| "the page cannot be kept".to_owned())?
            .open(data, seen, |id| {
                crate::onboarding_page::name_in(catalogue.as_ref()?, id)
            })
    }

    fn onboarding_page_done(&mut self) -> Option<Value> {
        // No bus read on a tick with no page open.
        if !crate::onboarding_page::PAGES.lock().ok()?.is_open() {
            return None;
        }
        let light = self.light().ok();
        let run = self.skill_run();
        let turn = self.answered_turn();
        let seen = crate::onboarding_page::Seen {
            light: light.as_ref(),
            run: run.as_ref(),
            turn: turn.as_ref(),
        };
        let (data, line) = crate::onboarding_page::PAGES.lock().ok()?.done(seen)?;
        // A walk the app skipped (`onboarding.stop` `skipped`) ends on its
        // skip line alone: the done page's closing is not said after it
        // (lamp-0c89, 10 Dec 14:45: "You're a skill master now!" in English
        // right after the Vietnamese skip line).
        let skipped = line == crate::onboarding_page::DONE
            && self.onboarding_app_walk().is_some_and(|walk| walk.skipped);
        if skipped {
            eprintln!(
                "lamp-cloud: onboarding.page: done after a skipped walk: its line not said"
            );
        }
        if !line.is_empty() && !skipped {
            crate::onboarding_page::say(&line, self.language() == "en");
        }
        data
    }

    fn make_skill(&self) -> Option<PathBuf> {
        self.make_skill.clone()
    }

    fn make_skill_ready(&self) -> bool {
        crate::make_skill::is_ready()
    }

    fn services(&self) -> Option<std::sync::Arc<crate::services::Services>> {
        self.services.clone()
    }

    fn skill_secrets(&self) -> Option<std::path::PathBuf> {
        crate::skill_secrets::product()
    }

    fn write_skill(&self) -> Option<PathBuf> {
        self.write_skill.clone()
    }

    fn share(&self) -> Option<crate::share::Store> {
        self.share.clone()
    }

    fn owner_language(&self) -> &'static str {
        self.language()
    }

    fn upload(&self) -> Option<std::sync::Arc<crate::upload::Uploads>> {
        self.upload.clone()
    }

    fn attachments(&self) -> Option<std::sync::Arc<crate::attach::Attachments>> {
        self.attachments.clone()
    }

    fn control(&self) -> Option<crate::control::Door> {
        self.control.clone()
    }

    fn consent(&self) -> Option<crate::consent::Place> {
        self.consent.clone()
    }
    fn desk_noticing(&self) -> Option<crate::consent::Place> {
        self.desk_noticing.clone()
    }
    fn privacy_light(&self) -> Option<crate::privacy_light::Place> {
        self.privacy_light.clone()
    }

    fn monitor(&self) -> Option<crate::monitor::Place> {
        self.monitor.clone()
    }

    fn apps(&self) -> Option<std::sync::Arc<crate::apps::Apps>> {
        self.apps.clone()
    }

    fn update_status(&self) -> Option<lamp_bus::Message> {
        self.latest(lamp_msgs::UpdateStatus::TOPIC)
    }

    fn update_events(&self) -> Option<PathBuf> {
        crate::update_events::kept_in()
    }

    fn check_update(&mut self, now: Instant, retry: Option<u64>) -> Result<(), String> {
        self.update_checks.ask(self.bus.as_ref(), now, retry)
    }

    fn update_now_page(&self) -> bool {
        self.update_page && self.update_checks.now()
    }

    fn ask_update_now(&mut self, now: Instant) -> Result<(), String> {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        self.update_checks.ask_now(self.bus.as_ref(), now, at)
    }

    fn walk_under_way(&self) -> bool {
        self.latest(lamp_msgs::OnboardingPending::TOPIC)
            .and_then(|message| message.parse::<lamp_msgs::OnboardingPending>().ok())
            .is_some_and(|pending| pending.walk)
    }

    fn engines_page(&self) -> bool {
        self.update_page && self.update_checks.engines()
    }

    fn install_engine(&mut self, engine: &str, now: Instant) -> Result<(), String> {
        self.update_checks
            .ask_install(self.bus.as_ref(), engine, now)
    }

    fn restart(&mut self) -> Result<Value, String> {
        let socket = self
            .restart
            .as_deref()
            .ok_or_else(|| crate::wire::not_here("system.reboot"))?;
        ask_power(socket, lamp_keeper::restart::REQUEST)
    }

    fn shut_down(&mut self) -> Result<Value, String> {
        let shutdown = self
            .shutdown
            .as_mut()
            .ok_or_else(|| crate::wire::not_here("system.shutdown"))?;
        if let Some((accepted, until)) = &shutdown.accepted
            && Instant::now() < *until
        {
            return Ok(accepted.clone());
        }
        let accepted = ask_power(&shutdown.socket, lamp_keeper::restart::SHUTDOWN_REQUEST)?;
        shutdown.accepted = Some((accepted.clone(), Instant::now() + YES_KEPT));
        Ok(accepted)
    }

    fn new_run(&mut self, now_ms: u64) -> String {
        self.texts.stream.new_run(now_ms)
    }

    fn send_text(&mut self, text: &ChatIn, now_ms: u64) -> Result<(), String> {
        // Skills' lines alone (#1685) take no text: as `answer`'s switch says.
        if !self.texts.on {
            return Err(crate::wire::not_here("chat.send"));
        }
        let bus = self.bus.as_ref().ok_or(crate::chat::NOBODY)?;
        // Listened for before the text goes, so no piece of its answer is
        // missed.
        if self.texts.output.is_none() {
            self.texts.output = Some(
                bus.subscribe_typed(ChatOut::TOPIC, SOURCE, ChatOut::TYPE)
                    .map_err(|_| crate::chat::NOBODY.to_owned())?,
            );
        }
        let input = match &mut self.texts.input {
            Some(input) => input,
            empty => empty.insert(
                bus.publisher_declared(ChatIn::TOPIC, &ChatIn::declaration(), SOURCE)
                    .map_err(|_| crate::chat::NOBODY.to_owned())?,
            ),
        };
        let published = input
            .publish_json(lamp_ipc::monotonic_us(), text)
            .map_err(|_| crate::chat::NOBODY.to_owned())?;
        // Nobody listening: the app is told at once, not after a minute.
        if published.delivered == 0 {
            return Err(crate::chat::NOBODY.to_owned());
        }
        self.texts.stream.acked(text, now_ms);
        Ok(())
    }

    fn unasked(&mut self, now_ms: u64, give: bool) -> crate::unasked::Heard {
        if !self.texts.on && !self.texts.skill_lines {
            return crate::unasked::Heard::default();
        }
        if self.texts.unasked.is_none()
            && let Some(bus) = self.bus.as_ref()
        {
            self.texts.unasked = bus
                .subscribe_typed(MessageOut::TOPIC, SOURCE, MessageOut::TYPE)
                .ok();
        }
        let mut heard = crate::unasked::Heard::default();
        let texts = &mut self.texts;
        if let Some(input) = texts.unasked.as_mut() {
            while let Ok(Some(message)) = input.recv(Duration::ZERO) {
                let Ok(out) = message.parse::<MessageOut>() else {
                    continue;
                };
                let header = &message.header;
                let stream = &mut texts.stream;
                let taken = texts.outbox.take(
                    (&header.source, &header.boot, header.seq),
                    &out,
                    now_ms,
                    |text| stream.unasked(text, now_ms),
                );
                heard.lines.extend(crate::unasked::dropped_line(
                    &crate::unasked::skill_of(&out.from),
                    &taken,
                ));
            }
        }
        if give {
            // Read now, as it goes on to the broker: a yes taken back while
            // the text waited on the bus names nobody (#2562).
            let known = texts.known_file.as_deref();
            heard.due = texts
                .outbox
                .due_checked(|named| lamp_msgs::known::still_tellable(known, named));
        } else {
            // The broker is away: what waits is held, with no name (#2562).
            texts.outbox.hold();
        }
        heard
            .lines
            .extend(texts.outbox.held_lines().into_iter().map(str::to_owned));
        heard
    }

    fn owe_unasked(&mut self, pieces: Vec<crate::unasked::Piece>) {
        self.texts.outbox.owe(pieces);
    }

    fn unasked_sent(&mut self) -> u64 {
        self.texts.outbox.sent()
    }

    fn devices_on(&self) -> bool {
        self.devices.is_some()
    }

    fn devices(&mut self, now_ms: u64, connected: bool) -> crate::devices::Polled {
        match (self.devices.as_mut(), self.bus.as_ref()) {
            (Some(link), Some(bus)) => link.poll(bus, now_ms, connected),
            _ => crate::devices::Polled::default(),
        }
    }

    fn devices_unsent(&mut self, req_id: &str) {
        if let Some(link) = self.devices.as_mut() {
            link.unsent(req_id);
        }
    }

    fn devices_down(&mut self, kind: &str, data: &Value, now_ms: u64) -> bool {
        match (self.devices.as_mut(), self.bus.as_ref()) {
            (Some(link), Some(bus)) => {
                link.down(bus, kind, data, now_ms);
                true
            }
            _ => false,
        }
    }

    fn chat_events(&mut self, now_ms: u64) -> Vec<Value> {
        // Skills' lines alone (#1685): `chat/out`, the answers and the
        // voice's task news, is never listened for.
        if !self.texts.on {
            return Vec::new();
        }
        // Task news comes with no text asked first: listened for from the
        // start.
        if self.texts.output.is_none()
            && let Some(bus) = self.bus.as_ref()
        {
            self.texts.output = bus
                .subscribe_typed(ChatOut::TOPIC, SOURCE, ChatOut::TYPE)
                .ok();
        }
        let mut sent = Vec::new();
        if let Some(output) = self.texts.output.as_mut() {
            while let Ok(Some(message)) = output.recv(Duration::ZERO) {
                if let Ok(out) = message.parse::<ChatOut>()
                    && out.check().is_ok()
                {
                    sent.extend(self.texts.stream.piece(&out, now_ms));
                }
            }
        }
        sent.extend(self.texts.stream.due(now_ms));
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn the_build_and_the_default_route_are_read_as_written() {
        assert_eq!(
            build(
                r#"{"installed":{"sequence":812,"commit":"460a1a1aa2b3c4d5e6f7"},"previous":null}"#
            ),
            "812+460a1a1aa2b3"
        );
        assert_eq!(build("{}"), "");
        assert_eq!(build("nonsense"), "");
        let route = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
            wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\n\
            wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n";
        assert_eq!(
            default_route(route),
            Some(("wlan0".into(), Ipv4Addr::new(192, 168, 1, 1)))
        );
        assert_eq!(default_route("Iface\tDestination\n"), None);
    }

    fn places(name: &str) -> (Places, PathBuf) {
        let root = PathBuf::from(format!("/tmp/lcl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["proc/sys/kernel", "proc/net", "sys/class/net/wlan0", "etc"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("proc/sys/kernel/hostname"), "lamp-7f72\n").unwrap();
        std::fs::write(root.join("proc/uptime"), "86400.52 1000.0\n").unwrap();
        std::fs::write(root.join("etc/timezone"), "Asia/Ho_Chi_Minh\n").unwrap();
        (
            Places {
                actions: root.join("call.sock"),
                proc: root.join("proc"),
                sys: root.join("sys"),
                etc: root.join("etc"),
                run: root.join("run"),
            },
            root,
        )
    }

    /// #3020: `recovery` while `lamp-setup recover` runs with its switch on,
    /// which keeps its file in its runtime folder; not otherwise.
    #[test]
    fn recovery_is_read_from_setups_file() {
        let (places, root) = places("recovery");
        let lamp = Real {
            places: places.clone(),
            bus: None,
            device_id: "d-42".into(),
            build: "812+460a1a1aa2b3".into(),
            wifi: Wifi::default(),
            ring: Ring::default(),
            texts: Texts::default(),
            reports: None,
            skills: None,
            changes: None,
            photos: None,
            faces: None,
            face_photos: None,
            schedule: None,
            update_page: false,
            update_checks: Default::default(),
            restart: None,
            guard: None,
            harness_sign_in: None,
            make_skill: None,
            write_skill: None,
            share: None,
            services: None,
            control: None,
            consent: None,
            desk_noticing: None,
            privacy_light: None,
            monitor: None,
            devices: None,
            apps: None,
            upload: None,
            attachments: None,
            shutdown: None,
        };
        assert!(!lamp.recovery());
        let on = places.run.join("lampos-setup-recover/on");
        std::fs::create_dir_all(on.parent().unwrap()).unwrap();
        std::fs::write(&on, "").unwrap();
        assert!(lamp.recovery());
        let _ = std::fs::remove_dir_all(root);
        assert_eq!(RECOVERY_ON, lamp_setup::recover::ON_FILE);
        assert_eq!(SHUTDOWN_ENVIRONMENT, lamp_setup::shutdown::SWITCH);
    }

    /// #2937: the reset the app is told, from the controls' pins: `hold`
    /// with a reset line, `none` without one (a lamp moved from V1), and
    /// nothing when the pins can't be read.
    #[test]
    fn the_reset_is_read_from_the_controls_pins() {
        let (places, root) = places("reset");
        let pins = places.etc.join("lampOS/controls/controls-pins.json");
        assert_eq!(reset_of(&pins), None);
        std::fs::create_dir_all(pins.parent().unwrap()).unwrap();
        std::fs::write(
            &pins,
            "{\"chip\":\"/dev/gpiochip0\",\"reset\":{\"name\":\"reset\",\"line\":100}}",
        )
        .unwrap();
        assert_eq!(reset_of(&pins), Some("hold"));
        std::fs::write(&pins, "{\"chip\":\"/dev/gpiochip0\",\"legacy_head\":true}").unwrap();
        assert_eq!(reset_of(&pins), Some("none"));
        std::fs::write(&pins, "[1]").unwrap();
        assert_eq!(reset_of(&pins), None);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The volume goes through `lamp-actions`' socket, in its own line
    /// protocol, and its answer is the app's numbers; with no executive
    /// running, a plain reason.
    #[test]
    fn the_volume_is_asked_of_lamp_actions_and_the_host_read_from_proc() {
        let (places, root) = places("vol");
        let listener = UnixListener::bind(&places.actions).unwrap();
        let serving = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                asked.push(serde_json::from_str::<Value>(&line).unwrap());
                let mut stream = stream;
                stream
                    .write_all(
                        b"{\"ok\":true,\"level\":{\"volume\":35,\"raw\":35,\"max_volume\":100}}\n",
                    )
                    .unwrap();
            }
            asked
        });
        let mut lamp = Real {
            places: places.clone(),
            bus: None,
            device_id: "d-42".into(),
            build: "812+460a1a1aa2b3".into(),
            wifi: Wifi::default(),
            ring: Ring::default(),
            texts: Texts::default(),
            reports: None,
            skills: None,
            changes: None,
            photos: None,
            faces: None,
            face_photos: None,
            schedule: None,
            update_page: false,
            update_checks: Default::default(),
            restart: None,
            guard: None,
            harness_sign_in: None,
            make_skill: None,
            write_skill: None,
            share: None,
            services: None,
            control: None,
            consent: None,
            desk_noticing: None,
            privacy_light: None,
            monitor: None,
            devices: None,
            apps: None,
            upload: None,
            attachments: None,
            shutdown: None,
        };
        let level = Volume {
            volume: 35,
            raw: 35,
            max_volume: 100,
        };
        assert_eq!(lamp.volume(), Ok(level));
        assert_eq!(lamp.set_volume(35), Ok(level));
        let asked = serving.join().unwrap();
        assert_eq!(
            asked[0],
            json!({"op": "call", "name": "volume_level", "args": {}})
        );
        assert_eq!(
            asked[1],
            json!({"op": "call", "name": "volume_to", "args": {"volume": 35}})
        );
        std::fs::remove_file(&places.actions).unwrap();
        assert_eq!(
            lamp.volume(),
            Err("the lamp's actions are not running".into())
        );
        let host = lamp.host();
        assert_eq!(
            host,
            json!({"hostname": "lamp-7f72", "device_id": "d-42", "device_name": "lamp-7f72",
                "uptime_seconds": 86400, "timezone": "Asia/Ho_Chi_Minh", "language": "en"})
        );
        // The lamp's name in the app, once the person gave it one (#1959):
        // only `device_name`; the host's own name stays.
        std::fs::create_dir_all(places.etc.join("lampOS/setup")).unwrap();
        std::fs::write(places.etc.join("lampOS/setup/display-name"), "Bàn học\n").unwrap();
        let host = lamp.host();
        assert_eq!(
            (&host["device_name"], &host["hostname"]),
            (&json!("Bàn học"), &json!("lamp-7f72"))
        );
        std::fs::write(places.etc.join("lampOS/setup/display-name"), "\n").unwrap();
        assert_eq!(lamp.host()["device_name"], "lamp-7f72");
        assert_eq!(lamp.versions()["build"], "812+460a1a1aa2b3");
        // The app's About reads `firmware` (Fourth on #1404).
        assert_eq!(lamp.versions()["firmware"], "812+460a1a1aa2b3");
        // No bus: the microphones are unknown, health not reporting.
        assert_eq!(
            lamp.mic(),
            Ok(Mic {
                muted: false,
                hw_switch_muted: None,
                available: false,
                muted_by: None,
                hears_name: false,
            })
        );
        assert!(lamp.health().is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    /// #4473: `host.language` is always said, `en` with no file (Mobile's
    /// ask 1), and `system.info` and `mic.get` are answered while the voice
    /// restarts after a new one (ask 2): neither asks the voice, only files
    /// and what the bus kept, so with the voice down on its bus both answer,
    /// the microphones as not available.
    #[test]
    fn system_info_and_the_mic_are_answered_with_the_voice_down() {
        let (places, root) = places("language");
        let bus_root = root.join("bus");
        std::fs::create_dir_all(&bus_root).unwrap();
        let mut lamp = Real {
            places: places.clone(),
            bus: Some(Bus::new(&bus_root).unwrap()),
            device_id: "d-42".into(),
            build: "812+460a1a1aa2b3".into(),
            wifi: Wifi::default(),
            ring: Ring::default(),
            texts: Texts::default(),
            reports: None,
            skills: None,
            changes: None,
            photos: None,
            faces: None,
            face_photos: None,
            schedule: None,
            update_page: false,
            update_checks: Default::default(),
            restart: None,
            guard: None,
            harness_sign_in: None,
            make_skill: None,
            write_skill: None,
            share: None,
            services: None,
            control: None,
            consent: None,
            desk_noticing: None,
            privacy_light: None,
            monitor: None,
            devices: None,
            apps: None,
            upload: None,
            attachments: None,
            shutdown: None,
        };
        let info = crate::answer::answer(&mut lamp, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(info["host"]["language"], "en");
        assert_eq!(info["host"]["timezone"], "Asia/Ho_Chi_Minh");
        let file = places.etc.join("lampOS/setup/language");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "ja\n").unwrap();
        let info = crate::answer::answer(&mut lamp, "system.info", &Value::Null)
            .unwrap()
            .unwrap();
        assert_eq!(info["host"]["language"], "ja");
        std::fs::write(&file, "de\n").unwrap();
        assert_eq!(lamp.host()["language"], "en");
        assert_eq!(
            crate::answer::answer(&mut lamp, "mic.get", &Value::Null),
            Ok(Some(
                json!({"muted": false, "hw_switch_muted": null, "available": false})
            ))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A stand-in ring on a bus of its own: it shows each light asked for on
    /// `light/command` (saying it on `light/state`, as the ring does, every
    /// 100 ms) and keeps each `light/request`, until `stop` is set.
    fn ring(
        bus: &Bus,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Vec<LightRequest>> {
        let mut asked = bus
            .subscribe_typed(Light::TOPICS[0], "ring", Light::TYPE)
            .unwrap();
        let mut requests = bus
            .subscribe_typed(LightRequest::TOPIC, "ring", LightRequest::TYPE)
            .unwrap();
        let mut state = bus
            .publisher_declared(Light::TOPICS[1], &Light::declaration(), "ring")
            .unwrap();
        std::thread::spawn(move || {
            let mut shown = crate::light::first();
            let mut kept = Vec::new();
            let mut said = Instant::now() - Duration::from_secs(1);
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                while let Ok(Some(message)) = requests.recv(Duration::ZERO) {
                    kept.push(message.parse::<LightRequest>().unwrap());
                }
                if let Ok(Some(message)) = asked.recv(Duration::from_millis(5)) {
                    shown = message.parse::<Light>().unwrap();
                    said = Instant::now() - Duration::from_secs(1);
                }
                if said.elapsed() >= Duration::from_millis(100) {
                    state
                        .publish_json(lamp_ipc::monotonic_us(), &shown)
                        .unwrap();
                    said = Instant::now();
                }
            }
            // One asked just before the light it went with, read together.
            while let Ok(Some(message)) = requests.recv(Duration::ZERO) {
                kept.push(message.parse::<LightRequest>().unwrap());
            }
            kept
        })
    }

    /// The first builder's 10:2x on #705: the app's Light row on the
    /// person's light. Saved, it is asked on `light/command` and read back
    /// from `light/state`; previewed, it is asked on `light/request` under
    /// the person's priority for ten seconds on the host's boot clock, and
    /// given back before a save. A lamp whose ring takes no previews says
    /// so, and a ring that does not show a light in time is said.
    #[test]
    fn the_persons_light_is_asked_of_the_ring_and_a_preview_lapses_or_is_given_back() {
        let (places, root) = places("light");
        std::fs::create_dir_all(places.proc.join("sys/kernel/random")).unwrap();
        std::fs::write(places.proc.join("sys/kernel/random/boot_id"), "boot-test\n").unwrap();
        let bus_root = root.join("bus");
        std::fs::create_dir_all(&bus_root).unwrap();
        let mut lamp = Real {
            places,
            bus: Some(Bus::new(&bus_root).unwrap()),
            device_id: "d-42".into(),
            build: Running::default(),
            wifi: Wifi::default(),
            ring: Ring::default(),
            texts: Texts::default(),
            reports: None,
            skills: None,
            changes: None,
            photos: None,
            faces: None,
            face_photos: None,
            schedule: None,
            update_page: false,
            update_checks: Default::default(),
            restart: None,
            guard: None,
            harness_sign_in: None,
            make_skill: None,
            write_skill: None,
            share: None,
            services: None,
            control: None,
            consent: None,
            desk_noticing: None,
            privacy_light: None,
            monitor: None,
            devices: None,
            apps: None,
            upload: None,
            attachments: None,
            shutdown: None,
        };
        let blue = Light::new(true, "blue", 3).unwrap();
        // No ring yet.
        assert_eq!(lamp.light(), Err(NO_RING.to_owned()));
        assert_eq!(
            lamp.preview_light(&blue),
            Err("this lamp's light takes no previews".to_owned())
        );
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ringing = ring(&Bus::new(&bus_root).unwrap(), stop.clone());
        let began = Instant::now();
        while lamp.light().is_err() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(lamp.light(), Ok(crate::light::first()));
        let pink = Light::new(true, "pink", 1).unwrap();
        let before = lamp_ipc::monotonic_us();
        assert_eq!(lamp.preview_light(&pink), Ok(()));
        let after = lamp_ipc::monotonic_us();
        assert_eq!(lamp.set_light(&blue), Ok(blue.clone()));
        assert_eq!(lamp.light(), Ok(blue.clone()));
        let saved = Instant::now();
        let dropped = Light::new(true, "red", 2).unwrap();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let requests = ringing.join().unwrap();
        // A ring that has stopped shows nothing asked of it: said in time.
        assert!(lamp.set_light(&dropped).is_err());
        assert!(saved.elapsed() < SHOWN_WITHIN + Duration::from_millis(500));
        assert_eq!(requests.len(), 2, "{requests:?}");
        let (shown, given_back) = (&requests[0], &requests[1]);
        assert_eq!(shown.light, pink);
        assert_eq!(given_back.light, pink);
        for request in &requests {
            assert_eq!(request.claim.source, "cloud");
            assert_eq!(request.claim.priority, PREVIEW_PRIORITY);
            assert_eq!(request.claim.clock_id, "boot-test");
        }
        let holds = PREVIEW_HOLDS.as_micros() as u64;
        assert!((before + holds..=after + holds).contains(&shown.claim.until_us));
        assert!(given_back.claim.until_us < lamp_ipc::monotonic_us());
        let _ = std::fs::remove_dir_all(root);
    }

    /// A stand-in `iw`: a script in a folder of its own that says `said`
    /// after `sleep` seconds.
    fn fake_iw(name: &str, said: &str, sleep: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("lamp-cloud-iw-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("iw");
        std::fs::write(&path, format!("#!/bin/sh\nsleep {sleep}\necho '{said}'\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Fourth on #1404: `iw` is asked within a bound, so a hung one cannot
    /// hold the runtime that drives the keepalive; it is killed, the name is
    /// empty, and nothing is asked again until the kept minute ends.
    #[test]
    fn the_wifis_name_is_asked_within_a_bound_and_kept_a_minute() {
        // An answering `iw` is given far more than the bound, so a loaded
        // machine starting the stand-in's shell slowly never fails it (El on
        // #1423: one unexplained failure in 27 runs on a busy Mac).
        let roomy = Duration::from_secs(10);
        let answering = fake_iw("answering", "\tSSID: Example Home", "0");
        assert_eq!(
            ssid(&answering, "wlan0", roomy).ok().unwrap(),
            "Example Home"
        );
        let hung = fake_iw("hung", "\tSSID: Never", "5");
        let began = Instant::now();
        let said = ssid(&hung, "wlan0", IW_WITHIN);
        assert!(said.as_ref().is_err() || said.as_ref().is_ok_and(String::is_empty));
        if let Err(mut killed) = said {
            let _ = killed.wait();
        }
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(
            ssid(Path::new("/nonexistent/iw"), "wlan0", IW_WITHIN)
                .ok()
                .unwrap(),
            ""
        );
        // Kept a minute per interface: a hung `iw` is not asked again then.
        let mut wifi = Wifi {
            program: answering.clone(),
            within: roomy,
            ..Wifi::default()
        };
        let now = Instant::now();
        assert_eq!(wifi.ssid("wlan0", now), "Example Home");
        wifi.program = hung.clone();
        // The bound itself is shown above: here only that the name is
        // empty, at a test's 50 ms, not 500 (#1806).
        wifi.within = Duration::from_millis(50);
        // Kept: the hung `iw`, asked, would have said nothing.
        assert_eq!(
            wifi.ssid("wlan0", now + SSID_KEPT - Duration::from_secs(1)),
            "Example Home"
        );
        assert_eq!(wifi.ssid("wlan0", now + SSID_KEPT), "");
        // The killed stand-in is reaped at an ask once it is gone, and no
        // other is started while it is there: asked until it answers, not
        // after a fixed 200 ms (#1806).
        wifi.program = answering.clone();
        wifi.within = roomy;
        // Well short of the stand-in's own `sleep 5`, so one never killed
        // fails here.
        let until = Instant::now() + Duration::from_secs(2);
        while wifi.ssid("wlan1", now + SSID_KEPT).is_empty() {
            assert!(Instant::now() < until, "the killed stand-in never went");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(wifi.stuck.is_none());
        for path in [answering, hung] {
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        }
    }

    /// The reviewer on #1423: after the kill, `ssid()` looks for the child
    /// for `KILL_GONE_WITHIN` and no longer. One still there (a `sleep 30`
    /// never killed stands for an `iw` asleep in the driver) is handed back
    /// in about that time, not waited for; one gone is reaped.
    #[test]
    fn a_child_still_there_after_the_kill_is_handed_back_not_waited_for() {
        let living = Command::new("sleep").arg("30").spawn().unwrap();
        let began = Instant::now();
        let mut living = gone_within(living, KILL_GONE_WITHIN).unwrap_err();
        let took = began.elapsed();
        assert!(
            took >= KILL_GONE_WITHIN && took < Duration::from_millis(500),
            "{took:?}"
        );
        assert!(matches!(living.try_wait(), Ok(None)));
        living.kill().unwrap();
        assert_eq!(gone_within(living, Duration::from_secs(5)).ok(), Some(()));
    }

    /// The reviewer on #1423: an `iw` asleep in the driver outlives its
    /// kill. It is never waited for: while it is there the name is empty at
    /// once and no other `iw` is started, and once it is gone it is reaped
    /// and `iw` is asked again. (No process here can ignore a kill, so one
    /// left running stands for it.)
    #[test]
    fn a_killed_iw_that_will_not_die_is_never_waited_for() {
        let answering = fake_iw("after-stuck", "\tSSID: Example Home", "0");
        let mut wifi = Wifi {
            program: answering.clone(),
            within: Duration::from_secs(10),
            ..Wifi::default()
        };
        wifi.stuck = Some(Command::new("sleep").arg("30").spawn().unwrap());
        let now = Instant::now();
        let began = Instant::now();
        // Not kept, not asked: empty at once, the stuck one still there.
        assert_eq!(wifi.ssid("wlan0", now), "");
        assert!(
            began.elapsed() < Duration::from_millis(100),
            "{:?}",
            began.elapsed()
        );
        assert!(wifi.stuck.is_some());
        // Gone: reaped, and `iw` is asked again.
        wifi.stuck.as_mut().unwrap().kill().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            wifi.ssid("wlan0", now + Duration::from_secs(1)),
            "Example Home"
        );
        assert!(wifi.stuck.is_none());
        std::fs::remove_dir_all(answering.parent().unwrap()).unwrap();
    }

    /// #8874: until lamp-update says a build, and whenever what it says
    /// cannot be read, the identity names the build lamp-cloud started with.
    #[test]
    fn the_identity_names_the_started_build_until_a_readable_status() {
        let (places, root) = places("started-build");
        let dir = tempfile::tempdir().unwrap();
        let bus = Bus::new(dir.path()).unwrap();
        let lamp = bare(places, Some(bus.clone()), "812+460a1a1aa2b3");
        assert_eq!(lamp.identity().version, "812+460a1a1aa2b3");
        let mut says = bus
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        for unreadable in [
            json!({"running": null, "now": "idle", "last": null}),
            json!({"running": {"sequence": 813}, "now": "idle", "last": null}),
            json!({"running": {"sequence": "813", "commit": "9f00aa11bb22cc33"}, "now": "idle", "last": null}),
            json!({"running": {"sequence": 813, "commit": ""}, "now": "idle", "last": null}),
            json!({"running": {"sequence": 813, "commit": "9f00aa11bb22cc33"}, "now": "elsewhere", "last": null}),
            json!("nonsense"),
        ] {
            says.publish_json(lamp_ipc::monotonic_us(), &unreadable)
                .unwrap();
            assert_eq!(lamp.identity().version, "812+460a1a1aa2b3", "{unreadable}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// #9608: the app's air readout from the newest `air/state`, in V1's
    /// shape; before any reading, V1's snapshot with every value null (a
    /// lamp with no sensor answers V1's `environment capability not
    /// declared` instead: `crate::air::NO_SENSOR`, tested in `air.rs`).
    #[test]
    fn the_apps_air_readout_is_the_newest_air_state_in_v1s_shape() {
        let (places, root) = places("air-readout");
        let dir = tempfile::tempdir().unwrap();
        let bus = Bus::new(dir.path()).unwrap();
        let mut lamp = bare(places, Some(bus.clone()), "812+460a1a1aa2b3");
        let asked = |lamp: &mut Real| {
            crate::answer::answer(lamp, "environment.status", &Value::Null)
                .unwrap()
                .unwrap()
        };
        let before = asked(&mut lamp);
        assert_eq!(before["state"], "starting", "{before}");
        assert_eq!(before["sample"]["co2_ppm"], Value::Null);
        bus.publisher_declared(
            lamp_msgs::AirState::TOPIC,
            &lamp_msgs::AirState::declaration(),
            "air",
        )
        .unwrap()
        .publish_json(
            lamp_ipc::monotonic_us(),
            &json!({"pm1_0": 6.1, "pm2_5": 12.3, "pm4_0": 14.0, "pm10": 15.2, "humidity": 38.4,
                "temperature": 33.9, "co2_ppm": 812, "feel": "fine"}),
        )
        .unwrap();
        let now = asked(&mut lamp);
        assert_eq!(now["state"], "ready", "{now}");
        assert_eq!(now["stale"], false);
        assert_eq!(now["sample"]["pm2_5_ug_m3"], 12.3);
        assert_eq!(now["sample"]["co2_ppm"], 812.0);
        assert!(now["age_s"].as_f64().is_some_and(|age| age < 15.0), "{now}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// #8884: the app's About (`firmware`, and `build` beside it) names the
    /// build the lamp runs now, said as the ping says it, not the one
    /// lamp-cloud started with.
    #[test]
    fn the_apps_versions_name_the_build_the_lamp_runs_now() {
        let (places, root) = places("versions-now");
        let dir = tempfile::tempdir().unwrap();
        let bus = Bus::new(dir.path()).unwrap();
        let mut lamp = bare(places, Some(bus.clone()), "812+460a1a1aa2b3");
        assert_eq!(lamp.versions()["firmware"], "812+460a1a1aa2b3");
        bus.publisher_declared(
            lamp_msgs::UpdateStatus::TOPIC,
            &lamp_msgs::UpdateStatus::declaration(),
            "update",
        )
        .unwrap()
        .publish_json(
            lamp_ipc::monotonic_us(),
            &json!({"running": {"sequence": 813, "commit": "9f00aa11bb22cc33dd44"}, "now": "idle", "last": null}),
        )
        .unwrap();
        let versions = lamp.versions();
        assert_eq!(versions["firmware"], "813+9f00aa11bb22", "{versions}");
        assert_eq!(versions["build"], "813+9f00aa11bb22", "{versions}");
        assert_eq!(versions["build"], lamp.identity().version.as_str());
        let _ = std::fs::remove_dir_all(root);
    }

    /// #8884: a status said in another boot is never taken: the build
    /// lamp-cloud started with is said until lamp-update says one in this
    /// boot.
    #[test]
    fn a_status_from_another_boot_is_not_the_running_build() {
        let (places, root) = places("other-boot");
        let dir = tempfile::tempdir().unwrap();
        let before = Bus::new(dir.path()).unwrap().boot_id(Some("boot-a"));
        let mut says = before
            .publisher_declared(
                lamp_msgs::UpdateStatus::TOPIC,
                &lamp_msgs::UpdateStatus::declaration(),
                "update",
            )
            .unwrap();
        assert!(says.stamp_monotonic_clock());
        says.publish_json(
            lamp_ipc::monotonic_us(),
            &json!({"running": {"sequence": 813, "commit": "9f00aa11bb22cc33dd44"}, "now": "idle", "last": null}),
        )
        .unwrap();
        let now = Bus::new(dir.path()).unwrap().boot_id(Some("boot-b"));
        let lamp = bare(places, Some(now), "812+460a1a1aa2b3");
        assert_eq!(lamp.identity().version, "812+460a1a1aa2b3");
        let _ = std::fs::remove_dir_all(root);
    }
}
