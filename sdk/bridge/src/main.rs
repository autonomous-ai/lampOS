//! `lamp-bridge`: the lamp's topics and services on `ws://<lamp>:8765`
//! (Foxglove's `foxglove.websocket.v1`) and Mirror, the kit's viewer, at
//! `http://<lamp>:8765/`. See `lib.rs`.
use lamp_bridge::{Config, PORT, Sockets};
use pai_bus::Bus;
use std::{
    env, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    process::ExitCode,
};
use tokio::net::TcpListener;

const USAGE: &str = "usage: lamp-bridge [--port 8765] [--bind 0.0.0.0] [--bus-root ABSOLUTE_DIR] \
[--run ABSOLUTE_DIR] [--think-fast SOCKET] [--apps ABSOLUTE_DIR] [--app-namespaces] \
[--kit-flag ABSOLUTE_FILE] [--boot-id ID]

Serves the lamp's bus topics and service sockets over Foxglove's WebSocket protocol
(foxglove.websocket.v1, JSON) and Mirror (the kit's viewer), both on the one port, to anyone who
can reach it: there is no pairing and no grant.
  --bus-root    the bus (LAMP_BUS_ROOT, else /run/lampos-bus)
  --run         where the lamp's runtime folders are (/run): every service socket and the
                eyes' camera/image folder (lampos-eyes-image) under it, as the product's units
                name them; camera/jpeg sends the frame a camera/image message of the eyes'
                names there, at most 5 a second while a client subscribes, as the camera made
                it (1280 by 960 on the product), and only while the kit is on, the lamp is not
                private (voice/privacy) and the ring says it shows the camera's mark
                (light/mark, light/mark_drawn)
  --kit-flag    the kit's switch as the app's Connect SDK writes it, in a file of this user's
                (a simulator's), read at every look of the camera; else the lamp's own, root's
                /etc/systemd/system/lamp-control.service.d/developer.conf
  --boot-id     the boot's clock id the ring's mark is asked on (else
                /proc/sys/kernel/random/boot_id, macOS's boot session uuid)
  --think-fast  think/fast's socket (LAMP_BRIDGE_THINK_FAST, else RUN/lampos-tasks/think.sock)
  --apps        where deployed apps live (LAMP_BRIDGE_APPS, else /var/lib/lampos-bridge/apps,
                made 0700 on first use)
  --app-namespaces
                run each deployed app in a user, mount and PID namespace of its own, with its
                own /proc (/usr/bin/unshare); the product's unit gives it
The kit's skills (skills/check, push, list, remove) run /opt/lampOS/skills/current/lamp-skills
with what /etc/systemd/system/lamp-skills.service sets, stage in /var/lib/lampos-bridge/skills
and check against /var/lib/lampOS/skills, unless LAMP_BRIDGE_SKILLS_PROGRAM,
LAMP_BRIDGE_SKILLS_UNITS, LAMP_BRIDGE_SKILLS_STAGE or LAMP_BRIDGE_LAMP_SKILLS names another;
the skills' manage helper is RUN/lampos-skills-manage/manage.sock.";

/// The environment's say over the think socket, below the flag's.
const THINK_FAST_ENVIRONMENT: &str = "LAMP_BRIDGE_THINK_FAST";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    address: SocketAddr,
    bus_root: Option<PathBuf>,
    run: PathBuf,
    think_fast: Option<PathBuf>,
    apps: Option<PathBuf>,
    app_namespaces: bool,
    kit_flag: Option<PathBuf>,
    boot_id: Option<String>,
}

impl Options {
    fn parse(arguments: &[String]) -> Result<Option<Self>, String> {
        let mut port = PORT;
        let mut bind = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
        let mut options = Self {
            address: SocketAddr::new(bind, port),
            bus_root: None,
            run: PathBuf::from("/run"),
            think_fast: None,
            apps: None,
            app_namespaces: false,
            kit_flag: None,
            boot_id: None,
        };
        let mut given = arguments.iter();
        while let Some(flag) = given.next() {
            if matches!(flag.as_str(), "--help" | "-h") {
                return Ok(None);
            }
            if flag == "--app-namespaces" {
                options.app_namespaces = true;
                continue;
            }
            let value = given
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))?;
            let absolute = || {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    Ok(path)
                } else {
                    Err(format!("{flag} {value}: an absolute path, please"))
                }
            };
            match flag.as_str() {
                "--port" => {
                    port = value
                        .parse()
                        .map_err(|_| format!("--port {value}: a port number, please"))?;
                }
                "--bind" => {
                    bind = value
                        .parse()
                        .map_err(|_| format!("--bind {value}: an IP address, please"))?;
                }
                "--bus-root" => options.bus_root = Some(absolute()?),
                "--run" => options.run = absolute()?,
                "--think-fast" => options.think_fast = Some(absolute()?),
                "--apps" => options.apps = Some(absolute()?),
                "--kit-flag" => options.kit_flag = Some(absolute()?),
                "--boot-id" if value.is_empty() => return Err("--boot-id: an id, please".into()),
                "--boot-id" => options.boot_id = Some(value.clone()),
                other => return Err(format!("{other}: not an option of lamp-bridge")),
            }
        }
        options.address = SocketAddr::new(bind, port);
        Ok(Some(options))
    }

    /// Where deployed apps live: the flag, else `LAMP_BRIDGE_APPS`, else
    /// the default.
    fn apps(&self, environment: impl Fn(&str) -> Option<String>) -> PathBuf {
        self.apps
            .clone()
            .or_else(|| {
                environment(lamp_bridge::APPS_ENVIRONMENT)
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
            })
            .unwrap_or_else(|| PathBuf::from(lamp_bridge::DEFAULT_APPS))
    }

    fn sockets(&self, environment: impl Fn(&str) -> Option<String>) -> Sockets {
        let mut sockets = Sockets::under(&self.run);
        let named = self.think_fast.clone().or_else(|| {
            environment(THINK_FAST_ENVIRONMENT)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        });
        if let Some(path) = named {
            sockets.think_fast = path;
        }
        sockets
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let options = match Options::parse(&arguments) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("lamp-bridge: {why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("lamp-bridge: no runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lamp-bridge: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(options: Options) -> io::Result<()> {
    let bus = match &options.bus_root {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let sockets = options.sockets(|variable| pai_env::var(variable).ok());
    let listener = TcpListener::bind(options.address)
        .await
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", options.address)))?;
    eprintln!(
        "lamp-bridge {} ({}): serving http:// and ws:// on {} (foxglove.websocket.v1), bus {}, sockets under {}",
        lamp_bridge::version::VERSION,
        lamp_bridge::version::COMMIT,
        options.address,
        bus.root().display(),
        options.run.display()
    );
    let mut config = Config::new(bus, sockets);
    config.apps.root = options.apps(|variable| pai_env::var(variable).ok());
    config.apps.namespaces = options.app_namespaces;
    config.skills =
        lamp_bridge::skills::SkillsConfig::from_environment(|variable| pai_env::var(variable).ok());
    // The kit's switch, read at every look of the camera: the lamp's own
    // unless a simulator names its own (the product's unit never does).
    let kit_flag = options
        .kit_flag
        .clone()
        .unwrap_or_else(|| PathBuf::from(pai_msgs::kit::FLAG));
    if let Some(flag) = &options.kit_flag {
        config.kit = lamp_bridge::KitGate::flag(flag.clone());
    }
    if let Some(id) = &options.boot_id {
        config.clock_id = id.clone();
    }
    eprintln!(
        "lamp-bridge: camera/jpeg reads the camera only while the kit is on ({}, now {}), the lamp is not private (voice/privacy) and the ring shows its mark ({}, on boot {})",
        kit_flag.display(),
        if config.kit.on() { "on" } else { "off" },
        lamp_bridge::MARK_SOURCE,
        if config.clock_id.is_empty() {
            "none: no frame is sent"
        } else {
            &config.clock_id
        }
    );
    eprintln!(
        "lamp-bridge: apps in {}{}{}",
        config.apps.root.display(),
        if config.apps.namespaces {
            ", each in namespaces of its own"
        } else {
            ""
        },
        if config.apps.library.is_empty() {
            " (no lamp library built in: deploy is refused)"
        } else {
            ""
        }
    );
    lamp_bridge::serve(listener, config, stopped()).await?;
    eprintln!("lamp-bridge: stopped");
    Ok(())
}

/// SIGTERM or SIGINT.
async fn stopped() {
    let mut terminate =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = async {
            match terminate.as_mut() {
                Some(terminate) => {
                    terminate.recv().await;
                }
                None => std::future::pending().await,
            }
        } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &[&str]) -> Result<Option<Options>, String> {
        Options::parse(
            &line
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn the_defaults_are_every_interface_on_8765_and_the_lamps_run_folder() {
        let options = parse(&[]).unwrap().unwrap();
        assert_eq!(options.address, "0.0.0.0:8765".parse().unwrap());
        assert_eq!(options.run, PathBuf::from("/run"));
        assert_eq!(options.bus_root, None);
        let sockets = options.sockets(|_| None);
        assert_eq!(
            sockets.think_fast,
            PathBuf::from("/run/lampos-tasks/think.sock")
        );
        assert_eq!(parse(&["--help"]), Ok(None));
        assert_eq!(
            options.apps(|_| None),
            PathBuf::from("/var/lib/lampos-bridge/apps")
        );
        let environment =
            |variable: &str| (variable == "LAMP_BRIDGE_APPS").then(|| "/tmp/apps-env".to_owned());
        assert_eq!(options.apps(environment), PathBuf::from("/tmp/apps-env"));
        let flagged = parse(&["--apps", "/tmp/apps-flag"]).unwrap().unwrap();
        assert_eq!(flagged.apps(environment), PathBuf::from("/tmp/apps-flag"));
    }

    #[test]
    fn a_flag_names_the_think_socket_over_the_environment() {
        let options = parse(&["--port", "9000", "--bind", "127.0.0.1", "--run", "/tmp/run"])
            .unwrap()
            .unwrap();
        assert_eq!(options.address, "127.0.0.1:9000".parse().unwrap());
        let environment = |variable: &str| {
            (variable == THINK_FAST_ENVIRONMENT).then(|| "/tmp/fast.sock".to_owned())
        };
        let sockets = options.sockets(environment);
        assert_eq!(sockets.think_fast, PathBuf::from("/tmp/fast.sock"));
        assert_eq!(sockets.say, PathBuf::from("/tmp/run/lampos-say/say.sock"));
        let flagged = parse(&["--think-fast", "/tmp/flag.sock"]).unwrap().unwrap();
        assert_eq!(
            flagged.sockets(environment).think_fast,
            PathBuf::from("/tmp/flag.sock")
        );
        assert!(parse(&["--run", "relative"]).is_err());
        assert!(parse(&["--port"]).is_err());
        assert!(parse(&["--colour", "red"]).is_err());
    }

    #[test]
    fn the_kit_flag_and_the_boot_id_are_named_only_when_given() {
        let options = parse(&[]).unwrap().unwrap();
        assert_eq!((options.kit_flag, options.boot_id), (None, None));
        let given = parse(&[
            "--kit-flag",
            "/d/kit-switch/on/developer.conf",
            "--boot-id",
            "b-1",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            given.kit_flag,
            Some(PathBuf::from("/d/kit-switch/on/developer.conf"))
        );
        assert_eq!(given.boot_id.as_deref(), Some("b-1"));
        assert!(parse(&["--kit-flag", "developer.conf"]).is_err());
        assert!(parse(&["--boot-id", ""]).is_err());
        assert!(parse(&["--kit-flag"]).is_err());
    }

    #[test]
    fn apps_get_namespaces_of_their_own_only_when_asked() {
        assert!(!parse(&[]).unwrap().unwrap().app_namespaces);
        let asked = parse(&["--app-namespaces", "--port", "9000"])
            .unwrap()
            .unwrap();
        assert!(asked.app_namespaces);
        assert_eq!(asked.address.port(), 9000);
    }
}
