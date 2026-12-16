//! Only the owner's `LAMP_PEEK=monitor` starts the page, on 0.0.0.0:80
//! unless set, to the local network only, by one-time codes from the admin
//! socket (`LAMP_PEEK_ADMIN_SOCKET`), never the token. In monitor mode
//! the turns are kept 7 days in `$STATE_DIRECTORY/turns.jsonl` (#9211);
//! in any other mode, the switch off too, that file is removed at start.
use pai_bus::Bus;
use pai_peek::{
    DEFAULT_SESSIONS, LISTEN, SESSIONS, SWITCH,
    history::{self, History},
    monitor::{self, Monitor},
    monitor_mode,
    serve::{self, Peek},
    timeline::Timeline,
    units,
    watch::{self, Seen},
    words,
};
use std::{
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// lamp-peek's own folder: its admin socket's (`/run/lampos-peek` unless
/// `LAMP_PEEK_ADMIN_SOCKET` says), where monitor mode's flag and words
/// socket are too (#9211).
fn own_folder() -> PathBuf {
    let admin = pai_env::var_os(monitor::ADMIN_SOCKET).map_or_else(
        || PathBuf::from(monitor::DEFAULT_ADMIN_SOCKET),
        PathBuf::from,
    );
    admin
        .parent()
        .map_or_else(|| PathBuf::from("/run/lampos-peek"), PathBuf::from)
}

fn main() -> ExitCode {
    let switch = pai_env::var(SWITCH).ok();
    let monitor = monitor_mode(switch.as_deref());
    // Words are kept on the lamp in monitor mode only (#9211): in any
    // other mode, off too, the kept turns go before anything else, so the
    // lamp's next start after the owner's Off removes them.
    let kept = pai_env::var_os(history::STATE_DIRECTORY)
        .map(|folder| PathBuf::from(folder).join(history::FILE));
    if !monitor && let Some(kept) = &kept {
        history::forget(kept);
    }
    // Monitor mode (#9211, said on `peek/monitor` since #10152): said off
    // in any other mode before anything else, so words stop with the mode;
    // said on only once its words socket listens ([`run`]).
    if !monitor {
        drop(words::Mode::say(pai_bus::Bus::from_environment(), false));
        eprintln!("lamp-peek: off ({SWITCH} is not monitor)");
        return ExitCode::SUCCESS;
    }
    let listen = pai_env::var(LISTEN).unwrap_or_else(|_| monitor::DEFAULT_LISTEN.to_owned());
    let Ok(listen) = listen.parse::<SocketAddr>() else {
        eprintln!("lamp-peek: {LISTEN}={listen} is not an address and port");
        return ExitCode::from(2);
    };
    let ran = run(listen, kept);
    drop(words::Mode::say(pai_bus::Bus::from_environment(), false));
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-peek: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(listen: SocketAddr, kept: Option<PathBuf>) -> std::io::Result<()> {
    let bus = Bus::from_environment()?;
    let monitor = Arc::new(Monitor::new(monitor::own_names()));
    {
        let path = pai_env::var_os(monitor::ADMIN_SOCKET).map_or_else(
            || PathBuf::from(monitor::DEFAULT_ADMIN_SOCKET),
            PathBuf::from,
        );
        let admin = monitor::bind_admin(&path)?;
        let monitor = Arc::clone(&monitor);
        // Ends with the process.
        thread::Builder::new()
            .name("lamp-peek-admin".into())
            .spawn(move || monitor::admin(&admin, &monitor))?;
    }
    let mode = "dev monitor, local network only";
    let mut timeline = Timeline::new(true);
    // And there, the turns kept before a restart come back (#9211).
    let writing = match &kept {
        Some(path) => {
            let mut file = History::new(path.clone(), history::MOST_BYTES);
            let back = file.load(history::now_unix_ms(), pai_peek::timeline::KEPT);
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
    let _said_mode = {
        let listener = words::bind(&own_folder())?;
        let said = words::Mode::say(Ok(bus.clone()), true);
        let seen = Arc::clone(&seen);
        let lampos = pai_ipc::caller::uid_named("lampos");
        thread::Builder::new()
            .name("lamp-peek-words".into())
            .spawn(move || {
                words::serve(&listener, &seen, |caller| {
                    pai_ipc::monitor::writer_may(caller, lampos)
                });
            })?;
        said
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
        token: None,
        sessions: pai_env::var_os(SESSIONS)
            .map_or_else(|| PathBuf::from(DEFAULT_SESSIONS), PathBuf::from),
        units: Arc::new(units::read),
        monitor: Some(monitor),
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
