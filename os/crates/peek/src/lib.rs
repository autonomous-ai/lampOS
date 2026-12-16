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

/// Only the app's monitor setting opens the page.
pub const SWITCH: &str = "LAMP_PEEK";
/// Where it answers, as `address:port`.
pub const LISTEN: &str = "LAMP_PEEK_LISTEN";
/// Where the voice keeps its sessions, for the end-of-speech worker's state.
pub const SESSIONS: &str = "LAMP_PEEK_SESSIONS";
pub const DEFAULT_SESSIONS: &str = "/var/lib/lampOS/voice/sessions";

/// Whether the switch asks for monitor mode ([`monitor`]): `monitor` and
/// nothing else.
pub fn monitor_mode(value: Option<&str>) -> bool {
    value == Some("monitor")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_monitor_asks_for_monitor_mode() {
        assert!(monitor_mode(Some("monitor")));
        for value in [None, Some(""), Some("on"), Some("MONITOR"), Some("off")] {
            assert!(!monitor_mode(value), "{value:?}");
        }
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
            for (current, legacy, kept) in [
                (None, None, false),
                (None, Some("on"), false),
                (None, Some("monitor "), false),
                (None, Some("monitor"), true),
                (Some("monitor"), None, true),
                (Some("monitor"), Some("off"), true),
                (Some(""), Some("monitor"), false),
                (Some("off"), Some("monitor"), false),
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
                if let Some(value) = current {
                    command.env("PAI_PEEK", value);
                }
                if let Some(value) = legacy {
                    command.env(concat!("LAMP_", "PEEK"), value);
                }
                assert!(
                    command.status().unwrap().success(),
                    "{name} {current:?} {legacy:?}"
                );
                for file in [history::FILE, "turns.jsonl.new"] {
                    assert_eq!(
                        folder.join(file).exists(),
                        kept,
                        "{name} {current:?} {legacy:?} {file}"
                    );
                }
            }
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }
}
