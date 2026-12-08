//! Organisers can change the same Connect SDK setting without using the app.
//! Both entry points use the shared updater-locked transition.
use crate::change::Systemd;
use lamp_update::{developer, records::Records};

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Check,
    Change(bool),
}

pub fn parse(args: &[String]) -> Result<Request, String> {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["check"] => Ok(Request::Check),
        ["on"] => Ok(Request::Change(true)),
        ["off"] => Ok(Request::Change(false)),
        _ => Err("kit takes exactly on, off, or check".into()),
    }
}

fn with_lock<T>(
    root: bool,
    records: &Records,
    apply: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if !root {
        return Err("kit on/off requires root".into());
    }
    let _held = records.lock().map_err(|error| error.to_string())?;
    apply()
}

pub fn change(
    on: bool,
    paths: &developer::Paths,
    records: &Records,
    systemd: &mut impl Systemd,
) -> Result<(), String> {
    with_lock(rustix::process::geteuid().is_root(), records, || {
        if !paths.installed() {
            return Err("kit product unit is not installed".into());
        }
        paths.change(on, &mut |args| match args {
            ["active", unit] => systemd.active(unit),
            _ => systemd.systemctl(args).map(|()| true),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn only_explicit_kit_commands_are_accepted() {
        for (arg, expected) in [
            ("on", Request::Change(true)),
            ("off", Request::Change(false)),
            ("check", Request::Check),
        ] {
            assert_eq!(parse(&[arg.into()]), Ok(expected));
        }
        for args in [
            vec![],
            vec!["true".into()],
            vec!["on".into(), "--root".into(), "/tmp".into()],
        ] {
            assert!(parse(&args).is_err());
        }
    }

    #[test]
    fn root_is_required_before_any_write_and_lock_covers_success_and_failure() {
        const NAME: &str =
            "kit::tests::root_is_required_before_any_write_and_lock_covers_success_and_failure";
        const CHILD: &str = "LAMP_KIT_LOCK_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            // A unique path does not prevent another test's fork from inheriting
            // the open flock description until exec. Create and retake the lock
            // only in an isolated process, with every immediate assertion intact.
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--test-threads=1", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{said}");
            assert!(said.contains("1 passed"), "the child ran the test: {said}");
            return;
        }
        let folder = std::env::temp_dir().join(format!(
            "kit-command-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let records = Records::new(folder.clone());
        assert!(
            with_lock(false, &records, || -> Result<(), String> {
                panic!("unprivileged apply")
            })
            .is_err()
        );
        assert!(!folder.exists());
        let held = records.lock().unwrap();
        assert!(
            with_lock(true, &records, || -> Result<(), String> {
                panic!("apply during update")
            })
            .is_err()
        );
        drop(held);
        for fail in [false, true] {
            let result = with_lock(true, &records, || {
                assert!(records.lock().is_err());
                if fail { Err("injected".into()) } else { Ok(()) }
            });
            assert_eq!(result.is_err(), fail);
            drop(records.lock().unwrap());
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
