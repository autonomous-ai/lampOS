//! `pai-npu serve`: the lamp's NPU service (docs/npu.md). Off unless
//! `PAI_NPU=on`: off, it idles until stopped and touches nothing (no
//! socket, no file, no NPU, no network).
//!
//! `pai-npu pack`: the Store's side, the three files a model is served as,
//! signed with the Store's key (as `pai-skills pack --key-file`).
//!
//! With `--faces-socket`, `serve` also runs `faces`, the eyes' face
//! detector, on that second socket for pai-eyes alone (`pai_npu::faces`,
//! #8964), and the eyes' face mesh (`mesh`) and face print (`print`) on the
//! same socket: in the product while `PAI_EYES_NPU` in its own environment
//! is `shadow` or `on` (`,mesh` for the mesh, `,print` for the print,
//! `,asd` for Light-ASD's two encoders, #9157, `,gaze` for the gaze model, `,expression` for the
//! expression read, #1671, `,activity` for the activity read, #10529), the
//! models fetched from the
//! Store as `pose`'s is; for development with `--faces-model` (and
//! `--faces-mesh-model`, `--faces-print-model`, `--faces-asd-visual-model`
//! with `--faces-asd-audio-model`, `--faces-gaze-model`, `--faces-expression-model`,
//! `--faces-activity-model`, `--faces-palm-model` with `--faces-hand-model`), files copied by hand. Without `--faces-socket`, or with it alone and the switch
//! off, nothing of it runs.
//!
//! `pai-npu print-check`: aligned faces kept as files through `print`'s own
//! load, conversion, run and answer, without the socket or a face at the
//! lamp (`pai_npu::print_check`), for a comparison with the CPU's prints.
//!
//! `pai-npu pose`: asks a running service for one JPEG's pose, and
//! `pai-npu status` for what it has, on the bus's `npu/app`, which
//! answers pai-control.service run as `pai` alone: from the lamp's
//! shell, run in that unit's cgroup as `pai` (docs/npu.md).
use pai_npu::{
    BOARD, STATE, SWITCH, faces,
    model::{self, Source, Store},
    on, serve,
    service::{Config, Service},
    vip::{self, Vip},
};
use std::{
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: pai-npu serve [--state DIR] [--bus-root DIR] [--board TARGET]\n\
     \x20                     [--models-url https://HOST/PATH --models-host HOST] [--skills DIR] [--store-key FILE]\n\
     \x20                     [--apps DIR] [--library PATH] [--device PATH] [--idle-s N]\n\
     \x20                     [--faces-socket PATH [--faces-model PATH [--faces-mesh-model PATH] [--faces-print-model PATH]\n\
     \x20                       [--faces-asd-visual-model PATH --faces-asd-audio-model PATH] [--faces-gaze-model PATH] [--faces-expression-model PATH]\n\
     \x20                       [--faces-activity-model PATH] [--faces-palm-model PATH --faces-hand-model PATH]]]\n\
     \x20      pai-npu print-check --model PATH --crops DIR --out DIR [--library PATH] [--device PATH]\n\
     \x20      pai-npu pack --key-file PRIVATE --model FILE --id ID --head HEAD --licence SPDX [--board TARGET] [--op pose|faces|mesh|print|gaze|expression|activity|palm|hand|asd_visual|asd_audio] --out DIR\n\
     \x20      pai-npu pose [--bus-root DIR] JPEG\n\
     \x20      pai-npu status [--bus-root DIR]";

/// How often idle models are let go and installed apps looked at.
const TICK: Duration = Duration::from_secs(10);
/// How often the installed apps are looked at for one that uses `pose`.
const APPS_EVERY: Duration = Duration::from_secs(60);
/// How often the watchdog looks at the NPU's run under way.
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// The exit status when the NPU's run hung (`EX_SOFTWARE`).
const HUNG_EXIT: i32 = 70;
/// How long `pai-npu pose` and `status` wait for their answer, as
/// pai-control waits for a pose.
const CLI_WAIT: Duration = Duration::from_secs(5);

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let result = match command.as_str() {
        "serve" => serve_command(&rest),
        "pack" => pack_command(&rest),
        "pose" | "status" => ask_command(&command, &rest),
        "print-check" => print_check_command(&rest),
        _ => Err(USAGE.to_owned()),
    };
    if let Err(why) = result {
        eprintln!("pai-npu: {why}");
        std::process::exit(2);
    }
}

/// `--flag value` pairs, each flag at most once, from `allowed`; and the
/// words that are not flags.
fn flags(
    args: &[String],
    allowed: &[&str],
) -> Result<(std::collections::BTreeMap<String, String>, Vec<String>), String> {
    let mut found = std::collections::BTreeMap::new();
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if let Some(flag) = arg.strip_prefix("--") {
            if !allowed.contains(&flag) {
                return Err(format!("--{flag} is not a flag here\n{USAGE}"));
            }
            let value = args.next().ok_or(format!("--{flag} needs a value"))?;
            if found.insert(flag.to_owned(), value.clone()).is_some() {
                return Err(format!("--{flag} twice"));
            }
        } else {
            words.push(arg.clone());
        }
    }
    Ok((found, words))
}

