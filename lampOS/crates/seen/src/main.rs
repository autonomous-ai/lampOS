//! `lamp-seen serve`: the "no frames" gate on the bus and, given a frame
//! socket, the camera's frame client behind the ring's mark (#6543). Given
//! the account too, activity's bursts go to the perception service (phase
//! 2); else each copy is dropped. The sitting's timers go out on
//! `humans/doing`, and each new sighting on `humans/doing_seen`. The opt-in
//! is said back once when it turns on and once when it turns off, and a
//! forget turns it off; the kept yes is only read, never written. With
//! `LAMP_SEEN_POSTURE=on` and the account too, one frame every 30 s goes to
//! the pose model and `humans/posture` is said while someone sits (phase 3).
//! Off unless `LAMP_SEEN_ACTIVITY=on`: off, it idles until stopped and
//! touches nothing (no bus, no file, no socket). With
//! `LAMP_SEEN_FROM_TOPIC=on` too, every frame comes from the eyes'
//! `camera/image` ([`lamp_seen::topic`]) and the frame link is never read or
//! connected to.
//!
//! `lamp-seen frame-link`, run by the product unit before `serve`, keeps
//! the frame link's two boots for the eyes and this part
//! ([`lamp_seen::link`]): made once with the switch on, removed with it off.
use lamp_bus::{Bus, Publisher, Subscriber};
use lamp_camera::frames::FrameMeta;
use lamp_camera::frames::{FrameClient, Role};
use lamp_msgs::{
    Diagnostic, DoingSeen, ExpressionState, Faces, HumanDoing, HumanDoingMore, HumanPosture, Level,
    MemoryForgot, MicrophonePrivacy, RoomActivity, RoomPresence, StoodUp,
};
use lamp_seen::{
    BUS_NAME, ENVIRONMENT, HEALTH_NAME,
    activity::{self, Activity},
    burst::Pace,
    endpoint::Endpoint,
    frames::{self, Drained, Sink, Source, Taker},
    gate, hold, keep, link,
    mark::{BusRing, Marked},
    opt_in,
    opt_in::Reader as _,
    outlet::Outlet,
    pose::{self, Pose},
    said_back::{self, SaidBack, SayService},
    sitting::BREAK_IS_STANDING,
    switched_on,
    topic::{self, FromTopic, Lineage},
    watch::Readings,
};
use lamp_turn_owner::BootId;
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: lamp-seen serve [--bus-root ABSOLUTE_PATH] [--opt-in-folder ABSOLUTE_PATH] [--state-folder ABSOLUTE_PATH] [--say-socket ABSOLUTE_PATH] [--frames-socket ABSOLUTE_PATH --own-boot HEX32 --controller-boot HEX32 | --frame-link-file ABSOLUTE_PATH] [--account ABSOLUTE_PATH --key ABSOLUTE_PATH [--public-key-file ABSOLUTE_PATH]] [--run-for-ms N]\n       lamp-seen frame-link [--file ABSOLUTE_PATH] [--socket ABSOLUTE_PATH]\n\nOff unless LAMP_SEEN_ACTIVITY=on: off, it idles and touches nothing. On, it reads the bus\n(voice/privacy, room/presence, humans/faces/tracked, expression/state,\nmemory/forgot, room/activity, room/stood_up) and the owner's opt-in (seen-activity.json in\n--opt-in-folder, default /var/lib/lampOS/consent, read again every 2 s and never written),\nsays on diagnostics whether a frame may be asked for, and says the sitting's timers on humans/doing every 30 s\nwhile someone sits at the desk (no stranger check). With --frames-socket it is the camera frame\nlink's perception consumer (or, with --frame-link-file, the link and boots that file keeps):\na frame asked for only while the gate is open and once the ring\nsaid it drew its mark (light/mark, light/mark_drawn). With --account (setup's\nbackend.json) and --key (the account key) too, one burst of 8 frames a minute (or the cloud's seen_clip, 15-60 s, with LAMP_SEEN_BURST_15S=on) goes to the\nperception service's activity socket, encrypted, on a socket closed after each burst, and\nwhat was seen goes on humans/doing and humans/doing_seen (#6543 phase 2); without them each\ncopy is dropped at once. No frame is asked for before the on line for the kept yes has\nbegun. The opt-in is said back once each way, on and off (a forget included; an on line not\nbegun is withdrawn), through the voice's say service\n(--say-socket, LAMP_SAY_SOCKET or /run/lampos-say/say.sock), and what was said back is\nkept in --state-folder (default /var/lib/lampos-seen). memory/forgot turns the opt-in off\nuntil the voice removes the kept yes or a later yes is given. With LAMP_SEEN_POSTURE=on and the account too, one frame every 30 s goes, encrypted,\nto the pose model on a socket closed after it, and humans/posture is said every 30 s while\nsomeone sits (#6543 phase 3).\n\nframe-link: with LAMP_SEEN_ACTIVITY=on, keeps in --file (/run/lampos-seen/frame-link.env)\ntwo new boots from /dev/urandom, made once, as LAMP_EYES_FRAME_LINK=--frame-link SOCKET\n--frame-link-controller HEX32 --frame-link-reader HEX32 and LAMP_EYES_VISITS=--visits on\n(humans/familiar, kept as it was) for lamp-eyes.service, the socket\n--socket (/run/lampos-eyes-frames/camera.frames); off, removes the file.\n\nWith LAMP_SEEN_FROM_TOPIC=on, serve takes every frame from camera/image (the eyes'\n/run/lampos-eyes/camera.jpg) while the gate is open, and never reads or connects to a frame link:\n--frames-socket and --frame-link-file are not used, and --account needs neither.";

/// One step of the loop.
const TICK: Duration = Duration::from_millis(100);
/// Messages read from one topic in one step at most.
const DRAIN: usize = 64;
/// How often `diagnostics` is said.
const HEALTH_EVERY: Duration = Duration::from_secs(1);

struct Config {
    bus_root: PathBuf,
    opt_in_folder: PathBuf,
    state_folder: PathBuf,
    say_socket: PathBuf,
    frames: Option<(PathBuf, BootId, BootId)>,
    /// The frame link's file ([`link::FILE`]), read at start for the
    /// socket and the boots instead of `frames`.
    frame_link_file: Option<PathBuf>,
    /// Setup's `backend.json`, the account key, and the server's public
    /// key if given ahead.
    account: Option<(PathBuf, PathBuf, Option<PathBuf>)>,
    run_for: Option<Duration>,
    /// `LAMP_SEEN_FROM_TOPIC=on`: every frame from `camera/image`.
    from_topic: bool,
}

fn absolute(value: Option<String>, flag: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value.ok_or(format!("{flag} needs an absolute path"))?);
    if !path.is_absolute() {
        return Err(format!("{flag} needs an absolute path"));
    }
    Ok(path)
}

fn boot(value: Option<String>, flag: &str) -> Result<BootId, String> {
    let value = value.ok_or(format!("{flag} needs 32 hex digits"))?;
    if value.len() != 32 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{flag} needs 32 hex digits"));
    }
    link::parse_boot(&value).ok_or(format!("{flag} is not a boot"))
}

