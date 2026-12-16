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
//! `,asd` for Light-ASD's two encoders, #9157), the models fetched from the
//! Store as `pose`'s is; for development with `--faces-model` (and
//! `--faces-mesh-model`, `--faces-print-model`, `--faces-asd-visual-model`
//! with `--faces-asd-audio-model`), files copied by hand. Without `--faces-socket`, or with it alone and the switch
//! off, nothing of it runs.
//!
//! `pai-npu print-check`: aligned faces kept as files through `print`'s own
//! load, conversion, run and answer, without the socket or a face at the
//! lamp (`pai_npu::print_check`), for a comparison with the CPU's prints.
//!
//! `pai-npu pose`: asks a running service for one JPEG's pose, and
//! `pai-npu status` for what it has, through the socket pai-control uses.
//! The service answers pai-control alone (`serve::control_only`): from the
//! lamp's shell they are answered only when run in pai-control's cgroup as
//! pai (docs/npu.md, "Ops and answers"); otherwise they say no answer.
use pai_npu::{
    BOARD, SOCKET, STATE, SWITCH, faces,
    model::{self, Source, Store},
    on, serve,
    service::{Config, Service},
    vip::{self, Vip},
};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener, net::UnixStream},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: pai-npu serve [--socket PATH] [--state DIR] [--bus-root DIR] [--board TARGET]\n\
     \x20                     [--models-url https://HOST/PATH --models-host HOST] [--skills DIR] [--store-key FILE]\n\
     \x20                     [--apps DIR] [--library PATH] [--device PATH] [--idle-s N]\n\
     \x20                     [--faces-socket PATH [--faces-model PATH [--faces-mesh-model PATH] [--faces-print-model PATH]\n\
     \x20                       [--faces-asd-visual-model PATH --faces-asd-audio-model PATH]]]\n\
     \x20      pai-npu print-check --model PATH --crops DIR --out DIR [--library PATH] [--device PATH]\n\
     \x20      pai-npu pack --key-file PRIVATE --model FILE --id ID --head HEAD --licence SPDX [--board TARGET] [--op pose|faces|mesh|print|asd_visual|asd_audio] --out DIR\n\
     \x20      pai-npu pose [--socket PATH] JPEG\n\
     \x20      pai-npu status [--socket PATH]";

/// How often idle models are let go and installed apps looked at.
const TICK: Duration = Duration::from_secs(10);
/// How often the installed apps are looked at for one that uses `pose`.
const APPS_EVERY: Duration = Duration::from_secs(60);
/// How often the watchdog looks at the NPU's run under way.
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// The exit status when the NPU's run hung (`EX_SOFTWARE`).
const HUNG_EXIT: i32 = 70;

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
    let socket = get("socket", SOCKET);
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
    let _ = std::fs::remove_file(&socket);
    let listener =
        UnixListener::bind(&socket).map_err(|error| format!("{}: {error}", socket.display()))?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    eprintln!(
        "[pai-npu] serving {} (board {board}, models {})",
        socket.display(),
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
        Some(settings) => Some(start_faces(
            &settings,
            faces_backend,
            faces_store,
            conditions.clone(),
        )?),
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
    // npu.sock's callers: pai-control.service as this service's own user
    // alone, as the kernel names each (#10152).
    let callers = serve::control_only(Some(rustix::process::geteuid().as_raw()));
    serve::serve(listener, service, conditions, callers);
    Ok(())
}

/// Binds `faces`' socket (mode 0600, in the service's own 0700 folder) and
/// serves it on a thread of its own, the model loaded first so the eyes'
/// first look does not wait for it.
fn start_faces(
    settings: &faces::Settings,
    backend: Vip,
    from_store: Option<faces::FromStore>,
    conditions: Arc<dyn Fn() -> pai_npu::service::Conditions + Send + Sync>,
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
        "[pai-npu] faces on {} for {} only (model {}{}{}{})",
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
            ))
    );
    let may = faces::eyes_only(Some(rustix::process::geteuid().as_raw()));
    let serving = faces.clone();
    std::thread::spawn(move || {
        let _ = serving.preload(Instant::now());
        faces::serve(listener, serving, conditions, may);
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
    let (flags, words) = flags(args, &["socket"])?;
    let socket = flags.get("socket").map_or(SOCKET.into(), PathBuf::from);
    let line = if command == "status" {
        serde_json::json!({"op": "status"})
    } else {
        let [jpeg] = words.as_slice() else {
            return Err(USAGE.to_owned());
        };
        let bytes = std::fs::read(jpeg).map_err(|error| format!("{jpeg}: {error}"))?;
        use base64::Engine;
        serde_json::json!({"op": "pose", "client": "pai-npu",
            "jpeg": base64::engine::general_purpose::STANDARD.encode(bytes)})
    };
    let mut stream =
        UnixStream::connect(&socket).map_err(|error| format!("{}: {error}", socket.display()))?;
    // A caller the service doesn't take is closed before its line is read:
    // its write may be cut short, and its answer is none.
    let wrote = writeln!(stream, "{line}");
    let answer = read_answer(&socket, wrote, BufReader::new(stream))?;
    print!("{answer}");
    Ok(())
}

fn read_answer(
    socket: &std::path::Path,
    wrote: std::io::Result<()>,
    mut reader: impl BufRead,
) -> Result<String, String> {
    let mut answer = String::new();
    let read = reader.read_line(&mut answer);
    if answer.trim().is_empty() {
        let why = match (wrote, read) {
            (Err(error), _) | (_, Err(error)) => format!(" ({error})"),
            _ => String::new(),
        };
        return Err(format!(
            "{}: no answer{why}: it answers only {} run as pai-npu's own user (docs/npu.md, \"Ops and answers\")",
            socket.display(),
            serve::CONTROL_UNIT
        ));
    }
    // read_line can leave a valid UTF-8 prefix in the buffer on failure.
    wrote.and(read).map_err(|error| error.to_string())?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::read_answer;
    use std::io::{self, BufReader, Read};
    use std::path::Path;

    const SOCKET: &str = "/run/pai-npu/npu.sock";

    #[test]
    fn a_partial_line_then_a_read_error_is_not_an_answer() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("read failed"))
            }
        }
        let reader = BufReader::new(br#"{"ok":"#.as_slice().chain(Failed));
        assert_eq!(
            read_answer(Path::new(SOCKET), Ok(()), reader).unwrap_err(),
            "read failed"
        );
    }

    #[test]
    fn a_reply_does_not_hide_a_failed_write() {
        let wrote = Err(io::Error::other("write failed"));
        assert_eq!(
            read_answer(Path::new(SOCKET), wrote, "reply\n".as_bytes()).unwrap_err(),
            "write failed"
        );
    }

    #[test]
    fn an_empty_refusal_names_the_allowed_caller() {
        let error = read_answer(Path::new(SOCKET), Ok(()), io::empty()).unwrap_err();
        assert!(error.contains("no answer"));
        assert!(error.contains("pai-control.service"));
    }

    #[test]
    fn a_complete_reply_keeps_its_newline() {
        let reply = "{\"ok\":true}\n";
        assert_eq!(
            read_answer(Path::new(SOCKET), Ok(()), reply.as_bytes()).unwrap(),
            reply
        );
    }
}
