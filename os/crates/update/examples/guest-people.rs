//! Disposable ARM64 guests only. No migration or update entry points here.
use pai_update::{manifest::hex, migration::people};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, ExitCode},
};
#[path = "guest/move_people.rs"]
mod fixture;
use fixture::*;

fn isolated(host: &str, interfaces: &[String], receipt: bool) -> bool {
    matches!(host, "m3-trusted-test" | "lamp-f3a7") && interfaces == ["lo"] && receipt
}

fn run() -> Result<()> {
    let action = std::env::args().nth(1).ok_or("action")?;
    if action == "verify" {
        let mut input = Vec::new();
        std::io::stdin().take(16385).read_to_end(&mut input)?;
        if input.len() > 16384 {
            return Err("too much evidence".into());
        }
        let captures = serde_json::Deserializer::from_slice(&input)
            .into_iter::<Capture>()
            .collect::<std::result::Result<Vec<_>, _>>()?;
        verify(&captures)?;
        println!("PASS memories 0/2 faces 0/1");
        return Ok(());
    }
    if !cfg!(all(target_os = "linux", target_arch = "aarch64"))
        || !isolated(
            fs::read_to_string("/proc/sys/kernel/hostname")?.trim(),
            &fs::read_dir("/sys/class/net")?
                .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<std::io::Result<Vec<_>>>()?,
            fs::symlink_metadata("/opt/pai-bench/receipt.json")
                .is_ok_and(|m| m.is_file() && m.len() > 0),
        )
        || fs::read_to_string("/run/pai-guest-rollback")?.trim() != "synthetic stores only"
        || !Command::new("systemd-detect-virt")
            .args(["--vm", "--quiet"])
            .status()?
            .success()
    {
        return Err("guest required".into());
    }
    let base = Path::new("/var/lib");

    if matches!(action.as_str(), "lampos" | "pai") {
        let mut key = [0; 32];
        std::io::stdin().read_exact(&mut key)?;
        writeln!(
            std::io::stdout(),
            "{}",
            serde_json::to_string(&snapshot(base, &action, &key)?)?
        )?;
        return Ok(());
    }
    let prefix = if action.starts_with("seed-") {
        "lampos"
    } else {
        "pai"
    };
    let part = if action.ends_with("-eyes") {
        "eyes"
    } else {
        "memory"
    };
    identity(base, prefix, part)?;
    let dir = base.join(format!("{prefix}-{part}"));
    let meta = fs::symlink_metadata(&dir)?;
    use std::os::unix::fs::MetadataExt;
    let uid = String::from_utf8(Command::new("id").arg("-u").output()?.stdout)?;
    if !meta.is_dir() || uid.trim() == "0" || uid.trim().parse::<u32>()? != meta.uid() {
        return Err("run as the store owner".into());
    }
    act(base, &action)
}
fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("guest fixture refused or incomplete");
        ExitCode::FAILURE
    }
}

#[test]
fn synthetic_identity_requires_a_receipt_and_only_loopback() {
    for host in ["lamp-f3a7", "m3-trusted-test"] {
        assert!(isolated(host, &["lo".into()], true));
        assert!(!isolated(host, &["lo".into(), "eth0".into()], true));
        assert!(!isolated(host, &["lo".into()], false));
    }
    assert!(!isolated("other", &["lo".into()], true));
}