/// `lamp-seen frame-link`'s file and socket.
#[derive(Debug, PartialEq, Eq)]
struct FrameLink {
    file: PathBuf,
    socket: PathBuf,
}

fn parse_frame_link(mut args: impl Iterator<Item = String>) -> Result<FrameLink, String> {
    let mut file = PathBuf::from(link::FILE);
    let mut socket = PathBuf::from(link::SOCKET);
    let mut seen = std::collections::BTreeSet::new();
    while let Some(flag) = args.next() {
        if !seen.insert(flag.clone()) {
            return Err(format!("{flag} given twice"));
        }
        match flag.as_str() {
            "--file" => file = absolute(args.next(), &flag)?,
            "--socket" => socket = absolute(args.next(), &flag)?,
            _ => return Err(USAGE.into()),
        }
    }
    Ok(FrameLink { file, socket })
}

/// `serve`'s line; `from_topic` (`LAMP_SEEN_FROM_TOPIC=on`) lets `--account`
/// go without a frame link, since the frames come from `camera/image`.
fn parse(mut args: impl Iterator<Item = String>, from_topic: bool) -> Result<Config, String> {
    if args.next().as_deref() != Some("serve") {
        return Err(USAGE.into());
    }
    let mut bus_root = PathBuf::from(lamp_bus::DEFAULT_ROOT);
    let mut opt_in_folder = PathBuf::from(lamp_msgs::consent::FOLDER);
    let mut state_folder = PathBuf::from(opt_in::STATE_FOLDER);
    let mut frame_link_file = None;
    let mut say_socket = std::env::var_os("LAMP_SAY_SOCKET")
        .map_or_else(|| PathBuf::from(SayService::DEFAULT_SOCKET), PathBuf::from);
    let (mut socket, mut own, mut controller, mut run_for) = (None, None, None, None);
    let (mut account, mut key, mut public_key) = (None, None, None);
    let mut seen = std::collections::BTreeSet::new();
    while let Some(flag) = args.next() {
        if !seen.insert(flag.clone()) {
            return Err(format!("{flag} given twice"));
        }
        match flag.as_str() {
            "--bus-root" => bus_root = absolute(args.next(), &flag)?,
            "--opt-in-folder" => opt_in_folder = absolute(args.next(), &flag)?,
            "--state-folder" => state_folder = absolute(args.next(), &flag)?,
            "--frame-link-file" => frame_link_file = Some(absolute(args.next(), &flag)?),
            "--say-socket" => say_socket = absolute(args.next(), &flag)?,
            "--frames-socket" => socket = Some(absolute(args.next(), &flag)?),
            "--own-boot" => own = Some(boot(args.next(), &flag)?),
            "--controller-boot" => controller = Some(boot(args.next(), &flag)?),
            "--account" => account = Some(absolute(args.next(), &flag)?),
            "--key" => key = Some(absolute(args.next(), &flag)?),
            "--public-key-file" => public_key = Some(absolute(args.next(), &flag)?),
            "--run-for-ms" => {
                let ms: u64 = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .filter(|ms| (1..=86_400_000).contains(ms))
                    .ok_or("--run-for-ms needs 1..86400000")?;
                run_for = Some(Duration::from_millis(ms));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let frames = match (socket, own, controller) {
        (None, None, None) => None,
        (Some(socket), Some(own), Some(controller)) => Some((socket, own, controller)),
        _ => return Err("--frames-socket needs --own-boot and --controller-boot".into()),
    };
    if frames.is_some() && frame_link_file.is_some() {
        return Err("--frames-socket and --frame-link-file are two ways to one link".into());
    }
    let account = match (account, key, public_key) {
        (None, None, None) => None,
        (Some(_), Some(_), _) if frames.is_none() && frame_link_file.is_none() && !from_topic => {
            return Err(
                "--account needs --frames-socket or --frame-link-file: nothing to send".into(),
            );
        }
        (Some(account), Some(key), public_key) => Some((account, key, public_key)),
        _ => return Err("--account and --key go together".into()),
    };
    Ok(Config {
        bus_root,
        opt_in_folder,
        state_folder,
        say_socket,
        frames,
        frame_link_file,
        account,
        run_for,
        from_topic,
    })
}

fn monotonic_us() -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let seconds = u64::try_from(now.tv_sec).unwrap_or(0);
    let nanos = u64::try_from(now.tv_nsec).unwrap_or(0);
    seconds
        .saturating_mul(1_000_000)
        .saturating_add(nanos / 1_000)
}

fn unix_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The newest message of `subscriber` that parses as `T`, reading at most
/// [`DRAIN`].
fn newest<T: serde::de::DeserializeOwned>(subscriber: &mut Subscriber) -> Option<T> {
    let mut newest = None;
    for _ in 0..DRAIN {
        match subscriber.recv(Duration::ZERO) {
            Ok(Some(message)) => {
                if let Ok(value) = message.parse::<T>() {
                    newest = Some(value);
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    let _ = subscriber.notices();
    newest
}

/// Whether any `memory/forgot` came, reading at most [`DRAIN`].
fn forgot(subscriber: &mut Subscriber) -> bool {
    let mut any = false;
    for _ in 0..DRAIN {
        match subscriber.recv(Duration::ZERO) {
            Ok(Some(message)) => {
                any |= message
                    .parse::<MemoryForgot>()
                    .is_ok_and(|forgot| forgot.check().is_ok());
            }
            Ok(None) | Err(_) => break,
        }
    }
    let _ = subscriber.notices();
    any
}

struct Inputs {
    privacy: Subscriber,
    presence: Subscriber,
    faces: Subscriber,
    expression: Subscriber,
    forgot: Subscriber,
    activity: Subscriber,
    stood_up: Subscriber,
    /// `room/activity`'s sitting length and when it was read.
    sitting_s: Option<(u32, u64)>,
}

/// What came in one step besides the gate's readings.
#[derive(Default)]
struct Came {
    forgot: bool,
    stood_up: bool,
}

impl Inputs {
    fn subscribe(bus: &Bus) -> io::Result<Self> {
        let typed = |topic, type_name| bus.subscribe_typed(topic, BUS_NAME, type_name);
        Ok(Self {
            privacy: typed(MicrophonePrivacy::TOPIC, MicrophonePrivacy::TYPE)?,
            presence: typed(RoomPresence::TOPIC, RoomPresence::TYPE)?,
            faces: typed(Faces::TOPIC, Faces::TYPE)?,
            expression: typed(ExpressionState::TOPIC, ExpressionState::TYPE)?,
            forgot: typed(MemoryForgot::TOPIC, MemoryForgot::TYPE)?,
            activity: typed(RoomActivity::TOPIC, RoomActivity::TYPE)?,
            stood_up: typed(StoodUp::TOPIC, StoodUp::TYPE)?,
            sitting_s: None,
        })
    }

    /// When this sitting began, as `room/activity` counts it (a gap under
    /// two minutes forgiven), if it said so lately; else `now_us`.
    fn arrived_us(&self, now_us: u64) -> u64 {
        let fresh = RoomActivity::LASTS.as_micros() as u64;
        match self.sitting_s {
            Some((sitting_s, at)) if now_us.saturating_sub(at) <= fresh => {
                now_us.saturating_sub(u64::from(sitting_s).saturating_mul(1_000_000))
            }
            _ => now_us,
        }
    }

    /// Read what came into `readings`.
    fn read(&mut self, readings: &mut Readings) -> Came {
        let now = monotonic_us();
        if let Some(lease) = newest::<MicrophonePrivacy>(&mut self.privacy) {
            readings.privacy(&lease, now);
        }
        if let Some(presence) = newest::<RoomPresence>(&mut self.presence) {
            readings.presence(&presence, now);
        }
        if let Some(faces) = newest::<Faces>(&mut self.faces) {
            readings.faces(&faces, now);
        }
        if let Some(state) = newest::<ExpressionState>(&mut self.expression) {
            readings.expression(&state, now);
        }
        if let Some(activity) = newest::<RoomActivity>(&mut self.activity) {
            self.sitting_s = Some((activity.sitting_s, now));
        }
        Came {
            forgot: forgot(&mut self.forgot),
            stood_up: newest::<StoodUp>(&mut self.stood_up).is_some(),
        }
    }
}

/// The boot's id, the clock the ring's marks are on; empty, and so no mark
/// and no frame, where it can't be read.
fn boot_clock_id() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|id| id.trim().to_owned())
        .unwrap_or_default()
}

/// "on" or "off", for the journal.
fn said_word(said: opt_in::Said) -> &'static str {
    match said {
        opt_in::Said::On { .. } => "on",
        opt_in::Said::Off => "off",
    }
}

/// Where the frames come from: the eyes' frame link, read on a thread of its
/// own, or, with `LAMP_SEEN_FROM_TOPIC=on`, `camera/image`.
enum Eyes {
    Link(Drained<FrameClient>),
    Topic(Box<FromTopic>),
}

impl Source for Eyes {
    fn connected(&self) -> bool {
        match self {
            Eyes::Link(link) => link.connected(),
            Eyes::Topic(topic) => topic.connected(),
        }
    }
    fn connect(&mut self) -> io::Result<bool> {
        match self {
            Eyes::Link(link) => link.connect(),
            Eyes::Topic(topic) => topic.connect(),
        }
    }
    fn outstanding(&self) -> Option<u64> {
        match self {
            Eyes::Link(link) => link.outstanding(),
            Eyes::Topic(topic) => topic.outstanding(),
        }
    }
    fn request(&mut self, max_age_us: u32) -> io::Result<u64> {
        match self {
            Eyes::Link(link) => link.request(max_age_us),
            Eyes::Topic(topic) => topic.request(max_age_us),
        }
    }
    fn poll(&mut self, jpeg: &mut Vec<u8>) -> io::Result<Option<FrameMeta>> {
        match self {
            Eyes::Link(link) => link.poll(jpeg),
            Eyes::Topic(topic) => topic.poll(jpeg),
        }
    }
    fn disconnect(&mut self) {
        match self {
            Eyes::Link(link) => link.disconnect(),
            Eyes::Topic(topic) => topic.disconnect(),
        }
    }
}

type Frames = (Taker<Eyes>, Marked<BusRing, Outlet>);

/// Where `serve` takes its frames from.
#[derive(Debug, PartialEq, Eq)]
enum Feed {
    /// `camera/image` (`LAMP_SEEN_FROM_TOPIC=on`).
    Topic,
    /// The frame link: its socket, this part's boot and the controller's.
    Link(PathBuf, BootId, BootId),
    /// No frame is asked for.
    None,
}

/// The frames' feed. With `from_topic`, `camera/image`, and the frame link
/// given (`--frames-socket`, or the file `--frame-link-file` names) is never
/// read or used. Without it, as before: the link given, or the one `read`
/// finds in its file.
fn feed(
    from_topic: bool,
    frames: Option<(PathBuf, BootId, BootId)>,
    frame_link_file: Option<&Path>,
    read: impl FnOnce(&Path) -> io::Result<Option<link::Link>>,
) -> Feed {
    if from_topic {
        if frames.is_some() || frame_link_file.is_some() {
            eprintln!(
                "lamp-seen: {}=on: the frame link given is not read or used",
                topic::ENVIRONMENT
            );
        }
        return Feed::Topic;
    }
    // The product's link: the socket and boots `lamp-seen frame-link` kept
    // for the eyes and this part.
    let from_file = match frame_link_file.map(read) {
        None => None,
        Some(Ok(Some(link))) => {
            eprintln!("lamp-seen: the frame link is {}", link.socket.display());
            Some((link.socket, link.reader, link.controller))
        }
        Some(Ok(None)) => {
            eprintln!("lamp-seen: no frame link kept: no frame is asked for");
            None
        }
        Some(Err(error)) => {
            eprintln!(
                "lamp-seen: the frame link could not be read ({error}): no frame is asked for"
            );
            None
        }
    };
    match frames.or(from_file) {
        Some((socket, own, controller)) => Feed::Link(socket, own, controller),
        None => Feed::None,
    }
}

fn health(
    publisher: &mut Publisher,
    gate: Result<(), gate::Closed>,
    frames: Option<&Frames>,
    lineage: Option<&Lineage>,
) {
    let activity = frames.and_then(|(_, marked)| marked.inner().activity.as_deref());
    let posture = frames.and_then(|(_, marked)| marked.inner().pose.as_deref());
    let warn = activity.is_some_and(|activity| activity.retreat().warn())
        || posture.is_some_and(|pose| pose.warn());
    let mut diagnostic = Diagnostic::new(
        if warn { Level::Warn } else { Level::Ok },
        HEALTH_NAME,
        if warn {
            "the perception service is busy or unreachable: its frames are held back"
        } else {
            ""
        },
    )
    .with(
        "gate",
        gate.map_or_else(|closed| closed.as_str(), |()| "open"),
    );
    diagnostic = match activity {
        None => diagnostic.with("sends", "none"),
        Some(activity) => {
            let counts = activity.counts();
            // Posture runs only beside activity: `activity+pose` with it.
            let sends = if posture.is_some() {
                "activity+pose"
            } else {
                "activity"
            };
            diagnostic
                .with("sends", sends)
                .with("bursts", counts.bursts)
                .with("answered", counts.answered)
                .with("busy", counts.busy)
                .with("failed", counts.failed)
                .with("aborted", counts.aborted)
                .with("frames_sent", counts.frames)
                .with("frames_wiped", activity.wiped())
                .with("wrong_frame", counts.wrong_frame)
                .with(
                    "last_failure",
                    activity
                        .last_failure()
                        .map_or("none", |failure| failure.as_str()),
                )
        }
    };
    if let Some(pose) = posture {
        let counts = pose.counts();
        let now = monotonic_us();
        diagnostic = diagnostic
            .with("pose", pose.state(now))
            .with("pose_sent", counts.sent)
            .with("pose_answered", counts.answered)
            .with("pose_no_body", counts.no_body)
            .with("pose_busy", counts.busy)
            .with("pose_failed", counts.failed)
            .with("pose_cancelled", counts.cancelled)
            .with("pose_samples", pose.samples())
            .with("pose_wrong_frame", counts.wrong_frame)
            .with(
                "pose_last_failure",
                pose.last_failure()
                    .map_or("none", |failure| failure.as_str()),
            );
    }
    diagnostic = match frames {
        None => diagnostic.with("frames", "no frame socket"),
        Some((taker, marked)) => {
            let counts = taker.counts();
            let marks = marked.counts();
            diagnostic
                .with("requested", counts.requested)
                .with("handed", counts.handed)
                .with("grant_changed", counts.grant_changed)
                .with("lost", counts.lost)
                .with("marks_asked", marks.asked)
                .with("marks_not_drawn", marks.not_drawn)
                .with("unmarked_dropped", marks.refused)
                .with("blinks_missed", marks.missed)
        }
    };
    // With LAMP_SEEN_FROM_TOPIC=on only: off, `diagnostics` is as before.
    if let Some((taker, _)) = frames
        && let Eyes::Topic(from) = taker.source()
    {
        let counts = from.counts();
        diagnostic = diagnostic
            .with("frames_from", lamp_msgs::ImageRef::TOPIC)
            .with("topic_taken", counts.taken)
            .with("topic_gone", counts.gone)
            .with("topic_refused", counts.refused_total())
            .with("topic_refused_why", counts.refused_line())
            .with(
                "topic_age_ms",
                counts
                    .last_age_us
                    .map_or_else(|| "none".to_owned(), |age| (age / 1000).to_string()),
            )
            .with("lineage_changes", lineage.map_or(0, Lineage::changes));
    }
    let _ = publisher.publish_json(monotonic_us(), &diagnostic);
}

fn serve(config: Config, stop: &AtomicBool) -> io::Result<()> {
    let bus = Bus::new(&config.bus_root)?;
    let mut inputs = Inputs::subscribe(&bus)?;
    let mut diagnostics =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), BUS_NAME)?;
    let mut doing_out =
        bus.publisher_declared(HumanDoing::TOPIC, &HumanDoing::declaration(), BUS_NAME)?;
    let mut seen_out =
        bus.publisher_declared(DoingSeen::TOPIC, &DoingSeen::declaration(), BUS_NAME)?;
    // Tiredness, desk work and celebrating, on a topic of their own: off,
    // it is not even declared.
    let more_doings = lamp_seen::sitting::more(
        std::env::var(lamp_seen::sitting::ENVIRONMENT)
            .ok()
            .as_deref(),
    );
    let mut doing_more_out = if more_doings {
        Some(bus.publisher_declared(
            HumanDoingMore::TOPIC,
            &HumanDoingMore::declaration(),
            BUS_NAME,
        )?)
    } else {
        None
    };
    let opt_in_file = opt_in::File::in_folder(&config.opt_in_folder);
    let record = opt_in::Record::in_folder(&config.state_folder);
    let mut kept = lamp_msgs::consent::Kept::default();
    let mut read_at: Option<Instant> = None;
    let mut latch = opt_in::OptIn::default();
    let mut readings = Readings::default();
    let mut mouth = SayService::new(config.say_socket.clone());
    // Activity's bursts, given the account, and posture's samples with its
    // switch too; else the copies are dropped.
    let mut outlet = Outlet::default();
    if let Some((account, key, public_key)) = config.account.as_ref() {
        let endpoint = Endpoint::from_files(account, key).and_then(|endpoint| match public_key {
            Some(pem) => endpoint.with_public_key_file(pem),
            None => Ok(endpoint),
        });
        match endpoint {
            Ok(endpoint) => {
                eprintln!("lamp-seen: activity's bursts go to {}", endpoint.socket_url);
                if switched_on(std::env::var(pose::ENVIRONMENT).ok().as_deref()) {
                    match pose::client::Client::for_endpoint(&endpoint) {
                        Ok(client) => {
                            eprintln!(
                                "lamp-seen: posture's frames go to {}",
                                client.address().pose_url()
                            );
                            outlet.pose = Some(Box::new(Pose::new(client)));
                        }
                        Err(error) => eprintln!("lamp-seen: no posture sent: {error}"),
                    }
                }
                outlet.activity = Some(Box::new(Activity::new(endpoint, Pace::default())));
            }
            Err(error) => eprintln!("lamp-seen: no activity or posture sent: {error}"),
        }
    }
    // With posture sending, the on line owed names it, and posture sends
    // nothing until that line has begun for the kept yes.
    // With LAMP_SEEN_MORE_DOINGS on, it names tiredness, desk work and
    // celebrating too, and humans/doing_more waits for it the same way.
    let mut said_back = SaidBack::with_posture(outlet.pose.is_some()).with_more(more_doings);
    let mut posture_out = match outlet.pose {
        Some(_) => Some(bus.publisher_declared(
            HumanPosture::TOPIC,
            &HumanPosture::declaration(),
            BUS_NAME,
        )?),
        None => None,
    };
    let every_us = if outlet.activity.is_some() {
        activity::SPACING_US
    } else {
        frames::EVERY_US
    };
    let feed = feed(
        config.from_topic,
        config.frames.clone(),
        config.frame_link_file.as_deref(),
        link::read,
    );
    let from_topic = feed == Feed::Topic;
    // No frame without the ring's mark: no mark asked for, no frames.
    let mut frames: Option<Frames> = match feed {
        Feed::None => None,
        Feed::Link(socket, own, controller) => Some((
            // Read on a thread of its own, so the link is drained however
            // long a step takes (the camera's 0.5 s stall rule).
            Taker::with_every(
                Eyes::Link(Drained::new(FrameClient::new(
                    &socket,
                    Role::Perception,
                    own,
                    controller,
                    lamp_camera::MAX_FRAME_BYTES,
                ))?),
                every_us,
            ),
            Marked::new(BusRing::on(&bus, boot_clock_id())?, outlet),
        )),
        Feed::Topic => {
            eprintln!(
                "lamp-seen: {}=on: each frame from {} ({}, read when its message comes), subscribed only while the gate is open; never the frame link",
                topic::ENVIRONMENT,
                lamp_msgs::ImageRef::TOPIC,
                topic::PATH
            );
            Some((
                Taker::with_every(
                    Eyes::Topic(Box::new(FromTopic::new(bus.clone())?)),
                    every_us,
                ),
                Marked::new(BusRing::on(&bus, boot_clock_id())?, outlet),
            ))
        }
    };
    // The privacy lease's lineage the topic's frames are taken under; with
    // the frame link, its frames' own grant.
    let mut lineage = from_topic.then(Lineage::default);
    // A break is a stand-up, not a stretch (#6543 step 2): with the switch
    // on, `stood_up_us` keeps when the last room/stood_up came, so the
    // sitting begun on their return counts its break from then.
    let break_is_standing = switched_on(std::env::var(BREAK_IS_STANDING).ok().as_deref());
    if break_is_standing {
        eprintln!("lamp-seen: a break is a stand-up, not a stretch");
    }
    let mut stood_up_us: Option<u64> = None;
    // The keep, the sitting, and when the chair last emptied, so the next
    // sitting never counts from before it (`keep::Seat`).
    let mut seat = keep::Seat::default();
    // The sitting held while a close person is seen
    // (`hold.rs`); off, none, and every step is as without it.
    let mut holds =
        switched_on(std::env::var(hold::ENVIRONMENT).ok().as_deref()).then(hold::Hold::default);
    if holds.is_some() {
        if posture_out.is_some() {
            eprintln!(
                "lamp-seen: {}=on: the sitting is held while a close person is seen",
                hold::ENVIRONMENT
            );
        } else {
            // Only posture's answers show a close person, so without them
            // the hold never holds (the Reviewer-lead's HOLD on #9079).
            eprintln!(
                "lamp-seen: {}=on does nothing without {}=on: the sitting ends when the face is lost past the 120 s keep",
                hold::ENVIRONMENT,
                pose::ENVIRONMENT
            );
        }
    }
    // What the journal may name of what was seen: counts and outcomes only
    // unless the diagnostics switch is on.
    let labels = switched_on(std::env::var(lamp_seen::JOURNAL_LABELS).ok().as_deref());
    if labels {
        eprintln!(
            "lamp-seen: {}=on: the journal names each label and score",
            lamp_seen::JOURNAL_LABELS
        );
    }
    // The board's heat (#7879): with LAMP_HEAT_BACKOFF=on, read at most
    // once a second, and the bursts and posture frames spaced out on a warm
    // or hot board. Off, nothing is read and the pace is today's.
    let mut heat_in = lamp_seen::heat::enabled_from_environment()
        .then(|| lamp_seen::heat::HeatIn::on(bus.clone()));
    if heat_in.is_some() {
        eprintln!(
            "lamp-seen: {}=on: the bursts and posture frames ease off on a warm or hot board",
            lamp_seen::heat::SWITCH
        );
    }
    // A burst a minute, or the cloud's seen_clip (15-60 s) once
    // LAMP_SEEN_BURST_15S=on allows faster (#7401): the heat multiplies
    // whichever is in force.
    let fastest_us =
        activity::fastest_us(std::env::var(activity::FAST_ENVIRONMENT).ok().as_deref());
    eprintln!(
        "lamp-seen: a burst a minute, or the cloud's seen_clip down to {} s",
        fastest_us / 1_000_000
    );
    let mut clip_in = lamp_seen::clip::ClipIn::at(PathBuf::from(lamp_seen::clip::FILE), fastest_us);
    let mut paced = lamp_seen::heat::Pace::FULL;
    let mut doing_said: Option<Instant> = None;
    let started = Instant::now();
    let mut said_at: Option<Instant> = None;
    let mut last_gate = None;
    while !stop.load(Ordering::Relaxed) && config.run_for.is_none_or(|run| started.elapsed() < run)
    {
        let came = inputs.read(&mut readings);
        if came.forgot {
            latch.forgot(unix_s());
            eprintln!(
                "lamp-seen: a forget came: the opt-in is off until its kept yes is removed or given again"
            );
        }
        // The kept yes, read again every 2 s; never written here.
        if read_at.is_none_or(|at| at.elapsed() >= opt_in::READ_EVERY) {
            kept = opt_in_file.read();
            if opt_in_file.gone() {
                latch.gone();
            }
            read_at = Some(Instant::now());
        }
        let opted_in = latch.on(&kept);
        match said_back.step(opted_in, &kept, &record, &mut mouth, monotonic_us()) {
            said_back::Step::Asked(said) => {
                eprintln!("lamp-seen: saying the opt-in back: {}", said_word(said))
            }
            said_back::Step::Said(said, Ok(())) => {
                eprintln!("lamp-seen: the opt-in was said back: {}", said_word(said))
            }
            said_back::Step::Said(said, Err(error)) => eprintln!(
                "lamp-seen: the opt-in was said back ({}), but that could not be kept: {error}",
                said_word(said)
            ),
            said_back::Step::NotSaid(said, why) => eprintln!(
                "lamp-seen: the opt-in was not said back ({}: {why}); asked again later",
                said_word(said)
            ),
            said_back::Step::Withdrawn(said) => eprintln!(
                "lamp-seen: the opt-in's {} line, not begun, is no longer owed: withdrawn",
                said_word(said)
            ),
            said_back::Step::Idle | said_back::Step::Waiting => {}
        }
        let now = monotonic_us();
        if came.stood_up {
            stood_up_us = Some(now);
        }
        // No frame before the lamp has begun saying it will look.
        let said_on = said_back.said_on(&kept, &record);
        let now_inputs = readings.inputs(opted_in, said_on, now);
        // Held, the presence rule is taken as holding while
        // the newest pose answer sees a close person (`hold.rs`).
        let answers = frames
            .as_mut()
            .and_then(|(_, marked)| marked.inner_mut().pose.as_mut())
            .map(|pose| pose.answers())
            .unwrap_or_default();
        // A hold beginning now begins with the newest answer when its frame
        // went under 30 s ago (the rate lets no new frame go yet).
        let posture_now = frames
            .as_ref()
            .and_then(|(_, marked)| marked.inner().pose.as_deref());
        let posture_frames = posture_now.is_some();
        let recent_answer = posture_now.and_then(|pose| pose.recent_answer(now));
        let on_track = readings.on_track(now);
        let now_inputs = hold::wire(
            holds.as_mut(),
            &answers,
            &hold::Now {
                now_us: now,
                inputs: &now_inputs,
                stood_up: came.stood_up,
                forgot: came.forgot,
                recent_answer,
                posture: posture_frames,
                face: on_track.track.as_ref().map(|track| track.id.as_str()),
            },
        );
        let notes = holds.as_mut().map(hold::Hold::notes).unwrap_or_default();
        for note in &notes {
            eprintln!("lamp-seen: {}", note.line());
        }
        let gate = gate::may_request(&now_inputs);
        if last_gate != Some(gate) {
            eprintln!(
                "lamp-seen: gate {}",
                gate.map_or_else(|closed| closed.as_str(), |()| "open")
            );
            last_gate = Some(gate);
        }
        // The sitting: begun when someone is at the desk with a face in
        // view (whatever the opt-in, its said-back line, the privacy or
        // sleep say), ended on room/stood_up and when nobody is there. Frames still go only under `gate`, said-back included.
        let desk = gate::may_request(&gate::Inputs {
            opted_in: true,
            said_on: true,
            privacy_open: Some(true),
            asleep: Some(false),
            ..now_inputs
        });
        // Posture's own gate: closed `not_said_yet` until a line naming
        // posture was said for this yes, whatever activity's says.
        let posture_gate = pose::gate(gate, said_back.said_posture(&kept, &record));
        let watching = frames
            .as_ref()
            .and_then(|(_, marked)| marked.inner().pose.as_deref())
            .is_some_and(Pose::watching);
        // What a closing wipes at once, and what it keeps unsaid for up to
        // 120 s (`keep.rs`); the sitting wiped and begun again with it.
        let plan = seat.step(
            &keep::Now {
                now_us: now,
                inputs: &now_inputs,
                seen: &on_track,
                stood_up: came.stood_up,
                forgot: came.forgot,
                posture_gate,
                desk,
                watching,
            },
            &notes,
            &keep::Begin {
                arrived_us: inputs.arrived_us(now),
                more: more_doings,
                break_is_standing,
                stood_up_us,
            },
        );
        let word =
            |closed: Result<(), gate::Closed>| closed.map_or_else(|c| c.as_str(), |()| "open");
        if let Some(line) = plan.posture_line(word(posture_gate)) {
            eprintln!("lamp-seen: {line}");
        }
        if let Some(line) = plan.sitting_line(word(desk)) {
            eprintln!("lamp-seen: {line}");
        }
        if plan.sitting.wipes() {
            doing_said = None;
        }
        if plan.posture.wipes()
            && let Some((_, marked)) = frames.as_mut()
            && let Some(pose) = marked.inner_mut().pose.as_mut()
        {
            pose.forget();
        }
        // Tiredness, desk work and celebrating only while the opt-in is on
        // and the line naming them has begun for the kept yes; otherwise
        // none is timed or said, and what was seen is forgotten.
        let more_said = said_back.said_more(opted_in, &kept, &record);
        if !more_said && let Some(sitting) = seat.sitting_mut() {
            sitting.forget_more();
        }
        // Kept through a short closing: nothing said from it.
        let sitting_held = plan.sitting.holds();
        // Whether this tick's burst answer raised a count (#7401).
        let mut raised = false;
        if let Some((taker, marked)) = frames.as_mut() {
            // The pace for the cloud's seen_clip and the board's heat: the
            // next burst and posture frame only, never the frames within a
            // burst or any gate.
            let burst_every_us = clip_in.every_us(unix_s());
            let level = heat_in
                .as_mut()
                .map_or(lamp_msgs::HeatLevel::Ok, lamp_seen::heat::HeatIn::level);
            let pace = lamp_seen::heat::Pace::at_every(level, heat_in.is_some(), burst_every_us)
                .holding(holds.as_ref().is_some_and(hold::Hold::held));
            if pace != paced {
                if heat_in.is_some() {
                    eprintln!("lamp-seen: {}", pace.line(level));
                } else {
                    eprintln!(
                        "lamp-seen: bursts every {} s",
                        pace.burst_every_us / 1_000_000
                    );
                }
                paced = pace;
            }
            let outlet = marked.inner_mut();
            if let Some(activity) = outlet.activity.as_mut() {
                activity.set_every_us(pace.burst_every_us);
            }
            if let Some(pose) = outlet.pose.as_mut() {
                pose.set_every_us(pace.posture_every_us);
            }
            if plan.posture.holds()
                && let Some(pose) = marked.inner_mut().pose.as_mut()
            {
                pose.hold(now);
            } else if let (Some(pose), Some(posture_out)) =
                (marked.inner_mut().pose.as_mut(), posture_out.as_mut())
                && let Some(posture) = pose.step(now, posture_gate, came.stood_up)
            {
                eprintln!(
                    "lamp-seen: {}",
                    pose::said_line(&posture, pose.samples(), labels)
                );
                if let Err(error) = posture_out.publish_json(now, &posture) {
                    eprintln!("lamp-seen: humans/posture could not be said: {error}");
                }
            }
            if let Some(activity) = marked.inner_mut().activity.as_mut()
                && let Some(finished) = activity.poll(now)
            {
                // Kept: the burst under way is aborted below, and
                // what it saw is dropped, never said.
                if let Some(sitting) = seat.sitting_mut().filter(|_| !sitting_held) {
                    // A burst that did not answer is not taken: it ends no
                    // sighting (one move is one count, #7401).
                    let before = sitting.counts();
                    for newly in sitting.took(&finished, more_said, now) {
                        if newly.check().is_ok() {
                            let _ = seen_out.publish_json(now, &newly);
                        }
                    }
                    // A count raised, or a kind of humans/doing seen: both
                    // topics said in this tick, not at the next 30 s, so a
                    // seen reaction's count reaches it at once (#7401).
                    raised |= sitting.counts() != before
                        || finished.seen.iter().any(|seen| sitting.takes(seen.what));
                }
            }
            // The frames' gate: with camera/image, also closed for the step
            // in which the privacy's lineage changed while open.
            let frames_gate = match lineage.as_mut() {
                Some(lineage) => {
                    let before = lineage.changes();
                    let held = lineage.gate(gate, readings.lineage(now));
                    if lineage.changes() != before {
                        eprintln!(
                            "lamp-seen: voice/privacy closed and opened again between two steps: every frame dropped, none captured before it taken"
                        );
                    }
                    held
                }
                None => gate,
            };
            taker.step(frames_gate, now, marked);
            if let Eyes::Topic(from) = taker.source_mut() {
                for note in from.notes() {
                    eprintln!("lamp-seen: {}", note.line());
                }
            }
            // The journal: each burst and posture sample, and its answer.
            let stopped = match frames_gate {
                Ok(()) => "the link lost or its grant changed".to_owned(),
                Err(closed) => format!("gate {}", closed.as_str()),
            };
            if let Some(activity) = marked.inner_mut().activity.as_mut() {
                for note in activity.notes() {
                    eprintln!("lamp-seen: {}", note.line(&stopped, labels));
                }
            }
            if let Some(pose) = marked.inner_mut().pose.as_mut() {
                for note in pose.notes() {
                    eprintln!("lamp-seen: {}", note.line(labels));
                }
            }
        }
        if let Some(sitting) = seat.sitting().filter(|_| !sitting_held)
            && doing_due(doing_said, raised)
        {
            let doing = sitting.doing(now);
            if doing.check().is_ok() {
                let _ = doing_out.publish_json(now, &doing);
            }
            if let (true, Some(out), Some(more)) =
                (more_said, doing_more_out.as_mut(), sitting.doing_more(now))
            {
                let _ = out.publish_json(now, &more);
            }
            doing_said = Some(Instant::now());
        }
        if said_at.is_none_or(|at| at.elapsed() >= HEALTH_EVERY) {
            health(&mut diagnostics, gate, frames.as_ref(), lineage.as_ref());
            said_at = Some(Instant::now());
        }
        std::thread::sleep(TICK);
    }
    if let Some((taker, marked)) = frames.as_mut() {
        taker.drop_everything();
        marked.stopped();
    }
    let _ = diagnostics.publish_json(monotonic_us(), &Diagnostic::stopping(HEALTH_NAME));
    Ok(())
}

/// Whether `humans/doing` and `humans/doing_more` are said this tick: every
/// [`HumanDoing::EVERY`] since they were last said (`said`), and at once
/// when this tick's burst answer `raised` a count or saw a kind of
/// `humans/doing` (#7401: a count up is a reaction right away, not up to
/// 30 s later). The 30 s beat goes on from that saying.
fn doing_due(said: Option<Instant>, raised: bool) -> bool {
    raised || said.is_none_or(|at| at.elapsed() >= HumanDoing::EVERY)
}

/// `lamp-seen frame-link`: the link kept with the switch on, removed off.
fn frame_link(args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let FrameLink { file, socket } = parse_frame_link(args)?;
    let on = switched_on(std::env::var(ENVIRONMENT).ok().as_deref());
    match link::prepare(&file, &socket, on, link::new_boot)? {
        link::Prepared::Kept(_) => {
            eprintln!("lamp-seen: the frame link kept in {}", file.display())
        }
        link::Prepared::Made(_) => {
            eprintln!("lamp-seen: a new frame link kept in {}", file.display())
        }
        link::Prepared::Off => {}
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("frame-link") {
        args.next();
        return frame_link(args);
    }
    let config = parse(
        args,
        switched_on(std::env::var(topic::ENVIRONMENT).ok().as_deref()),
    )?;
    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, stop.clone())?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, stop.clone())?;
    if !switched_on(std::env::var(ENVIRONMENT).ok().as_deref()) {
        // Off: idle until stopped, with no bus, file or socket touched.
        println!(
            "{{\"enabled\":false,\"message\":\"lamp-seen is off; {ENVIRONMENT}=on turns it on.\"}}"
        );
        let started = Instant::now();
        while !stop.load(Ordering::Relaxed)
            && config.run_for.is_none_or(|run| started.elapsed() < run)
        {
            std::thread::sleep(TICK);
        }
        return Ok(());
    }
    serve(config, &stop)?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("lamp-seen: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7401: a count an answer raised is said in that tick, not at the
    /// next 30 s; without one, the 30 s beat stands, and goes on from it.
    #[test]
    fn a_count_raised_by_an_answer_is_said_in_that_tick() {
        let just = Some(Instant::now());
        assert!(doing_due(just, true), "said at once");
        assert!(!doing_due(just, false), "else at the 30 s beat");
        assert!(doing_due(None, false), "the first saying");
        let beat = Instant::now().checked_sub(HumanDoing::EVERY);
        assert!(beat.is_none() || doing_due(beat, false), "the beat");
        // In `serve`'s tick: the counts before and after the answer.
        let mut sitting = lamp_seen::sitting::Sitting::with_more(0, true);
        let before = sitting.counts();
        let answer = lamp_seen::activity::Finished {
            outcome: lamp_seen::burst::Outcome::Answered,
            seen: Vec::new(),
            more: lamp_seen::sitting::More {
                tired: true,
                ..Default::default()
            },
        };
        sitting.took(&answer, true, 15_000_000);
        let raised = sitting.counts() != before;
        assert!(raised && doing_due(just, raised));
        let before = sitting.counts();
        sitting.took(&answer, true, 30_000_000);
        assert!(sitting.counts() == before, "the same yawn raises nothing");
    }

    fn args(text: &str) -> impl Iterator<Item = String> {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn the_command_line() {
        let config = parse(args("serve"), false).unwrap();
        assert_eq!(config.bus_root, PathBuf::from(lamp_bus::DEFAULT_ROOT));
        assert_eq!(
            config.opt_in_folder,
            PathBuf::from(lamp_msgs::consent::FOLDER)
        );
        assert_eq!(config.state_folder, PathBuf::from("/var/lib/lampos-seen"));
        assert!(config.frames.is_none());
        let config = parse(args("serve --state-folder /tmp/seen-state"), false).unwrap();
        assert_eq!(config.state_folder, PathBuf::from("/tmp/seen-state"));
        assert!(config.frame_link_file.is_none());
        let config = parse(args("serve --say-socket /run/x/say.sock"), false).unwrap();
        assert_eq!(config.say_socket, PathBuf::from("/run/x/say.sock"));
        let hex = "0123456789abcdef0123456789abcdef";
        let config = parse(args(&format!(
            "serve --frames-socket /run/x/camera.frames --own-boot {hex} --controller-boot {hex} --run-for-ms 5"
        )), false)
        .unwrap();
        assert!(config.frames.is_some());
        assert!(config.account.is_none());
        assert_eq!(config.run_for, Some(Duration::from_millis(5)));
        let config = parse(args(&format!(
            "serve --frames-socket /run/x/camera.frames --own-boot {hex} --controller-boot {hex} --account /run/c/account --key /run/c/key"
        )), false)
        .unwrap();
        assert_eq!(
            config.account,
            Some((
                PathBuf::from("/run/c/account"),
                PathBuf::from("/run/c/key"),
                None
            ))
        );
        // The product's line: the link from its file, the account's two
        // files by path, never their contents.
        let config = parse(args(
            "serve --bus-root /run/lampos-bus --say-socket /run/lampos-say/say.sock --opt-in-folder /var/lib/lampOS/consent --state-folder /var/lib/lampos-seen --frame-link-file /run/lampos-seen/frame-link.env --account /run/credentials/lamp-seen.service/account --key /run/credentials/lamp-seen.service/key",
        ), false)
        .unwrap();
        assert_eq!(
            config.frame_link_file,
            Some(PathBuf::from("/run/lampos-seen/frame-link.env"))
        );
        assert_eq!(config.state_folder, PathBuf::from("/var/lib/lampos-seen"));
        assert!(config.frames.is_none());
        assert!(config.account.is_some());
        for bad in [
            "serve --account /a --key /k".to_owned(),
            format!(
                "serve --frames-socket /x --own-boot {hex} --controller-boot {hex} --frame-link-file /f"
            ),
            "serve --frame-link-file relative".to_owned(),
            format!(
                "serve --frames-socket /x --own-boot {hex} --controller-boot {hex} --account /a"
            ),
            format!(
                "serve --frames-socket /x --own-boot {hex} --controller-boot {hex} --account /a --key k"
            ),
            format!(
                "serve --frames-socket /x --own-boot {hex} --controller-boot {hex} --public-key-file /p"
            ),
        ] {
            assert!(parse(args(&bad), false).is_err(), "{bad}");
        }
        for bad in [
            "",
            "run",
            "serve --frames-socket /run/x/camera.frames",
            "serve --bus-root relative",
            "serve --say-socket relative",
            "serve --state-folder relative",
            "serve --state-folder",
            "serve --own-boot 00 --controller-boot 00 --frames-socket /x",
            "serve --run-for-ms 0",
            "serve --bus-root /a --bus-root /b",
            "serve --other",
        ] {
            assert!(parse(args(bad), false).is_err(), "{bad}");
        }
        assert!(
            parse(
                args(&format!(
                    "serve --frames-socket /x --own-boot {} --controller-boot {hex}",
                    "0".repeat(32)
                )),
                false
            )
            .is_err(),
            "a zero boot"
        );
    }

    /// `LAMP_SEEN_FROM_TOPIC=on`: the account needs no frame link, since the
    /// frames come from `camera/image`; everything else is parsed as off.
    #[test]
    fn with_the_topic_switch_the_account_needs_no_frame_link() {
        let line = "serve --account /run/c/account --key /run/c/key";
        assert!(parse(args(line), false).is_err(), "off: nothing to send");
        let config = parse(args(line), true).unwrap();
        assert!(config.from_topic && config.account.is_some());
        assert!(config.frames.is_none() && config.frame_link_file.is_none());
        assert!(!parse(args("serve"), false).unwrap().from_topic);
        // The product's line parses the same with the switch on.
        let product = "serve --bus-root /run/lampos-bus --frame-link-file /run/lampos-seen/frame-link.env --account /run/c/account --key /run/c/key";
        let (off, on) = (
            parse(args(product), false).unwrap(),
            parse(args(product), true).unwrap(),
        );
        assert_eq!(off.frame_link_file, on.frame_link_file);
        assert_eq!(off.account, on.account);
        for bad in ["serve --account /a", "serve --frame-link-file relative"] {
            assert!(parse(args(bad), true).is_err(), "{bad}");
        }
    }

    /// The switch off, nothing changes: the link given, or the one its file
    /// keeps, is the feed, the file read once. On, `camera/image` is, and
    /// the frame link's file is never read.
    #[test]
    fn the_feed_is_the_frame_link_unless_the_topic_switch_is_on() {
        let hex = |n: u8| BootId::new([n; 16]).unwrap();
        let kept = link::Link {
            socket: PathBuf::from("/run/lampos-eyes-frames/camera.frames"),
            controller: hex(1),
            reader: hex(2),
        };
        let file = Path::new("/run/lampos-seen/frame-link.env");
        let reads = std::cell::Cell::new(0);
        let read = |_: &Path| {
            reads.set(reads.get() + 1);
            Ok(Some(kept.clone()))
        };
        // Off: the file's link, its reader boot as this part's own.
        assert_eq!(
            feed(false, None, Some(file), read),
            Feed::Link(kept.socket.clone(), hex(2), hex(1))
        );
        assert_eq!(reads.get(), 1);
        // Off: --frames-socket's link; with neither, no frames.
        let given = (PathBuf::from("/x"), hex(3), hex(4));
        assert_eq!(
            feed(false, Some(given.clone()), None, |_| panic!("no file")),
            Feed::Link(PathBuf::from("/x"), hex(3), hex(4))
        );
        assert_eq!(feed(false, None, None, |_| panic!("no file")), Feed::None);
        // Off: a file with no link, or one that can't be read, is no frames.
        assert_eq!(feed(false, None, Some(file), |_| Ok(None)), Feed::None);
        assert_eq!(
            feed(false, None, Some(file), |_| Err(io::Error::other("x"))),
            Feed::None
        );
        // On: camera/image, whatever link is given, and no file is read.
        let never = |_: &Path| -> io::Result<Option<link::Link>> { panic!("the link file read") };
        assert_eq!(feed(true, None, Some(file), never), Feed::Topic);
        assert_eq!(feed(true, Some(given), None, never), Feed::Topic);
        assert_eq!(feed(true, None, None, never), Feed::Topic);
    }

    #[test]
    fn the_frame_link_command_line() {
        assert_eq!(
            parse_frame_link(args("")).unwrap(),
            FrameLink {
                file: PathBuf::from("/run/lampos-seen/frame-link.env"),
                socket: PathBuf::from("/run/lampos-eyes-frames/camera.frames"),
            }
        );
        assert_eq!(
            parse_frame_link(args("--file /a/f.env --socket /b/s.frames")).unwrap(),
            FrameLink {
                file: PathBuf::from("/a/f.env"),
                socket: PathBuf::from("/b/s.frames"),
            }
        );
        for bad in [
            "--file relative",
            "--file /a --file /b",
            "--other",
            "--socket",
        ] {
            assert!(parse_frame_link(args(bad)).is_err(), "{bad}");
        }
    }
}
