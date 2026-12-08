//! `lamp-control`: the lamp's local programming door (docs/control.md, #3504).
//!
//! ```text
//! lamp-control serve [--state-dir DIR] [--listen ADDR] [--admin-socket PATH] [--name NAME]
//!                    [--mood-socket PATH] [--say-socket PATH] [--actions-socket PATH]
//!                    [--bus-root DIR] [--boot-id ID]
//!                    [--sight-file PATH|off] [--frames-socket PATH|off] [--remote on|off]
//!                    [--camera-opens-on-demand]
//!                    [--microphone on|off] [--speaker on|off]
//!                    [--run-socket PATH] [--run-socket-user USER]
//!                    [--services-socket PATH]
//! lamp-control code --grants body,light,speak [--admin-socket PATH]
//! lamp-control grants CLIENT --grants body,light [--admin-socket PATH]
//! lamp-control revoke CLIENT [--admin-socket PATH]
//! lamp-control clients [--admin-socket PATH]
//! ```
//!
//! `serve` runs only with `LAMP_CONTROL=on` in its environment; otherwise it
//! says so and exits 0. It keeps its certificate and paired computers in
//! `--state-dir` (`/var/lib/lampos-control`), listens on `--listen`
//! (`0.0.0.0:7731`) and answers the owner's side on `--admin-socket`
//! (`/run/lampos-control/admin.sock`, 0600). Actions go to the body's
//! `--mood-socket`, the voice's `--say-socket`, the speaker's volume to
//! lamp-actions' `--actions-socket` (`/run/lampos-actions/call.sock`) and the
//! ring's light requests
//! on the bus at `--bus-root` (docs/control.md, "Routing"); a part not given
//! is refused with a why. The `camera` grant's pictures are the eyes' newest
//! frame in `--sight-file` (`/run/lampos-eyes/sight.jpg`, the eyes' own; `off`
//! for none), read only with `--bus-root`, which says when the lamp is
//! private (docs/control.md, "The camera"). The `microphone` grant's sound is
//! the ears' `mic1/audio` on that bus, which they publish only with
//! `LAMP_BUS_AUDIO=on`, and only with `--microphone on` (or
//! `LAMP_CONTROL_MICROPHONE=on`; off unless given) (docs/control.md, "The
//! microphone"). Connections come only from the
//! lamp's own network unless `--remote on` (or `LAMP_CONTROL_REMOTE=on`)
//! lets any address in, a VPN's 100.64/10 included; never to the camera or
//! the microphone, which stay on the lamp's own network (docs/control.md,
//! "The wire").

use std::path::{Path, PathBuf};

use lamp_control::{cert, pairing::Clients, parts, server, session};
use lamp_msgs::LightRequest;
use std::sync::{Arc, Mutex};

const ENVIRONMENT: &str = "LAMP_CONTROL";
const STATE_DIR: &str = "/var/lib/lampos-control";
const LISTEN: &str = "0.0.0.0:7731";
const ADMIN: &str = "/run/lampos-control/admin.sock";
/// Where the eyes keep their newest frame (`lamp-eyes --sight-file`).
const SIGHT: &str = "/run/lampos-eyes/sight.jpg";
/// Where the eyes serve every frame to one reader (`lamp-eyes
/// --frames-socket`): the camera's fast stream.
const FRAMES: &str = "/run/lampos-eyes/frames.sock";
/// `--remote on` from the environment, when the flag isn't given.
const REMOTE_ENVIRONMENT: &str = "LAMP_CONTROL_REMOTE";
/// The owner's switch for `microphone.stream`, off unless `on`.
const MICROPHONE_ENVIRONMENT: &str = "LAMP_CONTROL_MICROPHONE";
/// The owner's switch for `speaker.stream`, off unless `on`.
const SPEAKER_ENVIRONMENT: &str = "LAMP_CONTROL_SPEAKER";
/// A skill run's say, sound and turn held in the lamp's quiet hours
/// (#7625): on unless exactly `off`.
const QUIET_RUNS_ENVIRONMENT: &str = "LAMP_CONTROL_QUIET_RUNS";
/// `on` makes a new computer's pairing glow once on the ring (a soft pulse,
/// docs/control.md, "Pairing, once per computer"); off unless given.
const PAIR_CUE_ENVIRONMENT: &str = "LAMP_CONTROL_PAIR_CUE";
/// `on` lets a paired computer or an app with the `bus` grant switch its
/// connection to the ROS-style session (`ros`, docs/ros-door.md); off unless
/// given: `ros` is then refused `off`.
const ROS_ENVIRONMENT: &str = "LAMP_CONTROL_ROS";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&arguments) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("lamp-control: {error}");
            2
        }
    };
    std::process::exit(code);
}

fn option(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .iter()
        .position(|a| a == name)
        .and_then(|at| arguments.get(at + 1))
        .cloned()
}

