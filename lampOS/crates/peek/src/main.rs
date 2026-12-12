//! `lamp-peek`: the read-only page on an office lamp (#2141, docs/peek.md).
//! Off unless `LAMP_PEEK=on`. Answers on `LAMP_PEEK_LISTEN` (127.0.0.1:8077
//! unless set); anywhere but this machine only with a token, from
//! `$CREDENTIALS_DIRECTORY/peek-token` (`LoadCredential=peek-token:...`).
//! `LAMP_PEEK=monitor` is monitor mode instead (#5883): on 0.0.0.0:80
//! unless set, to the local network only, by one-time codes from the admin
//! socket (`LAMP_PEEK_ADMIN_SOCKET`), never the token. In monitor mode
//! the turns are kept 7 days in `$STATE_DIRECTORY/turns.jsonl` (#9211);
//! in any other mode, the switch off too, that file is removed at start.
use lamp_bus::Bus;
use lamp_peek::{
    DEFAULT_LISTEN, DEFAULT_SESSIONS, LISTEN, SESSIONS, SWITCH, TOKEN_CREDENTIAL, check_listen,
    history::{self, History},
    monitor::{self, Monitor},
    monitor_mode,
    serve::{self, Peek},
    switched_on,
    timeline::Timeline,
    units,
    watch::{self, Seen},
    words,
};
use std::{
    env,
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// The token from systemd's credentials, if it gave one.
fn token() -> Option<String> {
    let directory = env::var_os("CREDENTIALS_DIRECTORY")?;
    let text = std::fs::read_to_string(PathBuf::from(directory).join(TOKEN_CREDENTIAL)).ok()?;
    let token = text.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

/// lamp-peek's own folder: its admin socket's (`/run/lampos-peek` unless
/// `LAMP_PEEK_ADMIN_SOCKET` says), where monitor mode's flag and words
/// socket are too (#9211).
fn own_folder() -> PathBuf {
    let admin = env::var_os(monitor::ADMIN_SOCKET).map_or_else(
        || PathBuf::from(monitor::DEFAULT_ADMIN_SOCKET),
        PathBuf::from,
    );
    admin
        .parent()
        .map_or_else(|| PathBuf::from("/run/lampos-peek"), PathBuf::from)
}

fn main() -> ExitCode {
    let switch = env::var(SWITCH).ok();
    let monitor = monitor_mode(switch.as_deref());
    // Words are kept on the lamp in monitor mode only (#9211): in any
    // other mode, off too, the kept turns go before anything else, so the
    // lamp's next start after the owner's Off removes them.
    let kept = env::var_os(history::STATE_DIRECTORY)
        .map(|folder| PathBuf::from(folder).join(history::FILE));
    if !monitor && let Some(kept) = &kept {
        history::forget(kept);
    }
    let kept = kept.filter(|_| monitor);
    // Monitor mode (#9211, said on `peek/monitor` since #10152): said off
    // in any other mode before anything else, so words stop with the mode;
    // said on only once its words socket listens ([`run`]).
    if !monitor {
        drop(words::Mode::say(lamp_bus::Bus::from_environment(), false));
    }
    if !monitor && !switched_on(switch.as_deref()) {
        eprintln!("lamp-peek: off ({SWITCH} is not on)");
        return ExitCode::SUCCESS;
    }
    let default_listen = if monitor {
        monitor::DEFAULT_LISTEN
    } else {
        DEFAULT_LISTEN
    };
    let listen = env::var(LISTEN).unwrap_or_else(|_| default_listen.to_owned());
    let Ok(listen) = listen.parse::<SocketAddr>() else {
        eprintln!("lamp-peek: {LISTEN}={listen} is not an address and port");
        return ExitCode::from(2);
    };
    // Monitor mode drops the static token for one-time codes.
    let token = if monitor { None } else { token() };
    if !monitor && let Err(why) = check_listen(listen, token.as_deref()) {
        eprintln!("lamp-peek: {why}");
        return ExitCode::from(2);
    }
    let monitor = monitor.then(|| Arc::new(Monitor::new(monitor::own_names())));
    let monitoring = monitor.is_some();
    let ran = run(listen, token, monitor, kept);
    // Its words end with it, whatever stopped it (#9211): said off again.
    if monitoring {
        drop(words::Mode::say(lamp_bus::Bus::from_environment(), false));
    }
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-peek: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    listen: SocketAddr,
    token: Option<String>,
    monitor: Option<Arc<Monitor>>,
    kept: Option<PathBuf>,
) -> std::io::Result<()> {
    let bus = Bus::from_environment()?;
    if let Some(monitor) = &monitor {
        let path = env::var_os(monitor::ADMIN_SOCKET).map_or_else(
            || PathBuf::from(monitor::DEFAULT_ADMIN_SOCKET),
            PathBuf::from,
        );
        let admin = monitor::bind_admin(&path)?;
        let monitor = Arc::clone(monitor);
        // Ends with the process.
        thread::Builder::new()
            .name("lamp-peek-admin".into())
            .spawn(move || monitor::admin(&admin, &monitor))?;
    }
    let mode = if monitor.is_some() {
        "dev monitor, local network only"
    } else {
        "read-only"
    };
    // Words heard and said are kept in monitor mode only.
    let mut timeline = Timeline::new(monitor.is_some());
    // And there, the turns kept before a restart come back (#9211).
    let writing = match &kept {
        Some(path) => {
            let mut file = History::new(path.clone(), history::MOST_BYTES);
            let back = file.load(history::now_unix_ms(), lamp_peek::timeline::KEPT);
            let counts = file.counts();
            let (sender, writing) = history::spawn(file)?;
            timeline.keep_history(sender, back, counts);
            Some(writing)
        }
        None => None,
    };
    let seen = Arc::new(Mutex::new(Seen {
        timeline,
        ..Seen::default()
    }));
    let at_stop = Arc::clone(&seen);
    // Monitor mode's words socket (#9211): a turn's exchange and a task's
    // steps with their words, from the voice and lamp-tasks alone, as the
    // kernel names them. Ends with the process. The mode is said on
    // `peek/monitor` once it listens, for as long as this runs, and off when
    // it ends (#10152).
    let _said_mode = if monitor.is_some() {
        let listener = words::bind(&own_folder())?;
        let said = words::Mode::say(Ok(bus.clone()), true);
        let seen = Arc::clone(&seen);
        let lampos = lamp_ipc::caller::uid_named("lampos");
        thread::Builder::new()
            .name("lamp-peek-words".into())
            .spawn(move || {
                words::serve(&listener, &seen, |caller| {
                    lamp_ipc::monitor::writer_may(caller, lampos)
                });
            })?;
        Some(said)
    } else {
        None
    };
    let stop = Arc::new(AtomicBool::new(false));
    let watching = thread::Builder::new()
        .name("lamp-peek-watch".into())
        .spawn({
            let (bus, seen, stop) = (bus.clone(), Arc::clone(&seen), Arc::clone(&stop));
            move || watch::watch(&bus, &seen, &stop)
        })?;
    let peek = Arc::new(Peek {
        bus,
        seen,
        token,
        sessions: env::var_os(SESSIONS)
            .map_or_else(|| PathBuf::from(DEFAULT_SESSIONS), PathBuf::from),
        units: Arc::new(units::read),
        monitor,
        history: kept,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let served = runtime.block_on(async move {
        let mut stopped =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let listener = tokio::net::TcpListener::bind(listen).await?;
        eprintln!("lamp-peek: {mode}, on {listen}");
        serve::serve(listener, peek, async move {
            tokio::select! {
                _ = stopped.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            eprintln!("lamp-peek: asked to stop");
        })
        .await
    });
    // Nothing still reading (a unit read, say) holds the exit (#6401).
    runtime.shutdown_background();
    stop.store(true, Ordering::Relaxed);
    let watched = watching.join().unwrap_or(Ok(()));
    // A turn over since the watcher's last second is kept too, and the
    // writer ends once it wrote what it was sent (#9211). A stop that takes
    // too long is ended by systemd: a write of the whole file is renamed
    // into place, so the file is the old one or the new.
    if let Some(writing) = writing {
        {
            let mut seen = at_stop.lock().unwrap_or_else(PoisonError::into_inner);
            seen.timeline.store_finished(history::now_unix_ms());
            seen.timeline.stop_history();
        }
        let _ = writing.join();
    }
    served.and(watched)
}
