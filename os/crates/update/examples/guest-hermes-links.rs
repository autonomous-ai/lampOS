//! Offline S5 reproducer. Run with cargo run -p pai-update --example guest-hermes-links.
//! Each independent temporary store has one link shape seen in the pinned
//! Hermes install. No engine, user data or device is required.
use pai_update::migration::inventory::preflight;
use std::{fs, os::unix::fs::symlink};

fn main() -> Result<(), String> {
    let mut blocked = Vec::new();
    for (case, source, alias) in [
        (
            "relative",
            ".local/share/uv/python/runtime/bin/idle3.14",
            ".local/share/uv/python/runtime/bin/idle3",
        ),
        (
            "absolute",
            ".hermes/tools/python/bin/python3",
            ".hermes/installs/env/venv/bin/python",
        ),
        (
            "hard",
            ".hermes/hermes-agent/node_modules/@esbuild/linux-arm64/bin/esbuild",
            ".hermes/hermes-agent/node_modules/esbuild/bin/esbuild",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let home = root.join("var/lib/lampos-hermes");
        let target = home.join(source);
        let link = home.join(alias);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::write(&target, "synthetic entry").unwrap();
        preflight(&root, &[1; 32])?;
        match case {
            "relative" => symlink("idle3.14", link),
            "absolute" => symlink(format!("/var/lib/lampos-hermes/{source}"), link),
            _ => fs::hard_link(target, link),
        }
        .unwrap();
        match preflight(&root, &[1; 32]) {
            Ok(_) => println!("{case} passed preflight"),
            Err(reason) => {
                eprintln!("{case} refused: {reason}");
                blocked.push(case);
            }
        }
    }
    if blocked.is_empty() {
        Ok(())
    } else {
        Err(format!("Hermes migration blocked for {blocked:?}"))
    }
}
