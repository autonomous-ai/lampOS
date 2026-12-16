//! Mirror, the kit's viewer, and the lamp library for deployed apps are put
//! into the binary: this writes one list of each file's path and its bytes
//! (`include_bytes!`) for each. Mirror's from `sdk/apps/mirror/dist/` (built by
//! Mirror's own tools), which `src/http.rs` serves; the library's from
//! `sdk/python/src/pai/` and its `websockets` from
//! `sdk/python/vendor/websockets/`, which `src/apps.rs` unpacks, and its
//! `sdk/python/pyproject.toml`, whose distribution and version
//! `src/version.rs` tells. Without them the lists are empty: the bridge
//! serves a one-line page, refuses a deploy, and names no library. It also
//! writes the commit the bridge is built from, which `src/version.rs` tells.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn main() {
    let crate_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let mirror = crate_dir.join("../apps/mirror");
    let dist = mirror.join("dist");
    println!("cargo:rerun-if-changed=build.rs");
    // A path that is not there would run this again with every build, so
    // the nearest folder that is there is watched instead: `sdk/` itself
    // until Mirror arrives, so its arrival is seen.
    if dist.is_dir() {
        println!("cargo:rerun-if-changed=../apps/mirror/dist");
    } else if mirror.is_dir() {
        println!("cargo:rerun-if-changed=../apps/mirror");
    } else {
        println!("cargo:rerun-if-changed=..");
    }
    let mut files = Vec::new();
    if dist.is_dir() {
        collect(&dist, "", &mut files).expect("read sdk/apps/mirror/dist");
    }
    files.sort();
    let mut code = String::from(
        "// Made by build.rs: each file under sdk/apps/mirror/dist, by its path there, and its bytes.\n\
         pub static FILES: &[(&str, &[u8])] = &[\n",
    );
    for (name, path) in &files {
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it"));
    write_if_changed(&out.join("viewer_files.rs"), &code);

    // The lamp library, as `pai/…` and `websockets/…` under one folder.
    let python = crate_dir.join("../python");
    let mut library = Vec::new();
    for (from, under) in [("src/pai", "pai/"), ("vendor/websockets", "websockets/")] {
        let folder = python.join(from);
        if folder.is_dir() {
            println!("cargo:rerun-if-changed=../python/{from}");
            collect(&folder, under, &mut library).expect("read sdk/python");
        }
    }
    if python.is_dir() {
        println!("cargo:rerun-if-changed=../python");
    } else {
        // Its arrival seen, as Mirror's is.
        println!("cargo:rerun-if-changed=..");
    }
    library.retain(|(name, _)| !name.contains("__pycache__") && !name.ends_with(".pyc"));
    library.sort();
    let mut code = String::from(
        "// Made by build.rs: the lamp library's files, by their path under its folder, and their bytes.\n\
         pub static FILES: &[(&str, &[u8])] = &[\n",
    );
    for (name, path) in &library {
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    // Its `pyproject.toml`, which names the library's distribution and its
    // version (`src/version.rs`).
    let pyproject = fs::canonicalize(python.join("pyproject.toml"))
        .ok()
        .filter(|path| path.is_file())
        .and_then(|path| path.to_str().map(str::to_owned));
    code.push_str(&match pyproject {
        Some(path) => {
            format!("pub static PYPROJECT: Option<&[u8]> = Some(include_bytes!({path:?}));\n")
        }
        None => "pub static PYPROJECT: Option<&[u8]> = None;\n".to_owned(),
    });
    write_if_changed(&out.join("python_files.rs"), &code);

    let commit = commit(&crate_dir);
    write_if_changed(
        &out.join("version.rs"),
        &format!(
            "// Made by build.rs: the commit this bridge is built from.\npub const COMMIT: &str = {commit:?};\n"
        ),
    );
}

/// The commit the bridge is built from: `LAMP_BRIDGE_COMMIT` when the build
/// gives it, else git's `HEAD` (10 hex digits) when this is a git checkout,
/// else `unknown`. With git's, this runs again after a checkout or a commit.
fn commit(crate_dir: &Path) -> String {
    println!("cargo:rerun-if-env-changed=LAMP_BRIDGE_COMMIT");
    if let Ok(given) = env::var("LAMP_BRIDGE_COMMIT")
        && !given.trim().is_empty()
    {
        return given.trim().to_owned();
    }
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .args(args)
            .current_dir(crate_dir)
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (out.status.success() && !text.is_empty()).then_some(text)
    };
    let Some(commit) = git(&["rev-parse", "--short=10", "HEAD"]) else {
        return "unknown".to_owned();
    };
    // `HEAD` and its log change with a checkout and with every commit; the
    // branch's own file and the packed refs with a commit or a fetch.
    let mut watched = vec![
        "HEAD".to_owned(),
        "logs/HEAD".to_owned(),
        "packed-refs".to_owned(),
    ];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
        if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
            let path = crate_dir.join(path);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    commit
}

/// Written only when it changed, so what did not change rebuilds nothing.
fn write_if_changed(path: &Path, code: &str) {
    if fs::read_to_string(path).ok().as_deref() != Some(code) {
        fs::write(path, code).expect("write a built-in file list");
    }
}

/// Every file under `dir`, with its path below `sdk/apps/mirror/dist` (`/`
/// between parts) and its absolute path. Hidden files are left out; a path
/// that is not UTF-8 cannot be named in `include_bytes!` and is left out,
/// said.
fn collect(dir: &Path, prefix: &str, files: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            println!(
                "cargo:warning=sdk/apps/mirror/dist: a file name that is not UTF-8 is left out"
            );
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let named = format!("{prefix}{name}");
        let meta = fs::metadata(&path)?;
        if meta.is_dir() {
            collect(&path, &format!("{named}/"), files)?;
        } else if meta.is_file() {
            match fs::canonicalize(&path)
                .ok()
                .and_then(|path| path.to_str().map(str::to_owned))
            {
                Some(absolute) => files.push((named, absolute)),
                None => println!("cargo:warning=sdk/apps/mirror/dist/{named}: not UTF-8, left out"),
            }
        }
    }
    Ok(())
}