fn serve_command(args: &[String]) -> Result<(), String> {
    let (flags, words) = flags(
        args,
        &[
            "socket",
            "state",
            "bus-root",
            "board",
            "models-url",
            "models-host",
            "skills",
            "store-key",
            "apps",
            "library",
            "device",
            "idle-s",
            "faces-socket",
            "faces-model",
            "faces-mesh-model",
            "faces-print-model",
            "faces-asd-visual-model",
            "faces-asd-audio-model",
            "faces-gaze-model",
            "faces-palm-model",
            "faces-hand-model",
            "faces-expression-model",
            "faces-activity-model",
        ],
    )?;
    if !words.is_empty() {
        return Err(USAGE.to_owned());
    }
    if !on(pai_env::var(SWITCH).ok().as_deref()) {
        eprintln!("[pai-npu] {SWITCH} is not on: idle");
        loop {
            std::thread::park();
        }
    }
    let get = |name: &str, default: &str| -> PathBuf {
        flags.get(name).map_or(default.into(), PathBuf::from)
    };
    if flags.contains_key("socket") {
        eprintln!(
            "[pai-npu] --socket is no longer used: pai-control asks on the bus's {} (#10152)",
            pai_msgs::NpuApp::NAME
        );
    }
    let state = get("state", STATE);
    let bus_root = get("bus-root", pai_bus::DEFAULT_ROOT);
    let skills = get("skills", "/var/lib/pai/skills");
    let store_key = get("store-key", pai_skills::package::STORE_KEY);
    let apps_root = get("apps", "/opt/pai/apps");
    let board = flags.get("board").map_or(BOARD, String::as_str);
    // The eyes' switch, read here as the eyes read it: what of `faces`
    // runs when its models come from the Store (#8964).
    let wanted =
        faces::Wanted::parse(pai_env::var(faces::SWITCH).ok().as_deref()).unwrap_or_else(|why| {
            eprintln!("[pai-npu] {why}");
            faces::Wanted::OFF
        });
    let faces_settings = faces::Settings::from_flags(
        flags.get("faces-socket").map(String::as_str),
        flags.get("faces-model").map(String::as_str),
        flags.get("faces-mesh-model").map(String::as_str),
        flags.get("faces-print-model").map(String::as_str),
        wanted,
    )?;
    let faces_settings = faces::Settings::with_asd_paths(
        faces_settings,
        flags.get("faces-asd-visual-model").map(String::as_str),
        flags.get("faces-asd-audio-model").map(String::as_str),
    )?;
    let faces_settings = faces::Settings::with_gaze_path(
        faces_settings,
        flags.get("faces-gaze-model").map(String::as_str),
    )?;
    let faces_settings = faces::Settings::with_hands_paths(
        faces_settings,
        flags.get("faces-palm-model").map(String::as_str),
        flags.get("faces-hand-model").map(String::as_str),
    )?;
    let faces_settings = faces::Settings::with_expression_path(
        faces_settings,
        flags.get("faces-expression-model").map(String::as_str),
    )?;
    let faces_settings = faces::Settings::with_activity_path(
        faces_settings,
        flags.get("faces-activity-model").map(String::as_str),
    )?;
    let source = match (flags.get("models-url"), flags.get("models-host")) {
        (Some(url), Some(host)) => Some(Source::new(url, host)?),
        (None, None) => None,
        _ => return Err("--models-url and --models-host go together".to_owned()),
    };
    let mut config = Config::new(board, source.clone());
    if let Some(idle) = flags.get("idle-s") {
        config.idle = Duration::from_secs(
            idle.parse()
                .map_err(|_| "--idle-s: whole seconds".to_owned())?,
        );
    }
    let backend = Vip {
        library: get("library", vip::LIBRARY),
        device: get("device", vip::DEVICE),
    };
    let faces_backend = Vip {
        library: backend.library.clone(),
        device: backend.device.clone(),
    };
    // The Store for the eyes' models, when they come from it: `pose`'s
    // folder, source, keys and HTTPS client.
    let faces_store = match (&faces_settings, &source) {
        (Some(settings), Some(source)) if settings.from_store() => Some(faces::FromStore {
            store: Store::new(state.join("models")),
            source: source.clone(),
            board: board.to_owned(),
            keys: store_keys(skills.clone(), store_key.clone()),
            channels: channels(),
            spawn: Box::new(|job| {
                std::thread::spawn(job);
            }),
        }),
        _ => None,
    };
    let keys = store_keys(skills, store_key);
    let channels = channels();
    let spawn: pai_npu::service::Spawn = Box::new(|job| {
        std::thread::spawn(job);
    });
    let service = Service::new(
        config,
        Box::new(backend),
        Store::new(state.join("models")),
        keys,
        channels,
        spawn,
    );
    eprintln!(
        "[pai-npu] serving {} on the bus for {} only (board {board}, models {})",
        pai_msgs::NpuApp::NAME,
        pai_msgs::NpuApp::CALLERS[0].unit,
        source
            .as_ref()
            .map_or("not set", |source| source.base.as_str())
    );
    let bus = pai_bus::Bus::new(bus_root.clone()).map_err(|e| e.to_string())?;
    let conditions: Arc<dyn Fn() -> pai_npu::service::Conditions + Send + Sync> =
        Arc::new(move || serve::conditions(&bus_root));
    // `faces`, for pai-eyes alone, on its own socket and thread (#8964).
    let faces = match faces_settings {
        None => None,
        // Its models from the Store with no --models-url: `pose` and the
        // rest serve on, and the eyes use the CPU's.
        Some(settings) if settings.from_store() && faces_store.is_none() => {
            eprintln!(
                "[pai-npu] faces: {} asks for it, but its models come from the Store and no --models-url is set: not served",
                faces::SWITCH
            );
            None
        }
        Some(settings) => {
            // The eyes' body (`humans/bodies/tracked`): their input run by
            // this service's `pose`, its model, rules and heat budget.
            let posing = service.clone();
            let pose: faces::Pose = Arc::new(move |rgb, now, conditions| {
                posing.pose_rgb(
                    faces::POSE_CLIENT,
                    rgb,
                    (faces::POSE_SIDE, faces::POSE_SIDE),
                    now,
                    conditions,
                )
            });
            Some(start_faces(
                &settings,
                faces_backend,
                faces_store,
                conditions.clone(),
                Some(pose),
            )?)
        }
    };
    pai_npu::services::start(bus, service.clone(), faces.clone(), conditions.clone())
        .map_err(|e| format!("NPU bus services: {e}"))?;
    let ticking = service.clone();
    std::thread::spawn(move || {
        let mut apps_at: Option<Instant> = None;
        loop {
            let now = Instant::now();
            ticking.tick(now);
            // A newer model the Store offers, at most each 6 h.
            ticking.refresh(now);
            if apps_at.is_none_or(|at| now >= at + APPS_EVERY) {
                apps_at = Some(now);
                serve::apps_tick(&ticking, &apps_root, now);
            }
            std::thread::sleep(TICK);
        }
    });
    // The watchdog: a run or a load of the NPU past its deadline has hung, holding
    // the net's lock and every ask behind it, and only a new process lets
    // the driver go. It exits, and systemd (`Restart=on-failure`) starts
    // the service again.
    let watched = service.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(WATCH_EVERY);
            let now = Instant::now();
            if let Some(taken) = watched
                .hung(now)
                .or_else(|| faces.as_ref().and_then(|faces| faces.hung(now)))
            {
                eprintln!(
                    "[pai-npu] the NPU's run or load has taken {} ms, past its deadline: exiting for a restart",
                    taken.as_millis()
                );
                std::process::exit(HUNG_EXIT);
            }
        }
    });
    drop((service, conditions));
    // Every call is served on its own thread: this one only waits.
    loop {
        std::thread::park();
    }
}

