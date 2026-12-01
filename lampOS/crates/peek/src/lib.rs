//! `lamp-peek`: a read-only page on an office lamp, for builders and
//! testers to see what the lamp sees and is doing (#2141, docs/peek.md).
//! It came out of `where_you_sit` failing twice on lamp-52e6 on 20 Oct
//! 2026: the person sat to the side, which only a Mac's camera pointed at
//! the lamp showed.
//!
//! `/` is one page with a sidebar, Overview, Timeline, Turns, Tasks, Camera, Body
//! and Health, kept fresh by one event stream (`/events`, [`page`]): each
//! turn's steps on the bus ([`timeline`]) and its timings from the voice's
//! own records ([`turns`]), words only in monitor mode.
//! Beside it, three views:
//! - `/cam`: the eyes' faces as boxes on a plain frame, never a picture,
//!   and nothing while the camera is closed ([`view::cam_svg`]);
//! - `/bus`: the kept values and the events of a few topics, counts and
//!   states, never words ([`watch`]);
//! - `/status`: each unit, its running build against its release, and its
//!   last error line ([`units`]).
//!
//! In monitor mode (`LAMP_PEEK=monitor`, [`monitor`]) the same views open
//! to the local network by a one-time code from the app, not a token, and
//! the page's Timeline ([`timeline`]) shows the words heard and said: in
//! that mode only, never on `/bus`. Its turns are kept 7 days across a
//! restart, in the unit's state folder ([`history`], #9211), and paged by
//! `/history`; in any other mode that file is removed at start.
//!
//! It reads and never writes: no publisher, no setting, no button. Its
//! marks on the lamp are the subscriber socket each reader of an event
//! topic has, and in monitor mode the kept turns.
use std::net::SocketAddr;

pub mod history;
pub mod monitor;
pub mod page;
pub mod serve;
pub mod timeline;
pub mod turns;
pub mod units;
pub mod view;
pub mod watch;
pub mod words;

/// The switch: the page runs only when this is `on`.
pub const SWITCH: &str = "LAMP_PEEK";
/// Where it answers, as `address:port`.
pub const LISTEN: &str = "LAMP_PEEK_LISTEN";
/// This machine only, unless told otherwise.
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8077";
/// The credential (`LoadCredential=peek-token:...`) that lets the page
/// answer beyond this machine.
pub const TOKEN_CREDENTIAL: &str = "peek-token";
/// The shortest token taken: one a person could guess is no token.
pub const LEAST_TOKEN_CHARS: usize = 16;
/// Where the voice keeps its sessions, for the end-of-speech worker's state.
pub const SESSIONS: &str = "LAMP_PEEK_SESSIONS";
pub const DEFAULT_SESSIONS: &str = "/var/lib/lampOS/voice/sessions";

/// Whether the switch is on: `on` and nothing else.
pub fn switched_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the switch asks for monitor mode ([`monitor`]): `monitor` and
/// nothing else.
pub fn monitor_mode(value: Option<&str>) -> bool {
    value == Some("monitor")
}

