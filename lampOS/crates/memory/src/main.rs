//! The lamp's memory: one process that keeps, on the lamp's own disk, each
//! exchange the lamp took part in and what it was asked to keep, and answers
//! on a local socket when the voice asks for something to be remembered,
//! recalled or forgotten. Its own process so that the lamp talks on, without
//! recalling earlier days, when this one has stopped.
//!
//! It runs until it is killed. The standard library cannot catch a signal
//! and this binary registers no signal handler, so SIGTERM ends it where it
//! stands. Nothing remembered is lost by that: a line is on the disk before
//! its request is answered. The socket file and `ready` are left behind, and
//! the next process clears them as it starts.

include!("application.rs");

fn main() -> ExitCode {
    entrypoint(Reporter::start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(args: &[&str]) -> Result<Option<Arguments>, &'static str> {
        parse(args.iter().map(OsString::from))
    }

    /// A panic whose message carries a person's words goes through the
    /// memory's hook: its line names the place, never the words. The hook
    /// is set only in a child copy of this test binary, never in the process
    /// running the other tests.
    #[test]
    fn a_panic_line_names_the_place_and_never_the_message() {
        const MARKER: &str = "my sister Lan's new phone number is 0912 345 678";
        if std::env::var_os("LAMP_MEMORY_PANIC_CHILD").is_some() {
            quiet_panics();
            panic!("{MARKER}");
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::a_panic_line_names_the_place_and_never_the_message",
                "--nocapture",
            ])
            .env("LAMP_MEMORY_PANIC_CHILD", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success(), "{stdout}");
        assert!(
            stderr.contains(&format!("lamp-memory: panicked at {}:", file!())),
            "{stderr}"
        );
        assert!(!stderr.contains(MARKER), "{stderr}");
        assert!(!stdout.contains(MARKER), "{stdout}");
        let here = Location::caller();
        assert_eq!(
            panic_line(Some(here), Some("embed")),
            format!(
                "lamp-memory: panicked at {}:{} (thread embed)",
                here.file(),
                here.line()
            )
        );
        assert_eq!(
            panic_line(None, None),
            "lamp-memory: panicked at an unknown place (thread <unnamed>)"
        );
    }

    #[test]
    fn the_memory_days_start_line_names_the_zone_only_when_one_is_given() {
        let start = |extra: &[&str]| {
            let mut args = vec!["--dir", "/m", "--socket", "/s", "--memory-days"];
            args.extend_from_slice(extra);
            days_start_line(&arguments(&args).unwrap().unwrap())
        };
        assert_eq!(
            start(&["--zone", "system"]),
            "started memory_days=true zone=system; the model adapter is not configured"
        );
        assert_eq!(
            start(&["--utc-offset-minutes", "420"]),
            "started memory_days=true; the model adapter is not configured"
        );
        assert_eq!(
            start(&[]),
            "started memory_days=true; the model adapter is not configured"
        );
    }

    #[test]
    fn the_two_paths_are_required_and_the_days_and_the_offset_have_defaults() {
        assert_eq!(
            arguments(&[
                "--dir",
                "/var/lib/lamp/memory",
                "--socket",
                "/run/lamp/memory.sock"
            ]),
            Ok(Some(Arguments {
                dir: "/var/lib/lamp/memory".into(),
                socket: "/run/lamp/memory.sock".into(),
                keep_days: 30,
                utc_offset_minutes: 0,
                zone: None,
                memory_days: false,
                taste_rules: false,
                bus_root: None,
                forget: None,
            }))
        );
        assert_eq!(
            arguments(&[
                "--utc-offset-minutes",
                "420",
                "--socket",
                "/run/m.sock",
                "--keep-days",
                "7",
                "--dir",
                "/m",
            ]),
            Ok(Some(Arguments {
                dir: "/m".into(),
                socket: "/run/m.sock".into(),
                keep_days: 7,
                utc_offset_minutes: 420,
                zone: None,
                memory_days: false,
                taste_rules: false,
                bus_root: None,
                forget: None,
            }))
        );
        let west = arguments(&[
            "--dir",
            "/m",
            "--socket",
            "/s",
            "--utc-offset-minutes",
            "-300",
        ]);
        assert_eq!(west.unwrap().unwrap().utc_offset_minutes, -300);
        // #820: a zone in place of the offset.
        let zoned = arguments(&["--dir", "/m", "--socket", "/s", "--zone", "system"]);
        let zoned = zoned.unwrap().unwrap();
        assert_eq!(zoned.zone.as_deref(), Some("system"));
        if std::path::Path::new("/etc/localtime").exists() {
            assert!(matches!(local(&zoned), Ok(LocalTime::System(_))));
        }
        let named = arguments(&[
            "--dir",
            "/m",
            "--socket",
            "/s",
            "--zone",
            "America/New_York",
        ]);
        assert!(matches!(
            local(&named.unwrap().unwrap()),
            Ok(LocalTime::Zone(_))
        ));
        let nowhere = arguments(&["--dir", "/m", "--socket", "/s", "--zone", "Nowhere/City"]);
        assert!(local(&nowhere.unwrap().unwrap()).is_err());
        assert!(matches!(
            local(
                &arguments(&["--dir", "/m", "--socket", "/s"])
                    .unwrap()
                    .unwrap()
            ),
            Ok(LocalTime::Offset(0))
        ));
        assert_eq!(arguments(&["--help"]), Ok(None));
        assert!(
            arguments(&["--dir", "/m", "--socket", "/s", "--memory-days"])
                .unwrap()
                .unwrap()
                .memory_days
        );
        assert!(
            arguments(&[
                "--dir",
                "/m",
                "--socket",
                "/s",
                "--memory-days",
                "--memory-days"
            ])
            .is_err()
        );
        assert!(arguments(&["--memory-days", "--help"]).is_err());
    }

    /// Plan C, step A: `--taste-rules` is off unless given, needs
    /// `--memory-days`, and is said in the start line only when on.
    #[test]
    fn taste_rules_are_off_unless_given_with_memory_days() {
        let base = ["--dir", "/m", "--socket", "/s", "--memory-days"];
        assert!(!arguments(&base).unwrap().unwrap().taste_rules);
        let on = arguments(&[&base[..], &["--taste-rules"]].concat())
            .unwrap()
            .unwrap();
        assert!(on.taste_rules);
        assert_eq!(
            days_start_line(&on),
            "started memory_days=true taste_rules=on; the model adapter is not configured"
        );
        assert!(arguments(&["--dir", "/m", "--socket", "/s", "--taste-rules"]).is_err());
        assert!(arguments(&[&base[..], &["--taste-rules", "--taste-rules"]].concat()).is_err());
        assert!(arguments(&["--taste-rules", "--help"]).is_err());
    }

    #[test]
    fn health_reporting_requires_one_explicit_absolute_bus_root() {
        let base = ["--dir", "/m", "--socket", "/s"];
        let with = |more: &[&str]| arguments(&[&base[..], more].concat());
        assert_eq!(with(&[]).unwrap().unwrap().bus_root, None);
        assert_eq!(
            with(&["--bus-root", "/b"]).unwrap().unwrap().bus_root,
            Some("/b".into())
        );
        for bad in [
            &["--bus-root"][..],
            &["--bus-root", "relative"],
            &["--bus-root", ""],
            &["--bus-root", "/b", "--bus-root", "/b"],
            &["--bus-root", "/b", "--help"],
        ] {
            assert!(with(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_forget_socket_is_off_unless_set_and_needs_its_group_and_an_absolute_path() {
        let base = ["--dir", "/m", "--socket", "/s"];
        let with = |more: &[&str]| arguments(&[&base[..], more].concat());
        assert_eq!(with(&[]).unwrap().unwrap().forget, None);
        assert_eq!(
            with(&[
                "--forget-socket",
                "/f/forget.sock",
                "--forget-group",
                "lamp-app"
            ])
            .unwrap()
            .unwrap()
            .forget,
            Some(("/f/forget.sock".into(), "lamp-app".into()))
        );
        for bad in [
            &["--forget-socket", "/f/forget.sock"][..],
            &["--forget-group", "lamp-app"],
            &[
                "--forget-socket",
                "forget.sock",
                "--forget-group",
                "lamp-app",
            ],
            &["--forget-socket", "/", "--forget-group", "lamp-app"],
            &["--forget-socket", "/s", "--forget-group", "lamp-app"],
            &["--forget-socket", "/f/a", "--forget-group", ""],
            &["--forget-socket", "/f/a", "--forget-group", "a:b"],
            &[
                "--forget-socket",
                "/f/a",
                "--forget-socket",
                "/f/a",
                "--forget-group",
                "g",
            ],
            &[
                "--forget-socket",
                "/f/a",
                "--forget-group",
                "g",
                "--forget-group",
                "g",
            ],
            &["--forget-socket"],
            &["--forget-group", "g", "--help"],
        ] {
            assert!(with(bad).is_err(), "{bad:?}");
        }
    }

    /// A8 (#6852): the product unit opens the app's narrow socket in memory's
    /// own runtime folder, for `lampos`, lamp-cloud's group, which memory's
    /// user is in, so it may give the socket that group.
    #[test]
    fn the_product_unit_opens_the_forget_socket_for_lamp_clouds_group() {
        let unit = include_str!("../../../deploy/product/lamp-memory.service");
        let start = unit
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        let parsed = arguments(&start.split_whitespace().skip(1).collect::<Vec<_>>())
            .unwrap()
            .unwrap();
        assert_eq!(
            parsed.forget,
            Some(("/run/lampos-memory/forget.sock".into(), "lampos".into()))
        );
        assert!(unit.contains("\nRuntimeDirectory=lampos-memory\n"));
        assert!(unit.contains("\nRuntimeDirectoryMode=0755\n"));
        assert!(unit.contains("\nSupplementaryGroups=lampos\n"));
    }

    #[test]
    fn a_relative_path_an_unknown_option_or_a_bad_number_is_refused() {
        let paths = ["--dir", "/m", "--socket", "/s"];
        let with = |more: &[&str]| arguments(&[&paths[..], more].concat());
        assert!(with(&[]).is_ok());
        for bad in [
            &["--dir", "memory", "--socket", "/s"][..],
            &["--dir", "/m", "--socket", "m.sock"],
            &["--dir", "./m", "--socket", "/s"],
            &["--dir", "", "--socket", "/s"],
            &["--dir", "/m", "--socket", "/"],
            &["--dir", "/m"],
            &["--socket", "/s"],
            &[],
            &["--dir"],
            &["--dir", "/m", "--socket"],
            &["/m", "/s"],
            &["--help", "--dir", "/m"],
            &["--dir", "/m", "--help"],
        ] {
            assert!(arguments(bad).is_err(), "{bad:?}");
        }
        for bad in [
            &["--verbose"][..],
            &["--verbose", "yes"],
            &["-d", "/x"],
            &["--dir", "/again"],
            &["--socket", "/again"],
            &["--keep-days", "0"],
            &["--keep-days", "-3"],
            &["--keep-days", "thirty"],
            &["--keep-days", "3.5"],
            &["--keep-days", ""],
            &["--keep-days", "4294967296"],
            &["--keep-days", "3", "--keep-days", "4"],
            &["--utc-offset-minutes", "841"],
            &["--utc-offset-minutes", "-721"],
            &["--utc-offset-minutes", "+7h"],
            &["--utc-offset-minutes", "420", "--utc-offset-minutes", "420"],
            &["--zone"],
            &["--zone", ""],
            &["--zone", "system", "--zone", "system"],
            &["--zone", "system", "--utc-offset-minutes", "420"],
            &["--utc-offset-minutes", "0", "--zone", "UTC"],
            &["extra"],
        ] {
            assert!(with(bad).is_err(), "{bad:?}");
        }
        assert_eq!(with(&["--verbose"]), Err("unknown option"));
        assert!(with(&["--keep-days", "1", "--utc-offset-minutes", "840"]).is_ok());
        assert!(with(&["--keep-days", "4294967295", "--utc-offset-minutes", "-720"]).is_ok());
    }
}

#[cfg(test)]
#[path = "application_factory_tests.rs"]
mod factory_tests;