/// Binds `faces`' socket (mode 0600, in the service's own 0700 folder) and
/// serves it on a thread of its own, the model loaded first so the eyes'
/// first look does not wait for it.
fn start_faces(
    settings: &faces::Settings,
    backend: Vip,
    from_store: Option<faces::FromStore>,
    conditions: Arc<dyn Fn() -> pai_npu::service::Conditions + Send + Sync>,
    pose: Option<faces::Pose>,
) -> Result<Arc<faces::Faces>, String> {
    let faces = faces::Faces::from_settings(
        faces::Config::default(),
        settings,
        Box::new(backend),
        from_store,
    )?;
    let socket = &settings.socket;
    let _ = std::fs::remove_file(socket);
    let listener =
        UnixListener::bind(socket).map_err(|error| format!("{}: {error}", socket.display()))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    let said = |origin: &faces::Origin| match origin {
        faces::Origin::Path(path) => path.display().to_string(),
        faces::Origin::Store => "from the Store".to_owned(),
    };
    eprintln!(
        "[pai-npu] faces on {} for {} only (model {}{}{}{}{}{}{})",
        socket.display(),
        faces::EYES_UNIT,
        said(&settings.model),
        settings
            .mesh_model
            .as_ref()
            .map_or(String::new(), |mesh| format!(", mesh {}", said(mesh))),
        settings
            .print_model
            .as_ref()
            .map_or(String::new(), |print| format!(", print {}", said(print))),
        settings
            .asd_models
            .as_ref()
            .map_or(String::new(), |(visual, audio)| format!(
                ", Light-ASD visual {} and audio {}",
                said(visual),
                said(audio)
            )),
        settings
            .hands_models
            .as_ref()
            .map_or(String::new(), |(palm, hand)| format!(
                ", hands' palm {} and hand {}",
                said(palm),
                said(hand)
            )),
        settings
            .expression_model
            .as_ref()
            .map_or(String::new(), |expression| format!(
                ", expression {}",
                said(expression)
            )),
        settings
            .activity_model
            .as_ref()
            .map_or(String::new(), |activity| format!(
                ", activity {}",
                said(activity)
            ))
    );
    let may = faces::eyes_only(Some(rustix::process::geteuid().as_raw()));
    let serving = faces.clone();
    std::thread::spawn(move || {
        let _ = serving.preload(Instant::now());
        faces::serve_posing(listener, serving, conditions, may, faces::WAIT, pose);
    });
    Ok(faces)
}