fn run(arguments: &[String]) -> Result<(), String> {
    let admin =
        PathBuf::from(option(arguments, "--admin-socket").unwrap_or_else(|| ADMIN.to_owned()));
    match arguments.first().map(String::as_str) {
        Some("serve") => serve(arguments, admin),
        Some("code") => {
            let grants: Vec<String> = option(arguments, "--grants")
                .unwrap_or_default()
                .split(',')
                .filter(|grant| !grant.is_empty())
                .map(str::to_owned)
                .collect();
            ask(&admin, &serde_json::json!({"code": {"grants": grants}}))
        }
        Some("grants") => {
            // A keeper's way to change a paired computer's grants at the lamp,
            // as the app's `control.set_grants` does: the whole list, no new code.
            let client = arguments.get(1).ok_or("grants CLIENT --grants a,b")?;
            // The whole list, so it must be given: `--grants ""` is none; a missing flag is a slip.
            let grants: Vec<String> = option(arguments, "--grants")
                .ok_or("grants CLIENT --grants a,b (the whole list; --grants \"\" for none)")?
                .split(',')
                .filter(|grant| !grant.is_empty())
                .map(str::to_owned)
                .collect();
            ask(
                &admin,
                &serde_json::json!({"set_grants": {"client": client, "grants": grants}}),
            )
        }
        Some("revoke") => {
            let client = arguments.get(1).ok_or("revoke CLIENT")?;
            ask(&admin, &serde_json::json!({"revoke": client}))
        }
        Some("clients") => ask(&admin, &serde_json::json!({"clients": true})),
        _ => Err("serve, code, grants, revoke or clients (see docs/control.md)".to_owned()),
    }
}

