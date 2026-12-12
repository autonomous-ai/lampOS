// Shared application body; the ordinary binary supplies Reporter::start.
use lamp_memory::{
    health::{CountSource, Reporter, State},
    server::{self, Server},
    store::{LocalTime, Options, Store, private_dir},
    tiers,
};
use std::{
    ffi::OsString,
    io::{self, Write},
    panic::Location,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: lamp-memory --dir ABSOLUTE_DIR --socket ABSOLUTE_SOCKET_PATH [--keep-days N] [--utc-offset-minutes M | --zone system|NAME] [--memory-days [--taste-rules]] [--bus-root ABSOLUTE_DIR] [--forget-socket ABSOLUTE_SOCKET_PATH --forget-group NAME]";

const HELP: &str = "Keeps what the lamp remembers under --dir, a directory only its owner can enter (made\nwith mode 0700 if it is not there; refused if its group or everyone can enter it).\nThe default stores a journal file for each local day and a kept file per person.\n--memory-days opts into SQLite, ranked search and linked observations, importing and\nremoving the old files before serving. That directory then requires --memory-days;\nno model is configured or called. See docs/memory-days.md before enabling it.\n--taste-rules (with --memory-days) keeps a known person's stated tastes (\"I love coffee\",\n\"tôi thích phở\") as observations in their own words, by code rules, with no model.\nAnswers one JSON object per line on --socket (mode 0600), with ready beside the\nsocket while taking requests. --keep-days N (default 30, at least 1): delete journal\ndays more than N days before today. --utc-offset-minutes M (default 0, -720 to 840):\nminutes east of UTC for day boundaries, the same all year. --zone system takes the\nlamp's own time zone (/etc/localtime, written at setup) at each moment, across daylight\nsaving and a zone setup changes while it runs; --zone NAME names one. Not both.\n--bus-root ABSOLUTE_DIR opts into a memory health report once a second. The bus\nis optional and cannot hold the request loop; without this flag no reports run.\nWith it, each forget of everything kept under a person is told on memory/forgot.\n--forget-socket ABSOLUTE_SOCKET_PATH --forget-group NAME (both or neither) opens a\nsecond socket, mode 0660 and owned by group NAME from /etc/group, that takes only\n{\"op\":\"forget_person\",\"person\":ID}: the app's removal of a person, and\n{\"op\":\"forget_app_facts\",\"source\":\"app:NAME\"}: lamp-control's removal of an app.\nLAMP_MEMORY_LINKED_SOCKET=on (with --memory-days; off unless set) opens linked.sock\nbeside --socket, mode 0660 for group lampos-linked, that takes only linked_record:\nan agent's record, kept for the owner of the task row it names (docs/memory-days.md).\nSee docs/memory.md.";

#[derive(Debug, Eq, PartialEq)]
struct Arguments {
    dir: PathBuf,
    socket: PathBuf,
    keep_days: u32,
    utc_offset_minutes: i32,
    zone: Option<String>,
    memory_days: bool,
    /// `--taste-rules`, only with `--memory-days`: plan C, step A.
    taste_rules: bool,
    bus_root: Option<PathBuf>,
    /// The app's narrow socket and the group it is for: both or neither.
    forget: Option<(PathBuf, String)>,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, &'static str> {
    let mut args = args.into_iter();
    let (mut dir, mut socket, mut keep_days, mut utc_offset_minutes) = (None, None, None, None);
    let mut memory_days = false;
    let mut taste_rules = false;
    let (mut bus_root, mut zone) = (None, None);
    let (mut forget_socket, mut forget_group) = (None::<PathBuf>, None::<String>);
    while let Some(key) = args.next() {
        if key == "--help" {
            let alone = dir.is_none()
                && socket.is_none()
                && keep_days.is_none()
                && utc_offset_minutes.is_none()
                && zone.is_none()
                && !memory_days
                && !taste_rules
                && bus_root.is_none()
                && forget_socket.is_none()
                && forget_group.is_none()
                && args.next().is_none();
            return if alone {
                Ok(None)
            } else {
                Err("--help must be used alone")
            };
        }
        if key == "--memory-days" {
            if memory_days {
                return Err("an option was given twice");
            }
            memory_days = true;
            continue;
        }
        if key == "--taste-rules" {
            if taste_rules {
                return Err("an option was given twice");
            }
            taste_rules = true;
            continue;
        }
        let known = matches!(
            key.to_str(),
            Some(
                "--dir"
                    | "--socket"
                    | "--keep-days"
                    | "--utc-offset-minutes"
                    | "--zone"
                    | "--bus-root"
                    | "--forget-socket"
                    | "--forget-group"
            )
        );
        if !known {
            return Err("unknown option");
        }
        let value = args.next().ok_or("every option requires a value")?;
        match key.to_str() {
            Some("--dir") if dir.is_none() => dir = Some(PathBuf::from(value)),
            Some("--socket") if socket.is_none() => socket = Some(PathBuf::from(value)),
            Some("--bus-root") if bus_root.is_none() => bus_root = Some(PathBuf::from(value)),
            Some("--forget-socket") if forget_socket.is_none() => {
                forget_socket = Some(PathBuf::from(value));
            }
            Some("--forget-group") if forget_group.is_none() => {
                let name = value.to_str().filter(|name| {
                    !name.is_empty() && !name.contains([':', '\n']) && !name.trim().is_empty()
                });
                forget_group = Some(name.ok_or("--forget-group is a group's name")?.to_owned());
            }
            Some("--zone") if zone.is_none() => {
                let name = value.to_str().filter(|name| !name.is_empty());
                zone = Some(
                    name.ok_or("--zone is system or a time zone's name")?
                        .to_owned(),
                );
            }
            Some("--keep-days") if keep_days.is_none() => {
                let days = value.to_str().and_then(|value| value.parse::<u32>().ok());
                keep_days = Some(
                    days.filter(|days| *days >= 1)
                        .ok_or("--keep-days is a whole number of days, at least 1")?,
                );
            }
            Some("--utc-offset-minutes") if utc_offset_minutes.is_none() => {
                let minutes = value.to_str().and_then(|value| value.parse::<i32>().ok());
                utc_offset_minutes = Some(
                    minutes
                        .filter(|minutes| (-720..=840).contains(minutes))
                        .ok_or("--utc-offset-minutes is a whole number from -720 to 840")?,
                );
            }
            _ => return Err("an option was given twice"),
        }
    }
    let forget = match (forget_socket, forget_group) {
        (Some(socket), Some(group)) => Some((socket, group)),
        (None, None) => None,
        _ => return Err("--forget-socket and --forget-group are both given or neither"),
    };
    if taste_rules && !memory_days {
        return Err("--taste-rules needs --memory-days");
    }
    if zone.is_some() && utc_offset_minutes.is_some() {
        return Err("--zone and --utc-offset-minutes are one or the other");
    }
    let arguments = Arguments {
        dir: dir.ok_or("--dir is required")?,
        socket: socket.ok_or("--socket is required")?,
        keep_days: keep_days.unwrap_or(30),
        utc_offset_minutes: utc_offset_minutes.unwrap_or(0),
        zone,
        memory_days,
        taste_rules,
        bus_root,
        forget,
    };
    if !arguments.dir.is_absolute() || !arguments.socket.is_absolute() {
        return Err("--dir and --socket are absolute paths");
    }
    if arguments.socket.file_name().is_none() {
        return Err("--socket is the path of a socket file");
    }
    if let Some((socket, _)) = &arguments.forget {
        if !socket.is_absolute() || socket.file_name().is_none() {
            return Err("--forget-socket is the absolute path of a socket file");
        }
        if *socket == arguments.socket {
            return Err("--forget-socket is not the --socket path");
        }
    }
    if arguments
        .bus_root
        .as_ref()
        .is_some_and(|root| !root.is_absolute())
    {
        return Err("--bus-root is an absolute path");
    }
    Ok(Some(arguments))
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// One line to the journal. A journal that has gone away is no reason for
/// the memory to stop.
fn log(line: &str) {
    let _ = writeln!(io::stderr(), "lamp-memory: {line}");
}

fn run(
    arguments: &Arguments,
    start_reporter: impl FnOnce(PathBuf, CountSource) -> io::Result<Reporter>,
) -> io::Result<()> {
    // The socket first, so that a second process started by mistake stops
    // here, before it has touched the store; the store before `ready`.
    let mut server = Server::bind(&arguments.socket)?;
    // The narrow socket, for one group: `forget_person` and an app's
    // `forget_app_facts` only. One
    // that can't be made (no such group, or a group memory's user can't
    // give, EPERM) is said and left out: memory itself still serves, and
    // the app's removal answers that memory was kept (the reviewer-lead's
    // P3 on #2563).
    if let Some((socket, group)) = &arguments.forget
        && let Err(error) = lamp_memory::server::group_named(group)
            .and_then(|gid| server.open_forget_socket(socket, gid))
    {
        eprintln!("lamp-memory: the forget socket is not open: {error}");
    }
    open_linked(arguments, &mut server, std::env::var(server::LINKED_SWITCH).ok());
    // Each forget of everything kept under a person is told on the bus
    // (`memory/forgot`), for the lamp's other parts to let theirs go too.
    if let Some(root) = arguments.bus_root.as_ref() {
        match lamp_memory::forgot::ForgotOut::on(root) {
            Ok(out) => server = server.telling_forgets(out),
            Err(_) => log("forgets are not told: the bus could not be opened"),
        }
    }
    let mut reporter = arguments.bus_root.as_ref().and_then(|root| {
        start_reporter(
            root.clone(),
            if arguments.memory_days {
                CountSource::Days
            } else {
                CountSource::Legacy(arguments.dir.clone())
            },
        )
        .inspect_err(|_| log("health worker could not start; serving without reports"))
        .ok()
    });
    if reporter.is_none() && arguments.bus_root.is_none() {
        // Said once, from what was made, so that the journal, and a test,
        // can tell that reports are off rather than wait to see none.
        log("health reports off: no --bus-root");
    }
    let result = serve(arguments, server, reporter.as_ref().map(Reporter::state));
    if let Some(reporter) = &mut reporter {
        reporter.finish(result.is_err());
    }
    result
}

/// `linked.sock` beside `--socket` (the linked-service memory plan, slice
/// 1b), only with `LAMP_MEMORY_LINKED_SOCKET=on` and `--memory-days`, for
/// the group `lampos-linked`. Off, nothing is said; on but not opened (no
/// Days, no such group, a group memory's user can't give), it is said once
/// and memory serves as always.
fn open_linked(arguments: &Arguments, server: &mut Server, switch: Option<String>) {
    match server::linked_switch(switch.as_deref()) {
        Some(false) => {}
        None => log("LAMP_MEMORY_LINKED_SOCKET is not on or off; the linked socket stays closed"),
        Some(true) if !arguments.memory_days => {
            log("LAMP_MEMORY_LINKED_SOCKET needs --memory-days; the linked socket stays closed");
        }
        Some(true) => {
            let socket = arguments
                .socket
                .with_file_name(server::LINKED_SOCKET_NAME);
            match server::group_named(server::LINKED_GROUP)
                .and_then(|gid| server.open_linked_socket(&socket, gid))
            {
                Ok(()) => log(&format!("linked socket open at {}", socket.display())),
                Err(error) => log(&format!("the linked socket is not open: {error}")),
            }
        }
    }
}

/// The zone, or the offset (0 unless given): an unknown zone ends the start,
/// never a silent UTC (#820).
fn local(arguments: &Arguments) -> io::Result<LocalTime> {
    match &arguments.zone {
        Some(zone) => LocalTime::zone(zone),
        None => Ok(LocalTime::Offset(arguments.utc_offset_minutes)),
    }
}

/// The start line with `--memory-days`: it names the zone when `--zone` is
/// given, and is the same as before otherwise (#820).
fn days_start_line(arguments: &Arguments) -> String {
    let zone = arguments
        .zone
        .as_ref()
        .map_or_else(String::new, |zone| format!(" zone={zone}"));
    let rules = if arguments.taste_rules {
        " taste_rules=on"
    } else {
        ""
    };
    format!("started memory_days=true{zone}{rules}; the model adapter is not configured")
}

fn serve(arguments: &Arguments, server: Server, health: Option<&State>) -> io::Result<()> {
    if arguments.memory_days {
        let mut store = lamp_memory::days::Days::open(
            Options {
                dir: arguments.dir.clone(),
                keep_days: arguments.keep_days,
                local: local(arguments)?,
            },
            now_unix_ms(),
        )
        .map_err(io::Error::other)?;
        if arguments.taste_rules {
            store.enable_taste_rules().map_err(io::Error::other)?;
        }
        // #9762: word searches rank by match count, off unless exactly `on`.
        if std::env::var(lamp_memory::days::RANK_MATCH_FIRST_SWITCH).as_deref() == Ok("on") {
            store.enable_rank_match_first();
            log("rank_match_first=on");
        }
        // #9388: about_me answers up to 24 lines, off unless exactly `on`.
        if lamp_memory::summaries::about_me_more_set(
            std::env::var(lamp_memory::summaries::ABOUT_ME_MORE_SWITCH)
                .ok()
                .as_deref(),
        ) {
            store.enable_about_me_more();
            log("about_me_more=on");
        }
        // #9774: about_me answers fact and thread lines too, off unless exactly `on`
        // (`about_me_more_set` is the shared exactly-`on` check, not MORE's).
        if lamp_memory::summaries::about_me_more_set(
            std::env::var(lamp_memory::summaries::ABOUT_ME_THREADS_SWITCH)
                .ok()
                .as_deref(),
        ) {
            store.enable_about_me_threads();
            log("about_me_threads=on");
        }
        // Meaning search (#9388), off unless LAMP_MEMORY_SEMANTIC=on. One
        // that can't start is said, and memory serves on without it.
        match lamp_memory::semantic::from_env(|key| std::env::var(key).ok()) {
            Ok(None) => {}
            Ok(Some(backend)) => {
                let name = backend.name();
                match store.enable_semantic(backend) {
                    Ok(()) => log(&format!("semantic backend={name}")),
                    Err(error) => log(&format!("semantic search is off: {error}")),
                }
            }
            Err(why) => log(&format!("semantic search is off: {why}")),
        }
        // Keyword, meaning and names ranked together (#9681), off unless
        // the exact `on`.
        if std::env::var(lamp_memory::days::RECALL_FUSED_ENVIRONMENT).as_deref() == Ok("on") {
            store.enable_recall_fused();
            log("recall fused=on");
        }
        // The 2nd and 4th places of a fused search for lines only meaning found, off unless exactly `on`.
        if std::env::var(lamp_memory::days::FUSED_INTERLEAVE_SWITCH).as_deref() == Ok("on") {
            store.enable_fused_interleave();
            log("fused_interleave=on");
        }
        // A found line's later change joins the answer, off unless exactly `on`.
        if std::env::var(lamp_memory::days::CORRECTION_PULL_SWITCH).as_deref() == Ok("on") {
            store.enable_correction_pull();
            log("correction_pull=on");
        }
        if let Some(health) = health {
            health.set_aside(store.set_aside());
            let counts = store
                .enable_health_counts()
                .and_then(|()| store.health_counts());
            health.counts(counts.map_err(io::Error::other));
        }
        log(&days_start_line(arguments));
        // The tiered store beside Days, off unless LAMP_MEMORY_TIERS is set
        // (#4746, docs/memory-design.md). An unknown value is said and the
        // tiers stay off: memory itself starts as always.
        let switch = std::env::var(tiers::SWITCH).ok();
        match tiers::Mode::parse(switch.as_deref()) {
            Ok(Some(mode)) => {
                let options = tiers::Options::new(arguments.dir.clone(), mode, local(arguments)?);
                let mut tiered = tiers::Tiered::start(store, options);
                log(&format!("tiers mode={}", mode.name()));
                return server.run_reporting(&mut tiered, &mut now_unix_ms, &mut log, health);
            }
            Ok(None) => {}
            Err(tiers::UnknownMode) => log("LAMP_MEMORY_TIERS is not off, shadow or on; the tiers stay off"),
        }
        // Off: a forget can't reach a tiered copy an earlier run left.
        if let Some(line) = tiers::clear_left(&arguments.dir, health) {
            log(&line);
        }
        return server.run_reporting(&mut store, &mut now_unix_ms, &mut log, health);
    }
    if std::env::var_os(tiers::SWITCH).is_some_and(|value| value != "off" && !value.is_empty()) {
        log("LAMP_MEMORY_TIERS needs --memory-days; the tiers stay off");
    }
    let mut store = Store::open(
        Options {
            dir: arguments.dir.clone(),
            keep_days: arguments.keep_days,
            local: local(arguments)?,
        },
        now_unix_ms(),
    )?;
    let found = store.found();
    log(&format!(
        "started dir={} socket={} keep_days={} {} people={} skipped_lines={} expired_days={} unfinished_files={}",
        arguments.dir.display(),
        arguments.socket.display(),
        arguments.keep_days,
        match &arguments.zone {
            Some(zone) => format!("zone={zone}"),
            None => format!("utc_offset_minutes={}", arguments.utc_offset_minutes),
        },
        found.people,
        found.skipped_lines,
        found.expired_days,
        found.unfinished_files,
    ));
    server.run_reporting(&mut store, &mut now_unix_ms, &mut log, health)
}

/// A panic's line in the journal: where, and on which thread, never what
/// it said. A panic's message may carry a person's words (third-party code
/// in an embed included), and the journal is no place for them.
fn panic_line(location: Option<&Location<'_>>, thread: Option<&str>) -> String {
    let place = location.map_or_else(
        || "an unknown place".to_owned(),
        |at| format!("{}:{}", at.file(), at.line()),
    );
    format!(
        "lamp-memory: panicked at {place} (thread {})",
        thread.unwrap_or("<unnamed>")
    )
}

/// Replaces the hook `log_relay` chained onto the standard one, which
/// prints the message: this one prints only [`panic_line`], then gives the
/// relay the moment `log_relay`'s own hook gave it.
fn quiet_panics() {
    std::panic::set_hook(Box::new(|info| {
        let line = panic_line(info.location(), std::thread::current().name());
        let _ = writeln!(io::stderr(), "{line}");
        lamp_ipc::log_relay::finish(Duration::from_millis(300));
    }));
}

fn entrypoint(
    start_reporter: impl FnOnce(PathBuf, CountSource) -> io::Result<Reporter>,
) -> ExitCode {
    // Its log lines never block it or end it, and its last ones reach the
    // journal (`lamp_ipc::log_relay`).
    let _log = lamp_ipc::log_relay::guard();
    quiet_panics();
    let arguments = match parse(std::env::args_os().skip(1)) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("lamp-memory: {why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // Before anything else is made: a directory others can enter is the
    // caller's mistake, like a wrong option.
    if let Err(error) = private_dir(&arguments.dir) {
        eprintln!("lamp-memory: {error}");
        return ExitCode::from(2);
    }
    match run(&arguments, start_reporter) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-memory: {error}");
            ExitCode::FAILURE
        }
    }
}