/// The Store's keys, read again at each fetch and load
/// (`pai_skills::package::store_keys`).
fn store_keys(skills: PathBuf, store_key: PathBuf) -> pai_npu::service::Keys {
    Box::new(move || pai_skills::package::store_keys(&skills, &store_key))
}

/// A new HTTPS client to the Store for each fetch.
fn channels() -> pai_npu::service::Channels {
    Box::new(|| {
        pai_update::fetch::Web::within(
            Duration::from_secs(10),
            Duration::from_secs(30),
            Duration::from_secs(300),
        )
        .map(|web| Box::new(web) as Box<dyn pai_update::fetch::Channel + Send>)
        .map_err(|error| format!("no HTTPS client: {error}"))
    })
}

/// `print-check`: the kept aligned faces in `--crops` through `print`'s own
/// path with the model at `--model` (pinned as `serve` pins it), each print
/// written to `--out`.
fn print_check_command(args: &[String]) -> Result<(), String> {
    let (flags, words) = flags(args, &["model", "crops", "out", "library", "device"])?;
    if !words.is_empty() {
        return Err(USAGE.to_owned());
    }
    let need = |name: &str| {
        flags
            .get(name)
            .map(PathBuf::from)
            .ok_or(format!("--{name} is needed\n{USAGE}"))
    };
    let (model, crops, out) = (need("model")?, need("crops")?, need("out")?);
    let backend = Vip {
        library: flags
            .get("library")
            .map_or(vip::LIBRARY.into(), PathBuf::from),
        device: flags
            .get("device")
            .map_or(vip::DEVICE.into(), PathBuf::from),
    };
    // The detector's slot is never asked, so its model is never loaded.
    let faces = faces::Faces::with_models(
        pai_npu::print_check::config(),
        PathBuf::new(),
        None,
        Some(model),
        Box::new(backend),
    );
    let summary = pai_npu::print_check::run(&faces, &crops, &out)?;
    println!("{}", summary.line());
    for (name, why) in summary.refused.iter().take(5) {
        println!("refused {name}: {why}");
    }
    if summary.printed == 0 {
        return Err("no face was printed".to_owned());
    }
    Ok(())
}

