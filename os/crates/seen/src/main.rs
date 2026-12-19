//! `pai-seen serve`: the "no frames" gate on the bus and, given the
//! camera's folder (`--camera-image`), `camera/image`'s frames behind the
//! ring's mark (#6543, #10152). Given
//! the account too, activity's bursts go to the perception service (phase
//! 2); else each copy is dropped. The sitting's timers go out on
//! `humans/doing`, and each new sighting on `humans/doing_seen`. The opt-in
//! is said back once when it turns on and once when it turns off, and a
//! forget turns it off; the kept yes is taken from `consent/state`, never
//! written. With
//! `PAI_SEEN_POSTURE=on` and the account too, one frame every 30 s goes to
//! the pose model and `humans/posture` is said while someone sits (phase 3).
//! Whether the opt-in stands is said on `seen/opt_in` once a second and at
//! once when it changes ([`pai_seen::opt_in_topic`]): the eyes count visits
//! only while it says yes. It replaced `pai-seen visits`, which kept the
//! eyes' visits file for their unit at start.
use pai_bus::{Bus, Publisher, Subscriber};
use pai_msgs::{
    Diagnostic, DoingSeen, ExpressionState, Faces, HumanDoing, HumanDoingMore, HumanPosture, Level,
    MemoryForgot, MicrophonePrivacy, RoomActivity, RoomPresence, StoodUp,
};
use pai_seen::{
    BUS_NAME, HEALTH_NAME,
    activity::{self, Activity},
    burst::Pace,
    endpoint::Endpoint,
    frames::{self, Sink, Taker},
    gate, hold,
    image_topic::TopicImage,
    keep,
    mark::{BusRing, Marked},
    opt_in,
    opt_in_topic::OptInOut,
    outlet::Outlet,
    pose::{self, Pose},
    said_back::{self, SaidBack, SayService},
    sitting::BREAK_IS_STANDING,
    switched_on,
    watch::Readings,
};
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: pai-seen serve [--bus-root ABSOLUTE_PATH] [--state-folder ABSOLUTE_PATH] [--say-socket ABSOLUTE_PATH] [--camera-image ABSOLUTE_PATH] [--account ABSOLUTE_PATH --key ABSOLUTE_PATH [--public-key-file ABSOLUTE_PATH]] [--run-for-ms N]\n\nIt reads the bus\n(voice/privacy, room/presence, humans/faces/tracked, expression/state,\nmemory/forgot, room/activity, room/stood_up) and the owner's opt-in (consent/state's seen_activity,\ntaken only from pai-voice.service run as root, each message good for 3 s: none, run out or a no is off;\nthe consent folder is never read, and --opt-in-folder, which units from before pass, is taken and ignored),\nsays on diagnostics whether a frame may be asked for, and says the sitting's timers on humans/doing every 30 s\nwhile someone sits at the desk (no stranger check). With --camera-image (the eyes' folder for\ncamera/image's file, /run/pai-eyes-image in the product) a frame is the file the newest good\ncamera/image message names, read there and kept only if it is still that file and the message\nstill good once read (#10152), and\na frame is asked for only while the gate is open and once the ring\nsaid it drew its mark (light/mark, light/mark_drawn). With --account (setup's\nbackend.json) and --key (the account key) too, one burst of 8 frames a minute goes to the\nperception service's activity socket, encrypted, on a socket closed after each burst, and\nwhat was seen goes on humans/doing and humans/doing_seen (#6543 phase 2); without them each\ncopy is dropped at once. No frame is asked for before the on line for the kept yes has\nbegun. The opt-in is said back once each way, on and off (a forget included; an on line not\nbegun is withdrawn), through the voice's say service\n(--say-socket, PAI_SAY_SOCKET or /run/pai-say/say.sock), and what was said back is\nkept in --state-folder (default /var/lib/pai-seen). memory/forgot turns the opt-in off\nuntil the voice removes the kept yes or a later yes is given. With PAI_SEEN_POSTURE=on and the account too, one frame every 30 s goes, encrypted,\nto the pose model on a socket closed after it, and humans/posture is said every 30 s while\nsomeone sits (#6543 phase 3).\nWhether the opt-in stands (the kept yes, not undone by a forget since) is said on seen/opt_in\nonce a second and at once when it changes, and no as it stops: the eyes count visits\n(humans/familiar) only while it says yes.";

/// One step of the loop.
const TICK: Duration = Duration::from_millis(100);
/// Messages read from one topic in one step at most.
const DRAIN: usize = 64;
/// How often `diagnostics` is said.
const HEALTH_EVERY: Duration = Duration::from_secs(1);

struct Config {
    bus_root: PathBuf,
    /// `--opt-in-folder`, which units from before `consent/state` pass: taken
    /// and ignored, said once. The opt-in comes on the topic.
    opt_in_folder_given: bool,
    state_folder: PathBuf,
    say_socket: PathBuf,
    /// The eyes' folder for `camera/image`'s file: the frames (#10152).
    camera_image: Option<PathBuf>,
    /// Setup's `backend.json`, the account key, and the server's public
    /// key if given ahead.
    account: Option<(PathBuf, PathBuf, Option<PathBuf>)>,
    run_for: Option<Duration>,
}

fn absolute(value: Option<String>, flag: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value.ok_or(format!("{flag} needs an absolute path"))?);
    if !path.is_absolute() {
        return Err(format!("{flag} needs an absolute path"));
    }
    Ok(path)
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Config, String> {
    if args.next().as_deref() != Some("serve") {
        return Err(USAGE.into());
    }
    let mut bus_root = PathBuf::from(pai_bus::DEFAULT_ROOT);
    let mut opt_in_folder_given = false;
    let mut state_folder = PathBuf::from(opt_in::STATE_FOLDER);
    let mut camera_image = None;
    let mut say_socket = pai_env::var_os("PAI_SAY_SOCKET")
        .map_or_else(|| PathBuf::from(SayService::DEFAULT_SOCKET), PathBuf::from);
    let mut run_for = None;
    let (mut account, mut key, mut public_key) = (None, None, None);
    let mut seen = std::collections::BTreeSet::new();
    while let Some(flag) = args.next() {
        if !seen.insert(flag.clone()) {
            return Err(format!("{flag} given twice"));
        }
        match flag.as_str() {
            "--bus-root" => bus_root = absolute(args.next(), &flag)?,
            "--opt-in-folder" => {
                absolute(args.next(), &flag)?;
                opt_in_folder_given = true;
            }
            "--state-folder" => state_folder = absolute(args.next(), &flag)?,
            "--camera-image" => camera_image = Some(absolute(args.next(), &flag)?),
            "--say-socket" => say_socket = absolute(args.next(), &flag)?,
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
    let account = match (account, key, public_key) {
        (None, None, None) => None,
        (Some(_), Some(_), _) if camera_image.is_none() => {
            return Err("--account needs --camera-image: nothing to send".into());
        }
        (Some(account), Some(key), public_key) => Some((account, key, public_key)),
        _ => return Err("--account and --key go together".into()),
    };
    Ok(Config {
        bus_root,
        opt_in_folder_given,
        state_folder,
        say_socket,
        camera_image,
        account,
        run_for,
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
    newest_said(subscriber).map(|(value, _)| value)
}

/// As [`newest`], with when it was said (its header's `at_us`).
fn newest_said<T: serde::de::DeserializeOwned>(subscriber: &mut Subscriber) -> Option<(T, u64)> {
    let mut newest = None;
    for _ in 0..DRAIN {
        match subscriber.recv(Duration::ZERO) {
            Ok(Some(message)) => {
                if let Ok(value) = message.parse::<T>() {
                    newest = Some((value, message.header.at_us));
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
        if let Some((presence, said_us)) = newest_said::<RoomPresence>(&mut self.presence) {
            readings.presence(&presence, said_us, now);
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

type Frames = (Taker<TopicImage>, Marked<BusRing, Outlet>);

fn health(publisher: &mut Publisher, gate: Result<(), gate::Closed>, frames: Option<&Frames>) {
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
        // No --camera-image; the words are kept as readers of diagnostics know them.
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
    let _ = publisher.publish_json(monotonic_us(), &diagnostic);
}

fn serve(config: Config, stop: &AtomicBool) -> io::Result<()> {
    serve_following(config, stop, |bus| {
        opt_in::Topic::start(bus).unwrap_or_else(|error| {
            eprintln!(
                "pai-seen: {} can't be heard ({error}): the opt-in is off",
                pai_msgs::ConsentState::TOPIC
            );
            opt_in::Topic::default()
        })
    })
}

/// [`serve`] with the opt-in taken as `follow` takes it on the bus: the
/// product's from the voice's service alone, a test's from its own
/// publisher.
fn serve_following(
    config: Config,
    stop: &AtomicBool,
    follow: impl FnOnce(&Bus) -> opt_in::Topic,
) -> io::Result<()> {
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
    let more_doings =
        pai_seen::sitting::more(pai_env::var(pai_seen::sitting::ENVIRONMENT).ok().as_deref());
    let mut doing_more_out = if more_doings {
        Some(bus.publisher_declared(
            HumanDoingMore::TOPIC,
            &HumanDoingMore::declaration(),
            BUS_NAME,
        )?)
    } else {
        None
    };
    // Whether the opt-in stands, for the eyes' visits (`seen/opt_in`).
    let mut opt_in_out = OptInOut::on(&bus, BUS_NAME)?;
    // The opt-in from `consent/state`, the voice's service alone, held on a
    // thread of its own; the consent folder is never read here.
    if config.opt_in_folder_given {
        eprintln!(
            "pai-seen: --opt-in-folder is no longer read: the opt-in comes on {}, from the voice",
            pai_msgs::ConsentState::TOPIC
        );
    }
    let opt_in_now = follow(&bus);
    let record = opt_in::Record::in_folder(&config.state_folder);
    // The opt-in as the last good message said it, for the line said back;
    // none until the first, so a start says nothing back before it knows.
    let mut known = opt_in::Known::default();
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
                eprintln!("pai-seen: activity's bursts go to {}", endpoint.socket_url);
                if switched_on(pai_env::var(pose::ENVIRONMENT).ok().as_deref()) {
                    match pose::client::Client::for_endpoint(&endpoint) {
                        Ok(client) => {
                            eprintln!(
                                "pai-seen: posture's frames go to {}",
                                client.address().pose_url()
                            );
                            outlet.pose = Some(Box::new(Pose::new(client)));
                        }
                        Err(error) => eprintln!("pai-seen: no posture sent: {error}"),
                    }
                }
                outlet.activity = Some(Box::new(Activity::new(endpoint, Pace::default())));
            }
            Err(error) => eprintln!("pai-seen: no activity or posture sent: {error}"),
        }
    }
    // With posture sending, the on line owed names it, and posture sends
    // nothing until that line has begun for the kept yes.
    // With PAI_SEEN_MORE_DOINGS on, it names tiredness, desk work and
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
    // No frame without the ring's mark: no mark asked for, no frames.
    // The camera is `camera/image`, read as the eyes keep it (#10152).
    let camera = config.camera_image.as_deref().map(|folder| {
        eprintln!("pai-seen: frames from camera/image in {}", folder.display());
        TopicImage::new(&bus, folder)
    });
    let mut frames: Option<Frames> = match camera {
        None => None,
        Some(camera) => Some((
            Taker::with_every(camera, every_us),
            Marked::new(BusRing::on(&bus, boot_clock_id())?, outlet),
        )),
    };
    // A break is a stand-up, not a stretch (#6543 step 2): with the switch
    // on, `stood_up_us` keeps when the last room/stood_up came, so the
    // sitting begun on their return counts its break from then.
    let break_is_standing = switched_on(pai_env::var(BREAK_IS_STANDING).ok().as_deref());
    if break_is_standing {
        eprintln!("pai-seen: a break is a stand-up, not a stretch");
    }
    let mut stood_up_us: Option<u64> = None;
    // The keep, the sitting, and when the chair last emptied, so the next
    // sitting never counts from before it (`keep::Seat`).
    let mut seat = keep::Seat::default();
    // The sitting held while a close person is seen
    // (`hold.rs`); off, none, and every step is as without it.
    let mut holds =
        switched_on(pai_env::var(hold::ENVIRONMENT).ok().as_deref()).then(hold::Hold::default);
    if holds.is_some() {
        if posture_out.is_some() {
            eprintln!(
                "pai-seen: {}=on: the sitting is held while a close person is seen",
                hold::ENVIRONMENT
            );
        } else {
            // Only posture's answers show a close person, so without them
            // the hold never holds (the Reviewer-lead's HOLD on #9079).
            eprintln!(
                "pai-seen: {}=on does nothing without {}=on: the sitting ends when the face is lost past the 120 s keep",
                hold::ENVIRONMENT,
                pose::ENVIRONMENT
            );
        }
    }
    // What the journal may name of what was seen: counts and outcomes only
    // unless the diagnostics switch is on.
    let labels = switched_on(pai_env::var(pai_seen::JOURNAL_LABELS).ok().as_deref());
    if labels {
        eprintln!(
            "pai-seen: {}=on: the journal names each label and score",
            pai_seen::JOURNAL_LABELS
        );
    }
    // The board's heat (#7879): read at most once a second, and the bursts
    // and posture frames spaced out on a warm or hot board.
    let mut heat_in = pai_seen::heat::HeatIn::on(bus.clone());
    let mut paced = pai_seen::heat::Pace::FULL;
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
                "pai-seen: a forget came: the opt-in is off until its kept yes is removed or given again"
            );
        }
        // The opt-in as `consent/state` says it now, at every step: a no
        // closes the gate within a second. With no good message (none heard
        // yet, the last run out, or one that can't be read) the gate is
        // closed, and the line said back waits on the last one known: a
        // voice restarting is no person's off.
        let opt_in::Step {
            kept,
            gate: opted_in,
            said_back: owed,
        } = known.step(opt_in_now.now(), &mut latch);
        // At once on a change, else once a second: the eyes count visits
        // only while it says yes, and it is this fail-closed gate.
        opt_in_out.say(opted_in, monotonic_us());
        let step = match owed {
            Some(on) => said_back.step(on, &kept, &record, &mut mouth, monotonic_us()),
            None => said_back::Step::Idle,
        };
        match step {
            said_back::Step::Asked(said) => {
                eprintln!("pai-seen: saying the opt-in back: {}", said_word(said))
            }
            said_back::Step::Said(said, Ok(())) => {
                eprintln!("pai-seen: the opt-in was said back: {}", said_word(said))
            }
            said_back::Step::Said(said, Err(error)) => eprintln!(
                "pai-seen: the opt-in was said back ({}), but that could not be kept: {error}",
                said_word(said)
            ),
            said_back::Step::NotSaid(said, why) => eprintln!(
                "pai-seen: the opt-in was not said back ({}: {why}); asked again later",
                said_word(said)
            ),
            said_back::Step::Withdrawn(said) => eprintln!(
                "pai-seen: the opt-in's {} line, not begun, is no longer owed: withdrawn",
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
            eprintln!("pai-seen: {}", note.line());
        }
        let gate = gate::may_request(&now_inputs);
        if last_gate != Some(gate) {
            eprintln!(
                "pai-seen: gate {}",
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
            eprintln!("pai-seen: {line}");
        }
        if let Some(line) = plan.sitting_line(word(desk)) {
            eprintln!("pai-seen: {line}");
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
            // The pace for the board's heat: the
            // next burst and posture frame only, never the frames within a
            // burst or any gate.
            let level = heat_in.level();
            let pace = pai_seen::heat::Pace::at(level)
                .holding(holds.as_ref().is_some_and(hold::Hold::held));
            if pace != paced {
                eprintln!("pai-seen: {}", pace.line(level));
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
                    "pai-seen: {}",
                    pose::said_line(&posture, pose.samples(), labels)
                );
                if let Err(error) = posture_out.publish_json(now, &posture) {
                    eprintln!("pai-seen: humans/posture could not be said: {error}");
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
            taker.step(gate, now, marked);
            // The journal: each burst and posture sample, and its answer.
            let stopped = match gate {
                // The camera lost or its lineage changed; the journal's words are kept as they were.
                Ok(()) => "the link lost or its grant changed".to_owned(),
                Err(closed) => format!("gate {}", closed.as_str()),
            };
            if let Some(activity) = marked.inner_mut().activity.as_mut() {
                for note in activity.notes() {
                    eprintln!("pai-seen: {}", note.line(&stopped, labels));
                }
            }
            if let Some(pose) = marked.inner_mut().pose.as_mut() {
                for note in pose.notes() {
                    eprintln!("pai-seen: {}", note.line(labels));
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
            health(&mut diagnostics, gate, frames.as_ref());
            said_at = Some(Instant::now());
        }
        std::thread::sleep(TICK);
    }
    if let Some((taker, marked)) = frames.as_mut() {
        taker.drop_everything();
        marked.stopped();
    }
    // No more yes: the eyes stop counting visits now, not once it runs out.
    opt_in_out.stopping(monotonic_us());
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

fn run() -> Result<(), Box<dyn std::error::Error>> {
    run_args(std::env::args().skip(1))
}

/// The command and its arguments, as `run` is given them after the
/// program's name: `serve`'s.
fn run_args(args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let config = parse(args)?;
    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, stop.clone())?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, stop.clone())?;
    serve(config, &stop)?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("pai-seen: {error}");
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
        let mut sitting = pai_seen::sitting::Sitting::with_more(0, true);
        let before = sitting.counts();
        let answer = pai_seen::activity::Finished {
            outcome: pai_seen::burst::Outcome::Answered,
            seen: Vec::new(),
            more: pai_seen::sitting::More {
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

    /// `seen/opt_in` while `pai-seen` runs (the eyes' visits follow it,
    /// #1670), from the opt-in on `consent/state` (here a test's publisher in
    /// the voice's place): no before any yes, yes within a second of the
    /// voice saying it, no within a second of its no, no once the voice says
    /// nothing more (its last message run out), and no as it stops, at once.
    /// Each value lasts [`pai_msgs::SeenOptIn::LASTS`].
    #[test]
    fn the_opt_in_is_said_on_the_bus_as_it_is_given_and_taken_back() {
        use pai_msgs::{Consent, ConsentFollow, ConsentState, SeenOptIn};
        let root = std::env::temp_dir().join(format!("seen-serve-opt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bus_root, state) = (root.join("bus"), root.join("state"));
        std::fs::create_dir_all(&state).unwrap();
        // The bus as `serve` makes it, with this machine's own boot: what it
        // says and what the test says are judged by one clock.
        let bus = Bus::new(&bus_root).unwrap();
        let mut hears = bus
            .subscribe_typed(SeenOptIn::TOPIC, "test", SeenOptIn::TYPE)
            .unwrap();
        let mut voice = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        voice.stamp_monotonic_clock();
        let config = parse(args(&format!(
            "serve --bus-root {} --state-folder {} --say-socket {}",
            bus_root.display(),
            state.display(),
            root.join("say.sock").display()
        )))
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let serving = {
            let (stop, bus) = (stop.clone(), bus.clone());
            std::thread::spawn(move || {
                serve_following(config, &stop, move |_| {
                    opt_in::Topic::following(
                        ConsentFollow::hear(
                            bus.subscribe_typed(
                                ConsentState::TOPIC,
                                "seen_test",
                                ConsentState::TYPE,
                            )
                            .unwrap(),
                        )
                        .unwrap(),
                    )
                })
                .unwrap()
            })
        };
        let said = |at: u64| ConsentState {
            seen_activity: Consent {
                allowed: true,
                by: Some(pai_msgs::consent::BY_VOICE.into()),
                at_unix_s: Some(at),
                ..Consent::default()
            },
            ..ConsentState::default()
        };
        // The first value that says `want`, within `within`, the voice saying
        // `state` (if any) every 100 ms meanwhile; each lasts.
        let mut until = |want: bool, state: Option<&ConsentState>, within: Duration| {
            let started = Instant::now();
            while started.elapsed() < within {
                if let Some(state) = state {
                    voice.publish_json(pai_bus::monotonic_us(), state).unwrap();
                }
                if let Some(message) = hears.recv(Duration::from_millis(100)).unwrap() {
                    assert!(message.header.expires_ms.is_some());
                    if message.parse::<SeenOptIn>().unwrap().on == want {
                        return Some(started.elapsed());
                    }
                }
            }
            None
        };
        assert!(
            until(false, None, Duration::from_secs(3)).is_some(),
            "no first"
        );
        assert!(
            until(
                true,
                Some(&ConsentState::default()),
                Duration::from_millis(1_500)
            )
            .is_none(),
            "no yes without a yes"
        );
        let on = until(true, Some(&said(9)), Duration::from_secs(4)).expect("yes once said");
        assert!(on <= Duration::from_secs(1), "{on:?}");
        let off = until(
            false,
            Some(&ConsentState::default()),
            Duration::from_secs(4),
        )
        .expect("no once said");
        assert!(off <= Duration::from_secs(1), "{off:?}");
        assert!(
            until(true, Some(&said(10)), Duration::from_secs(4)).is_some(),
            "yes again"
        );
        // The voice says nothing more: no once its last message runs out.
        let quiet = until(false, None, Duration::from_secs(5)).expect("no once run out");
        assert!(quiet <= Duration::from_millis(3_500), "{quiet:?}");
        until(true, Some(&said(11)), Duration::from_secs(4)).expect("yes again");
        stop.store(true, Ordering::Relaxed);
        let stopped = Instant::now();
        serving.join().unwrap();
        assert!(
            until(false, None, Duration::from_millis(500)).is_some(),
            "no as it stops"
        );
        assert!(stopped.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// #10152: the product reads `camera/image` (--camera-image, the eyes'
    /// folder), and an account with it has something to send.
    #[test]
    fn camera_image_is_the_camera() {
        let config = parse(args(
            "serve --camera-image /run/pai-eyes-image --account /run/c/account --key /run/c/key",
        ))
        .unwrap();
        assert_eq!(
            config.camera_image,
            Some(PathBuf::from("/run/pai-eyes-image"))
        );
        assert!(config.account.is_some());
        assert!(parse(args("serve --camera-image relative/folder")).is_err());
    }

    /// The eyes' private frame link is gone (#10152): its options are
    /// refused, never taken in silence.
    #[test]
    fn the_frame_links_options_are_refused() {
        let hex = "0123456789abcdef0123456789abcdef";
        for bad in [
            "serve --frame-link-file /run/x/f.env".to_owned(),
            format!(
                "serve --frames-socket /run/x/camera.frames --own-boot {hex} --controller-boot {hex}"
            ),
            format!("serve --own-boot {hex}"),
        ] {
            assert!(parse(args(&bad)).is_err(), "{bad}");
        }
    }

    /// `pai-seen frame-link`, the start step of units from before #10393,
    /// is refused at the dispatch with the usage, before anything is read,
    /// written or served.
    #[test]
    fn the_frame_link_command_is_refused_at_the_dispatch() {
        for line in [
            "frame-link",
            "frame-link --file /run/x/f.env --socket /run/x/camera.frames",
            // The eyes' visits file's start step, gone with the file: the
            // opt-in is said on seen/opt_in instead.
            "visits --folder /run/x",
        ] {
            let error = run_args(args(line)).unwrap_err().to_string();
            assert!(
                error.starts_with("usage: pai-seen serve"),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn the_command_line() {
        let config = parse(args("serve")).unwrap();
        assert_eq!(config.bus_root, PathBuf::from(pai_bus::DEFAULT_ROOT));
        assert!(!config.opt_in_folder_given);
        assert_eq!(config.state_folder, PathBuf::from("/var/lib/pai-seen"));
        assert!(config.camera_image.is_none());
        let config = parse(args("serve --state-folder /tmp/seen-state")).unwrap();
        assert_eq!(config.state_folder, PathBuf::from("/tmp/seen-state"));
        let config = parse(args("serve --say-socket /run/x/say.sock")).unwrap();
        assert_eq!(config.say_socket, PathBuf::from("/run/x/say.sock"));
        let config = parse(args("serve --camera-image /run/x/image --run-for-ms 5")).unwrap();
        assert!(config.camera_image.is_some());
        assert!(config.account.is_none());
        assert_eq!(config.run_for, Some(Duration::from_millis(5)));
        // The product's line: the camera from camera/image's folder, the
        // account's two files by path, never their contents.
        let config = parse(args(
            "serve --bus-root /run/pai-bus --say-socket /run/pai-say/say.sock --opt-in-folder /var/lib/pai/consent --state-folder /var/lib/pai-seen --camera-image /run/pai-eyes-image --account /run/credentials/pai-seen.service/account --key /run/credentials/pai-seen.service/key",
        ))
        .unwrap();
        assert_eq!(
            config.camera_image,
            Some(PathBuf::from("/run/pai-eyes-image"))
        );
        assert_eq!(config.state_folder, PathBuf::from("/var/lib/pai-seen"));
        assert!(
            config.opt_in_folder_given,
            "an old unit's, taken and ignored"
        );
        assert_eq!(
            config.account,
            Some((
                PathBuf::from("/run/credentials/pai-seen.service/account"),
                PathBuf::from("/run/credentials/pai-seen.service/key"),
                None
            ))
        );
        for bad in [
            "",
            "run",
            "serve --account /a --key /k",
            "serve --camera-image /x --account /a",
            "serve --camera-image /x --account /a --key k",
            "serve --camera-image /x --public-key-file /p",
            "serve --bus-root relative",
            "serve --say-socket relative",
            "serve --state-folder relative",
            "serve --state-folder",
            "serve --run-for-ms 0",
            "serve --bus-root /a --bus-root /b",
            "serve --other",
        ] {
            assert!(parse(args(bad)).is_err(), "{bad}");
        }
    }
}