/// Whether the page may answer on `listen`: this machine always, anywhere
/// else only with a token. A token given is asked for wherever it listens,
/// and goes in a cookie, so it is letters, digits, `-`, `_` and `.` only.
pub fn check_listen(listen: SocketAddr, token: Option<&str>) -> Result<(), String> {
    match token {
        Some(token) if token.chars().count() < LEAST_TOKEN_CHARS => Err(format!(
            "the token is under {LEAST_TOKEN_CHARS} characters: refused"
        )),
        Some(token)
            if !token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)) =>
        {
            Err("the token has other than letters, digits, '-', '_' and '.': refused".into())
        }
        Some(_) => Ok(()),
        None if listen.ip().is_loopback() => Ok(()),
        None => Err(format!(
            "{listen} is open to the network and no token was given \
             ({TOKEN_CREDENTIAL} by LoadCredential): refused"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn only_on_switches_it_on() {
        assert!(switched_on(Some("on")));
        for value in [None, Some(""), Some("1"), Some("ON"), Some("off")] {
            assert!(!switched_on(value), "{value:?}");
        }
    }

    #[test]
    fn only_monitor_asks_for_monitor_mode() {
        assert!(monitor_mode(Some("monitor")));
        for value in [None, Some(""), Some("on"), Some("MONITOR"), Some("off")] {
            assert!(!monitor_mode(value), "{value:?}");
        }
        assert!(!switched_on(Some("monitor")));
    }

    #[test]
    fn beyond_this_machine_a_token_is_needed() {
        assert!(check_listen(at(DEFAULT_LISTEN), None).is_ok());
        assert!(check_listen(at("[::1]:8077"), None).is_ok());
        let refused = check_listen(at("0.0.0.0:8077"), None).unwrap_err();
        assert!(refused.contains("no token"), "{refused}");
        assert!(check_listen(at("192.168.1.20:8077"), None).is_err());
        assert!(check_listen(at("0.0.0.0:8077"), Some("short")).is_err());
        assert!(check_listen(at("0.0.0.0:8077"), Some("a-token-of-20-chars.")).is_ok());
        assert!(check_listen(at("0.0.0.0:8077"), Some("a token; of 20 chars")).is_err());
        // A short token is refused here too: it would be asked for.
        assert!(check_listen(at(DEFAULT_LISTEN), Some("short")).is_err());
    }

    /// Port 80 only once the lamp is set up, never beside setup, which has
    /// it for the hotspot's page; and that one capability, nothing more
    /// (the lead's amendment on #1711, 20 Oct). No `Conflicts=` with setup:
    /// at boot after a reset systemd would drop setup's start for this one
    /// (the reviewer on #2259).
    #[test]
    fn the_unit_takes_port_80_only_once_setup_is_done() {
        let unit = include_str!("../lamp-peek.service");
        let lines: Vec<&str> = unit
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .collect();
        for wanted in [
            "ConditionPathExists=/var/lib/lampos-setup/done",
            "After=local-fs.target lamp-setup.service",
            "AmbientCapabilities=CAP_NET_BIND_SERVICE",
            "CapabilityBoundingSet=CAP_NET_BIND_SERVICE",
            "NoNewPrivileges=yes",
            "ProtectSystem=strict",
            // Monitor mode's kept turns, this user and root only (#9211).
            "StateDirectory=lampos-peek",
            "StateDirectoryMode=0700",
        ] {
            assert!(lines.contains(&wanted), "{wanted}");
        }
        let capabilities: Vec<&&str> = lines
            .iter()
            .filter(|line| line.contains("Capabilit"))
            .collect();
        assert_eq!(capabilities.len(), 2, "{capabilities:?}");
        assert!(!lines.iter().any(|line| line.starts_with("Conflicts=")));
        // On, it listens beyond this machine only from a drop-in, with the
        // token.
        assert!(
            !lines
                .iter()
                .any(|line| line.starts_with("Environment=LAMP_PEEK"))
        );
    }

    /// #9211 (the first builder's condition): both units remove the kept
    /// turns before any start but monitor mode's, whatever lamp-peek then
    /// does, and a failed removal never blocks the start. The line's own
    /// shell is run here, as systemd runs it (`$$` is a `$`).
    #[test]
    fn the_units_remove_the_kept_turns_before_any_start_but_monitor_modes() {
        for (name, unit) in [
            ("office", include_str!("../lamp-peek.service")),
            (
                "product",
                include_str!("../../../deploy/product/lamp-peek.service"),
            ),
        ] {
            let lines: Vec<&str> = unit.lines().filter(|line| !line.starts_with('#')).collect();
            assert!(lines.contains(&"StateDirectory=lampos-peek"), "{name}");
            assert!(lines.contains(&"StateDirectoryMode=0700"), "{name}");
            let pre: Vec<&str> = lines
                .iter()
                .filter_map(|line| line.strip_prefix("ExecStartPre="))
                .collect();
            assert_eq!(pre.len(), 1, "{name}: {pre:?}");
            let script = pre[0]
                .strip_prefix("-/bin/sh -c '")
                .and_then(|rest| rest.strip_suffix('\''))
                .unwrap_or_else(|| panic!("{name}: {}", pre[0]))
                .replace("$$", "$");
            let folder =
                std::env::temp_dir().join(format!("lamp-peek-unit-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            for (switch, kept) in [
                (None, false),
                (Some("on"), false),
                (Some("monitor "), false),
                (Some("monitor"), true),
            ] {
                for file in [history::FILE, "turns.jsonl.new"] {
                    std::fs::write(folder.join(file), "{}\n").unwrap();
                }
                let mut command = std::process::Command::new("/bin/sh");
                command
                    .arg("-c")
                    .arg(&script)
                    .env_clear()
                    .env(history::STATE_DIRECTORY, &folder);
                if let Some(switch) = switch {
                    command.env(SWITCH, switch);
                }
                assert!(command.status().unwrap().success(), "{name} {switch:?}");
                for file in [history::FILE, "turns.jsonl.new"] {
                    assert_eq!(folder.join(file).exists(), kept, "{name} {switch:?} {file}");
                }
            }
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }
}