fn pack_command(args: &[String]) -> Result<(), String> {
    let (flags, words) = flags(
        args,
        &[
            "key-file", "model", "id", "head", "licence", "board", "op", "out",
        ],
    )?;
    let need = |name: &str| {
        flags
            .get(name)
            .cloned()
            .ok_or(format!("--{name} is needed\n{USAGE}"))
    };
    if !words.is_empty() {
        return Err(USAGE.to_owned());
    }
    let key = std::fs::read_to_string(need("key-file")?).map_err(|error| error.to_string())?;
    let path = PathBuf::from(need("model")?);
    let file = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("--model: a file's name")?;
    let op = flags.get("op").map_or("pose", String::as_str);
    let board = flags.get("board").map_or(BOARD, String::as_str);
    let manifest = model::manifest_for(
        name,
        &file,
        &need("id")?,
        op,
        &need("head")?,
        board,
        &need("licence")?,
    );
    manifest.check(op, board)?;
    let (manifest_bytes, signature) = model::pack(&key, &manifest)?;
    let out = PathBuf::from(need("out")?);
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    for (file_name, bytes) in [
        (model::MANIFEST, manifest_bytes.as_slice()),
        (model::SIGNATURE, signature.as_slice()),
        (name, file.as_slice()),
    ] {
        std::fs::write(out.join(file_name), bytes).map_err(|error| error.to_string())?;
    }
    println!(
        "{}: {} {} bytes sha256 {}",
        out.display(),
        manifest.id,
        manifest.size,
        manifest.sha256
    );
    Ok(())
}

fn ask_command(command: &str, args: &[String]) -> Result<(), String> {
    let (flags, words) = flags(args, &["socket", "bus-root"])?;
    if flags.contains_key("socket") {
        eprintln!("pai-npu: --socket is no longer used: pai-npu is asked on the bus's npu/app");
    }
    let (body, jpeg) = if command == "status" {
        if !words.is_empty() {
            return Err(USAGE.to_owned());
        }
        (serde_json::json!({"op": "status"}), None)
    } else {
        let [jpeg] = words.as_slice() else {
            return Err(USAGE.to_owned());
        };
        let bytes = std::fs::read(jpeg).map_err(|error| format!("{jpeg}: {error}"))?;
        (
            serde_json::json!({"op": "pose", "client": "pai-npu"}),
            Some(bytes),
        )
    };
    let root = flags
        .get("bus-root")
        .map_or(pai_bus::DEFAULT_ROOT.into(), PathBuf::from);
    let bus = pai_bus::Bus::new(root).map_err(|error| error.to_string())?;
    let mut client = pai_bus::service::Client::new_private_from(
        &bus,
        pai_msgs::NpuApp::NAME,
        pai_msgs::NpuApp::STEM,
        "npu_cli",
        pai_msgs::NPU_SERVER,
    )
    .map_err(|error| format!("{}: {error}", pai_msgs::NpuApp::NAME))?;
    let call = format!("cli.{}", std::process::id());
    let (answer, _) = client
        .call_attached(&call, &body, jpeg.as_deref(), 0, CLI_WAIT)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::PermissionDenied => format!(
                "no answer: {} answers only {} run as pai ({error})",
                pai_msgs::NpuApp::NAME,
                pai_msgs::NpuApp::CALLERS[0].unit
            ),
            _ => format!("{}: {error}", pai_msgs::NpuApp::NAME),
        })?;
    println!("{answer}");
    Ok(())
}