fn ask(admin: &PathBuf, asked: &serde_json::Value) -> Result<(), String> {
    use std::io::{BufRead as _, Write as _};
    let mut stream = std::os::unix::net::UnixStream::connect(admin)
        .map_err(|e| format!("{}: {e}", admin.display()))?;
    writeln!(stream, "{asked}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    print!("{line}");
    Ok(())
}

/// The journal's start line: the certificate pin only by its first 8 characters (what the lamp says aloud),
/// never whole (#5299, the App Only E2E).
fn started_line(door: &str, paired: usize, identity: &cert::Identity) -> String {
    format!(
        "lamp-control: on, {door}, {paired} paired, certificate pin starts {}",
        identity.pin_for_log()
    )
}

fn serve(arguments: &[String], admin: PathBuf) -> Result<(), String> {
    // The door (paired computers over TLS on `--listen`) only with
    // LAMP_CONTROL=on, the owner's developer setting. Without it, a lamp
    // with a skill's tasks on (`LAMP_SKILL_TASKS=on`) still serves the
    // owner's side (`--admin-socket`: the voice's yes records, lamp-tasks'
    // mints) and the run socket, and nothing listens on the network.
    let door_on = std::env::var(ENVIRONMENT).ok().as_deref() == Some("on");
    if !door_on && !lamp_control::task_yes::on() {
        eprintln!("lamp-control: off ({ENVIRONMENT} is not on): nothing listens");
        return Ok(());
    }
    if !door_on {
        eprintln!(
            "lamp-control: the door is off ({ENVIRONMENT} is not on): only the owner's side and skill runs, nothing on the network"
        );
    }
    let state =
        PathBuf::from(option(arguments, "--state-dir").unwrap_or_else(|| STATE_DIR.to_owned()));
    let listen = option(arguments, "--listen").unwrap_or_else(|| LISTEN.to_owned());
    let host = option(arguments, "--name")
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|h| h.trim().to_owned())
        })
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "lamp".to_owned());
    std::fs::create_dir_all(&state).map_err(|e| format!("{}: {e}", state.display()))?;
    let identity = cert::load_or_make(&state, &host).map_err(|e| format!("certificate: {e}"))?;
    let clients_path = state.join("clients.json");
    let clients =
        Clients::load(&clients_path).map_err(|e| format!("{}: {e}", clients_path.display()))?;
    eprintln!(
        "{}",
        started_line(
            if door_on { listen.as_str() } else { "no door" },
            clients.clients.len(),
            &identity
        )
    );
    // The quiet hours (#3917): the lamp's zone, `--zone`, `system` by
    // default. One that can't be read keeps say and sound refused as quiet,
    // never a silent UTC: a computer's with a window set, and a skill run's
    // whenever runs are held (#7625, the default).
    let zone = option(arguments, "--zone").unwrap_or_else(|| "system".to_owned());
    let local_time = match lamp_local_time::LocalTime::zone(&zone) {
        Ok(local_time) => Some(Arc::new(local_time)),
        Err(error) => {
            eprintln!(
                "lamp-control: {error}; a skill run's say and sound (and a computer's, with quiet hours set) are refused as quiet"
            );
            None
        }
    };
    // This lamp's own window (`--quiet-hours`, else LAMP_CONTROL_QUIET),
    // off unless set (the owner's "no limits for developers", 30 Oct). A
    // bad value stops it here, before anything is served.
    let window = session::quiet_window_of(
        option(arguments, "--quiet-hours").as_deref(),
        std::env::var("LAMP_CONTROL_QUIET").ok().as_deref(),
    )?;
    match window {
        Some(window) => eprintln!("lamp-control: quiet hours {window} local"),
        None => eprintln!("lamp-control: quiet hours off, this lamp's setting"),
    }
    if std::env::var(QUIET_RUNS_ENVIRONMENT).ok().as_deref() == Some("off") {
        eprintln!(
            "lamp-control: a skill run's say, sound and turn are not held in quiet hours ({QUIET_RUNS_ENVIRONMENT}=off)"
        );
    } else {
        eprintln!(
            "lamp-control: a skill run's say, sound and turn are held in the lamp's quiet hours, {} local",
            lamp_local_time::QuietWindow::DEFAULT
        );
    }
    // The rates are off unless `--rates default` (or
    // LAMP_CONTROL_RATES=default) turns them back on: every rate lifted but
    // the refused actions' guard and the phrase changes (the person's
    // decision, 30 Oct 02:1x: "remove the rate").
    let rates_off = session::rates_off_of(
        option(arguments, "--rates").as_deref(),
        std::env::var("LAMP_CONTROL_RATES").ok().as_deref(),
    )?;
    if rates_off {
        eprintln!(
            "lamp-control: rates off: every rate lifted but refused actions' and phrase changes"
        );
    } else {
        eprintln!("lamp-control: rates on, this lamp's setting");
    }
    // The build the app shows, from lamp-update's state as the unit hands it in
    // (a credential): left out of the hello when the lamp has none.
    let lamp_build = std::env::var_os("CREDENTIALS_DIRECTORY")
        .and_then(|folder| lamp_control::build::read(Path::new(&folder)));
    match &lamp_build {
        Some(build) => eprintln!("lamp-control: the build said in hello: {build}"),
        None => {
            eprintln!("lamp-control: no build to say in hello (lamp-update's state not handed in)")
        }
    }
    let mut door = session::Door::new(
        &host,
        &host,
        identity.pin_bytes(),
        clients,
        Some(clients_path),
    )
    .with_quiet_hours(session::Quiet::new(local_time).with_window(window))
    // A skill run's say, sound and turn held in the lamp's quiet hours (#7625),
    // unless `LAMP_CONTROL_QUIET_RUNS` is exactly `off`.
    .with_quiet_runs(std::env::var(QUIET_RUNS_ENVIRONMENT).ok().as_deref() != Some("off"))
    .with_language_file(std::env::var_os("LAMP_LANGUAGE_FILE").map_or_else(
        || PathBuf::from(lamp_control::language::PATH),
        PathBuf::from,
    ))
    .with_build(lamp_build);
    if rates_off {
        door = door.with_rates_off();
    }
    let ros = std::env::var(ROS_ENVIRONMENT).as_deref() == Ok("on");
    door = door.with_ros(ros);
    eprintln!(
        "lamp-control: {}",
        if ros {
            "the ROS-style session is on for computers and apps with the bus grant (LAMP_CONTROL_ROS=on)"
        } else {
            "the ROS-style session is off: ros is refused (LAMP_CONTROL_ROS)"
        }
    );
    // Skill push: on with the manage helper's socket, the packages kept in
    // the state folder for it.
    let manage = option(arguments, "--manage-socket").map(PathBuf::from);
    if manage.is_some() {
        door = door.with_push_folder(state.clone());
    }
    // App push (docs/apps.md, "An app from your own computer"): on with the
    // apps' helper's socket, the packages staged where lamp-cloud stages a
    // Store one (`--apps-staging`, for a test), and only with LAMP_STORE_APPS=on.
    let apps_manage = option(arguments, "--apps-manage-socket").map(PathBuf::from);
    if apps_manage.is_some() {
        door = door
            .with_app_push(
                option(arguments, "--apps-staging").map_or_else(
                    || PathBuf::from(lamp_control::push::APPS_STAGING),
                    PathBuf::from,
                ),
                lamp_control::app_push::on(),
            )
            // A revoke's or a narrowed pairing's change for the apps' helper,
            // kept until answered, so a restart re-tells it (Heron's P1 on #8358).
            .with_apps_owed(state.join(lamp_control::apps_owed::OWED));
    }
    let body = option(arguments, "--mood-socket").map(PathBuf::from);
    let say = option(arguments, "--say-socket").map(PathBuf::from);
    // `agent.task`'s way to lamp-tasks: its sockets' folder (docs/control.md, "A task for the lamp's agent").
    let tasks_dir = PathBuf::from(
        option(arguments, "--tasks-dir")
            .unwrap_or_else(|| lamp_control::agent_tasks::TASKS_DIR.to_owned()),
    );
    // A computer's own clips: kept in the state folder's `sounds`, which
    // the voice plays from (its LAMP_SAY_CLIPS), with the voice only.
    let clips = state.join(lamp_control::sounds::SOUNDS_FOLDER);
    if say.is_some() {
        door = door.with_sound_folder(clips.clone());
    }
    // A computer's own notes: always kept, in the state folder's `notes`.
    door = door.with_notes_folder(state.join(lamp_control::notes::NOTES_FOLDER));
    // A skill run's linked services (#6432): only with LAMP_SKILL_TASKS=on,
    // sent on to lamp-services' tools socket (`--services-socket`).
    if lamp_control::services::on(
        std::env::var(lamp_control::services::ENVIRONMENT)
            .ok()
            .as_deref(),
    ) {
        let socket = option(arguments, "--services-socket")
            .unwrap_or_else(|| lamp_control::services::SOCKET.to_owned());
        eprintln!("lamp-control: a skill run's linked services go to {socket}");
        door = door.with_skill_services(PathBuf::from(socket));
    }
    // `pose` (#7415): only with LAMP_NPU=on, sent on to lamp-npu's socket
    // (`--npu-socket`); off, it is told so.
    let npu = lamp_control::npu::on(
        std::env::var(lamp_control::npu::ENVIRONMENT)
            .ok()
            .as_deref(),
    )
    .then(|| {
        let socket = option(arguments, "--npu-socket")
            .unwrap_or_else(|| lamp_control::npu::SOCKET.to_owned());
        eprintln!("lamp-control: poses go to {socket}");
        PathBuf::from(socket)
    });
    let poses = npu.is_some();
    let actions = option(arguments, "--actions-socket").map(PathBuf::from);
    let bus = match option(arguments, "--bus-root") {
        Some(root) => Some(lamp_bus::Bus::new(root).map_err(|e| format!("bus: {e}"))?),
        None => None,
    };
    let watch = Arc::new(Mutex::new(lamp_control::watch::Watch::new()));
    let light: Option<Box<dyn parts::LightOut>> = match &bus {
        Some(bus) => {
            let out = bus
                .publisher_declared(LightRequest::TOPIC, &LightRequest::declaration(), "control")
                .map_err(|e| format!("light/request: {e}"))?;
            Some(Box::new(out))
        }
        None => None,
    };
    let clock_id = option(arguments, "--boot-id")
        .or_else(|| {
            std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
                .ok()
                .map(|id| id.trim().to_owned())
        })
        .unwrap_or_default();
    let watching = watch.clone();
    // The camera only where the bus can say the lamp is private.
    let sight = match option(arguments, "--sight-file").as_deref() {
        Some("off") => None,
        Some(path) => Some(PathBuf::from(path)),
        None => Some(PathBuf::from(SIGHT)),
    }
    .filter(|_| bus.is_some());
    // The camera and the microphone are never seen or heard without the
    // ring's mark (`light/mark`): no mark on the bus, neither.
    let ring_mark = match &bus {
        Some(bus) => match bus.publisher_declared(
            lamp_msgs::RingMark::TOPIC,
            &lamp_msgs::RingMark::declaration(),
            "control",
        ) {
            Ok(publisher) => Some(Arc::new(Mutex::new(publisher))),
            Err(error) => {
                eprintln!(
                    "lamp-control: no camera or microphone, since the ring's mark can't be asked: {error}"
                );
                None
            }
        },
        None => None,
    };
    let marked = |kind: lamp_msgs::MarkKind| {
        ring_mark.clone().map(|publisher| {
            lamp_control::camera::mark_on(clock_id.clone(), kind, move |mark| {
                if let Ok(mut publisher) = publisher.lock()
                    && let Err(error) = publisher.publish_json(lamp_ipc::monotonic_us(), mark)
                {
                    eprintln!("lamp-control: the ring's mark was not asked: {error}");
                }
            })
        })
    };
    // The ring's word that it drew each computer's mark
    // (`light/mark_drawn`): no word, no picture and no sound (Thirteen's P2
    // on #4521).
    let drawn = match &bus {
        Some(bus) if ring_mark.is_some() => match drawn_on(bus, clock_id.clone()) {
            Ok(drawn) => Some(drawn),
            Err(error) => {
                eprintln!(
                    "lamp-control: no camera or microphone, since the ring's word on its mark can't be read: {error}"
                );
                None
            }
        },
        _ => None,
    };
    let sight = sight.zip(marked(lamp_msgs::MarkKind::Camera).zip(drawn.clone()));
    // The microphone: the ears' `mic1/audio`, subscribed only while a
    // stream is on; shared only where they publish it (`LAMP_BUS_AUDIO=on`).
    let hearing = bus
        .clone()
        .zip(marked(lamp_msgs::MarkKind::Microphone).zip(drawn.clone()))
        .map(|(bus, marking)| (lamp_control::microphone::on_bus(bus), marking));
    // The fast stream from the eyes' frames socket, when they serve one; its
    // frames go out once the server below has a way to send them.
    let frames = match option(arguments, "--frames-socket").as_deref() {
        Some("off") => None,
        Some(path) => Some(PathBuf::from(path)),
        None => Some(PathBuf::from(FRAMES)),
    };
    let sink: lamp_control::camera::Sink = Arc::default();
    let sink_for_lamp = sink.clone();
    // The body's own lease, with `--lease-socket` only (lamp-body
    // --lease-socket): a computer's `look` on it, and the follower set by a
    // `look` at `hand`, told to the body with each hold.
    let lease_socket = option(arguments, "--lease-socket").map(PathBuf::from);
    let (looks, looked) = tokio::sync::mpsc::unbounded_channel();
    let follow = lamp_control::body_lease::Follower::default();
    let on_lease = lease_socket.is_some().then(|| (looks, follow.clone()));
    // Whether a hand is wanted (`humans/hands/wanted`): true while a
    // computer's `look` at `hand` stands, for the eyes to look for one only
    // then (hands.rs).
    if let (Some(bus), true) = (&bus, lease_socket.is_some()) {
        match bus.publisher_declared(
            lamp_msgs::HandsWanted::TOPIC,
            &lamp_msgs::HandsWanted::declaration(),
            "control",
        ) {
            Ok(mut publisher) => {
                let held = follow.clone();
                let spawned = std::thread::Builder::new()
                    .name("hands-wanted".into())
                    .spawn(move || {
                        lamp_control::hands::run(
                            held,
                            move |wanted| {
                                let word = lamp_msgs::HandsWanted { wanted };
                                if let Err(error) =
                                    publisher.publish_json(lamp_ipc::monotonic_us(), &word)
                                {
                                    eprintln!("lamp-control: whether a hand is wanted was not told: {error}");
                                }
                            },
                            Arc::new(std::sync::atomic::AtomicBool::new(false)),
                            lamp_control::hands::LOOK_EVERY,
                        );
                    });
                if let Err(error) = spawned {
                    eprintln!("lamp-control: no hand is asked of the eyes: {error}");
                }
            }
            Err(error) => eprintln!("lamp-control: no hand is asked of the eyes: {error}"),
        }
    }
    let sink_for_ears = sink.clone();
    // The microphone stream is off unless the owner switches it on: no unit
    // sets it (docs/control.md, "The microphone").
    let microphone = match option(arguments, "--microphone")
        .or_else(|| std::env::var(MICROPHONE_ENVIRONMENT).ok())
        .as_deref()
    {
        None | Some("off") => false,
        Some("on") => true,
        Some(_) => return Err("--microphone is on or off".to_owned()),
    };
    eprintln!(
        "lamp-control: {}",
        if microphone {
            "the microphone stream is on (--microphone on), where the ears share their sound"
        } else {
            "the microphone stream is off (--microphone)"
        }
    );
    // The speaker stream is off unless the owner switches it on, and needs the
    // voice's say socket, the bus (`speaker/audio`) and the ring's mark: no
    // unit sets it (docs/control.md, "The speaker").
    let speaker_switch = match option(arguments, "--speaker")
        .or_else(|| std::env::var(SPEAKER_ENVIRONMENT).ok())
        .as_deref()
    {
        None | Some("off") => false,
        Some("on") => true,
        Some(_) => return Err("--speaker is on or off".to_owned()),
    };
    eprintln!(
        "lamp-control: {}",
        if speaker_switch {
            "the speaker stream is on (--speaker on), played through the voice"
        } else {
            "the speaker stream is off (--speaker)"
        }
    );
    let speaker = match (&bus, &say, marked(lamp_msgs::MarkKind::Speaker).zip(drawn)) {
        (Some(bus), Some(say), Some(marking)) => match lamp_control::speaker::on_bus(bus) {
            Ok(publish) => {
                let (private, muted) = lamp_control::speaker::gates(Some(watching.clone()));
                Some(Arc::new(
                    lamp_control::speaker::Speaker::new(private, muted)
                        .playing(
                            Arc::new(lamp_control::speaker::SayVoice { path: say.clone() }),
                            publish,
                        )
                        .marking(marking.0, marking.1)
                        .switched(speaker_switch),
                ))
            }
            Err(error) => {
                eprintln!(
                    "lamp-control: no speaker stream, since speaker/audio can't be published: {error}"
                );
                None
            }
        },
        _ => None,
    };
    let speaker_for_door = speaker.clone();
    // The body's word on each motion (`body/gesture`), for a gesture's,
    // move's and feeling's move's `done` (#4209); without it they end at
    // their answer, as hello's limits then say.
    // A computer's tasks' steps and ends, read off the bus for `task.progress` and `task.done`.
    let task_news: Vec<(&'static str, lamp_bus::Subscriber)> = bus
        .as_ref()
        .map(|bus| {
            [lamp_msgs::TaskStep::TOPIC, lamp_msgs::TaskStatus::TOPIC]
                .into_iter()
                .filter_map(|topic| bus.subscribe(topic, "control").ok().map(|sub| (topic, sub)))
                .collect()
        })
        .unwrap_or_default();
    let gestures = match (&bus, &body) {
        (Some(bus), Some(_)) => match bus.subscribe(lamp_msgs::BodyGesture::TOPIC, "control") {
            Ok(subscriber) => Some(subscriber),
            Err(error) => {
                eprintln!(
                    "lamp-control: no motion done, since body/gesture can't be read: {error}"
                );
                None
            }
        },
        _ => None,
    };
    // What the app's grants screen may offer: wired streams (and the microphone's
    // and the speaker's switches).
    let features = server::Features {
        camera: sight.is_some(),
        microphone: hearing.is_some() && microphone,
        speaker: speaker_for_door.is_some() && speaker_switch,
    };
    let shared = server::Shared::new_with(door, identity.pin.clone(), move |events| {
        let lamp = parts::Lamp::new(body, light, say, clock_id, events)
            .watching(watching)
            .with_clips(clips);
        let mut lamp = match hearing {
            Some((listen, marking)) => lamp.hearing(listen, marking, sink_for_ears, microphone),
            None => lamp,
        };
        if let Some(speaker) = speaker {
            lamp = lamp.speaking(speaker);
        }
        if let Some(gestures) = gestures {
            lamp = lamp.telling_motions(gestures);
        }
        lamp = lamp.telling_tasks(tasks_dir, task_news);
        if let Some(actions) = actions {
            lamp = lamp.volume_through(actions);
        }
        if let Some(npu) = npu {
            lamp = lamp.posing(npu);
        }
        let on_demand = arguments.iter().any(|a| a == "--camera-opens-on-demand");
        let lamp = match sight {
            Some((sight, mark)) => match frames {
                Some(frames) => lamp
                    .seeing(sight, mark)
                    .camera_on_demand(on_demand)
                    .fast_frames(frames, sink_for_lamp),
                None => lamp.seeing(sight, mark).camera_on_demand(on_demand),
            },
            None => lamp,
        };
        Box::new(match on_lease {
            Some((looks, follow)) => lamp.looking(looks).following(follow),
            None => lamp,
        })
    });
    if let Some(manage) = manage {
        shared.set_manage_socket(manage);
    }
    if let Some(apps_manage) = apps_manage {
        shared.set_apps_manage_socket(apps_manage);
        // What the apps' helper was owed when lamp-control last stopped.
        shared.tell_owed_app_changes();
    }
    // The owner's yeses to skills' tasks (#6305), in its own state folder,
    // which lamp-skills can't write (`lamp_control::task_yes`).
    shared.set_task_yes_folder(state.clone());
    let _ = sink.set(shared.binary());
    if let Some(speaker) = speaker_for_door {
        shared.set_speaker(speaker);
    }
    let remote = match option(arguments, "--remote")
        .or_else(|| std::env::var(REMOTE_ENVIRONMENT).ok())
        .as_deref()
    {
        None | Some("off") => false,
        Some("on") => true,
        Some(_) => return Err("--remote is on or off".to_owned()),
    };
    shared.set_remote(remote);
    let pair_cue = std::env::var(PAIR_CUE_ENVIRONMENT).as_deref() == Ok("on");
    shared.set_pair_cue(pair_cue);
    shared.set_poses(poses);
    shared.wire_ros(
        bus.clone(),
        &watch,
        Arc::new(lamp_control::ros::services::Services::new()),
    );
    eprintln!(
        "lamp-control: {}",
        if pair_cue {
            "a new pairing glows once on the ring (LAMP_CONTROL_PAIR_CUE=on)"
        } else {
            "a new pairing shows nothing on the ring (LAMP_CONTROL_PAIR_CUE)"
        }
    );
    shared.set_listening(door_on);
    shared.set_features(features);
    eprintln!(
        "lamp-control: {}",
        if remote {
            "computers beyond the lamp's own network may connect (--remote on); never to the camera or the microphone"
        } else {
            "only computers on the lamp's own network may connect"
        }
    );
    let tls = server::acceptor(&identity).map_err(|e| format!("tls: {e}"))?;
    // The local agent's socket: only when the owner turned a user on (the
    // flag, or LAMP_CONTROL_LOCAL_AGENT; the flag wins; `off` is off).
    let local_agent = option(arguments, "--local-agent")
        .or_else(|| std::env::var("LAMP_CONTROL_LOCAL_AGENT").ok())
        .filter(|user| !user.is_empty() && user != "off");
    let agent_socket = PathBuf::from(
        option(arguments, "--agent-socket")
            .unwrap_or_else(|| lamp_control::agent::SOCKET.to_owned()),
    );
    let agent_group =
        option(arguments, "--agent-group").unwrap_or_else(|| lamp_control::agent::GROUP.to_owned());
    // The run socket (one-run tokens for a skill's run): only when a user is
    // named (the flag, or LAMP_CONTROL_RUN_SOCKET_USER; the flag wins; `off`
    // is off). A token is minted only from the owner's yes kept here
    // (`task_yes::KeptYes`, #6304), with LAMP_SKILL_TASKS on.
    let run_user = option(arguments, "--run-socket-user")
        .or_else(|| std::env::var("LAMP_CONTROL_RUN_SOCKET_USER").ok())
        .filter(|user| !user.is_empty() && user != "off");
    let run_socket = PathBuf::from(
        option(arguments, "--run-socket").unwrap_or_else(|| lamp_control::runs::SOCKET.to_owned()),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let listener = if door_on {
            Some(
                tokio::net::TcpListener::bind(&listen)
                    .await
                    .map_err(|e| format!("{listen}: {e}"))?,
            )
        } else {
            None
        };
        let _ = std::fs::remove_file(&admin);
        // The owner's side: its folder 0700 before the socket is bound, so
        // nobody else can reach it even before its own 0600 (the
        // Reviewer-lead's P3 on #3778).
        if let Some(parent) = admin.parent() {
            use std::os::unix::fs::DirBuilderExt as _;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| format!("{}: {e}", parent.display()))?;
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let owner = tokio::net::UnixListener::bind(&admin)
            .map_err(|e| format!("{}: {e}", admin.display()))?;
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        tokio::spawn(server::admin(owner, shared.clone()));
        if let Some(user) = local_agent {
            match start_agent(&user, &agent_socket, &agent_group, &shared) {
                Ok((listener, uid, client)) => {
                    eprintln!(
                        "lamp-control: the local agent {user} (uid {uid}) may use {}: no pairing, the grants the owner left it",
                        agent_socket.display()
                    );
                    tokio::spawn(server::serve_agent(listener, uid, user, client, shared.clone()));
                }
                // Off, and said why: never a socket for a user that could not be named.
                Err(why) => eprintln!("lamp-control: the local agent {user}: off: {why}"),
            }
        }
        if let Some(user) = run_user {
            match start_run_socket(&user, &run_socket) {
                Ok((listener, uid)) => {
                    eprintln!(
                        "lamp-control: skill runs (uid {uid}, {user}) may use {} with a one-run token",
                        run_socket.display()
                    );
                    // The owner's yes, kept in the state folder, for the
                    // skill's folder as lamp-control hashes it at each mint.
                    shared.set_skill_yes(Arc::new(lamp_control::task_yes::KeptYes {
                        state: state.clone(),
                        skills: PathBuf::from(lamp_control::task_yes::SKILLS),
                        on: lamp_control::task_yes::on(),
                        write_agent: lamp_control::task_yes::write_agent_on(),
                        services_to_agent: lamp_control::task_yes::services_to_agent_on(),
                    }));
                    tokio::spawn(server::serve_run(listener, uid, user, shared.clone()));
                }
                Err(why) => eprintln!("lamp-control: the run socket for {user}: off: {why}"),
            }
        }
        // The installed apps' socket, behind LAMP_STORE_APPS: one socket, the
        // peer known by its cgroup (docs/apps.md, "The app socket").
        if lamp_control::app_yes::on() {
            let path = PathBuf::from(
                option(arguments, "--app-socket")
                    .or_else(|| std::env::var(lamp_control::app_socket::ENVIRONMENT).ok())
                    .unwrap_or_else(|| lamp_control::app_socket::SOCKET.to_owned()),
            );
            match lamp_control::app_socket::bind(&path) {
                Ok(listener) => {
                    eprintln!("lamp-control: installed apps may use {}", path.display());
                    tokio::spawn(server::serve_app(
                        listener,
                        PathBuf::from(lamp_control::app_yes::APPS_DIR),
                        shared.clone(),
                    ));
                }
                Err(error) => eprintln!("lamp-control: the app socket {}: off: {error}", path.display()),
            }
        }
        // The running apps' spoken triggers to the voice and a turn an app
        // took back (piece 3b-2b), with the apps on and a bus.
        // A removed app's facts in memory, forgotten until memory says so
        // (marks in --state-dir; those a restart left are tried at once).
        if lamp_control::app_yes::on() {
            shared.start_facts_forget(state.clone(), lamp_control::app_facts_forget::RETRY_EVERY);
        }
        if let (true, Some(bus)) = (lamp_control::app_yes::on(), &bus) {
            lamp_control::app_triggers::start(bus, shared.clone());
            lamp_control::app_turns::start(bus, shared.clone());
            // The running apps' tools for Lamp's model (#8386), dark behind
            // LAMP_APP_TOOLS.
            if lamp_control::app_tools::on() {
                lamp_control::app_tools::start(bus, shared.clone());
                eprintln!("lamp-control: app tools are on (LAMP_APP_TOOLS)");
            }
            lamp_control::app_calls::start(bus, shared.clone());
            // An app's facts for Lamp's memory to the voice and its word
            // back; `apps.remember` is refused
            // while the lamp is private (set above, with the ROS layer).
            lamp_control::app_remember::start(bus, shared.clone());
            // An app's live context line (`apps.context`) to the voice, by
            // the same gates.
            lamp_control::app_context::start(bus, shared.clone());
            eprintln!(
                "lamp-control: apps.remember is {}",
                if lamp_control::app_remember::on() {
                    "on (LAMP_APP_REMEMBER)"
                } else {
                    "off (LAMP_APP_REMEMBER)"
                }
            );
        }
        if let Some(bus) = &bus {
            server::watch_bus(bus, watch, shared.clone())
                .map_err(|e| format!("bus topics: {e}"))?;
        }
        // The body's own lease, so the lamp's own life stands back while a
        // computer holds `body` (lamp-body --lease-socket).
        if let Some(path) = lease_socket {
            tokio::spawn(lamp_control::body_lease::hold(
                path,
                shared.clone(),
                follow,
                shared.events(),
                looked,
            ));
        }
        match listener {
            Some(listener) => tokio::select! {
                () = server::serve(listener, tls, shared) => {}
                _ = tokio::signal::ctrl_c() => {}
            },
            None => {
                server::keep_ticking(shared);
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        Ok::<(), String>(())
    })
}

/// The run socket's user's uid, and the socket. Any failure is the whole
/// answer: no socket.
fn start_run_socket(
    user: &str,
    path: &std::path::Path,
) -> Result<(tokio::net::UnixListener, u32), String> {
    use lamp_control::agent;
    if !agent::user_name_ok(user) {
        return Err("not a user name".to_owned());
    }
    // The virtual lamp's container runs as whatever uid its launcher gave
    // it, often in no `/etc/passwd`: `same-user` there is lamp-control's own.
    let uid = if user == "same-user" && std::env::var("LAMPOS_CONTAINER").as_deref() == Ok("1") {
        rustix::process::geteuid().as_raw()
    } else {
        let passwd =
            std::fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd: {e}"))?;
        agent::uid_of(user, &passwd).ok_or_else(|| "no such user".to_owned())?
    };
    let listener =
        lamp_control::runs::bind(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((listener, uid))
}

/// The local agent `user`'s socket: its uid and its record, made if the lamp
/// had none. Any failure is the whole answer: no socket.
fn start_agent(
    user: &str,
    path: &std::path::Path,
    group: &str,
    shared: &std::sync::Arc<server::Shared>,
) -> Result<(tokio::net::UnixListener, u32, String), String> {
    use lamp_control::agent;
    if !agent::user_name_ok(user) {
        return Err("not a user name".to_owned());
    }
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd: {e}"))?;
    let uid = agent::uid_of(user, &passwd).ok_or_else(|| "no such user".to_owned())?;
    let groups = std::fs::read_to_string("/etc/group").map_err(|e| format!("/etc/group: {e}"))?;
    let gid = agent::gid_of(group, &groups).ok_or_else(|| format!("no group {group}"))?;
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default();
    let client = shared
        .ensure_local(user, wall)
        .map_err(|e| format!("its record could not be kept: {e}"))?;
    let listener = agent::bind(path, gid).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((listener, uid, client))
}

/// When the ring last drew each computer's mark, as it says on
/// `light/mark_drawn` (`lamp_msgs::RingMarkDrawn`, its asker's `control:`
/// source), read on a thread of its own: the camera's word that a picture
/// may go (`lamp_control::camera::Drawn`). Another boot's is none.
fn drawn_on(bus: &lamp_bus::Bus, clock_id: String) -> std::io::Result<lamp_control::camera::Drawn> {
    use lamp_msgs::RingMarkDrawn;
    let mut said = bus.subscribe_typed(RingMarkDrawn::TOPIC, "control", RingMarkDrawn::TYPE)?;
    let seen: Arc<Mutex<std::collections::HashMap<String, std::time::Instant>>> = Arc::default();
    let into = seen.clone();
    std::thread::spawn(move || {
        loop {
            match said.recv(std::time::Duration::from_millis(200)) {
                Ok(Some(message)) => {
                    // The ring's word only (Thirteen's P3 on #4521).
                    if message.header.source == RingMarkDrawn::SOURCE
                        && let Ok(drawn) = message.parse::<RingMarkDrawn>()
                        && drawn.clock_id == clock_id
                        && let Ok(mut seen) = into.lock()
                    {
                        seen.insert(drawn.source, std::time::Instant::now());
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("lamp-control: the ring's word on its mark is lost: {error}");
                    return;
                }
            }
        }
    });
    Ok(Arc::new(move |client: &str| {
        seen.lock()
            .ok()
            .and_then(|seen| seen.get(&format!("control:{client}")).copied())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_line_names_the_pin_by_its_first_eight_characters_only() {
        let pin = "0123456789abcdef".repeat(4);
        let identity = cert::Identity {
            cert: Vec::new(),
            key: Vec::new(),
            pin: pin.clone(),
        };
        let line = started_line("0.0.0.0:7731", 2, &identity);
        assert_eq!(
            line,
            "lamp-control: on, 0.0.0.0:7731, 2 paired, certificate pin starts 01234567"
        );
        assert!(!line.contains(&pin[..9]));
    }
}
