//! Mirror, the kit's viewer, and the lamp library for deployed apps are put
//! into the binary: this writes one list of each file's path and its bytes
//! (`include_bytes!`) for each. Mirror's from `dev/mirror/dist/` (built by
//! Mirror's own tools), which `src/http.rs` serves; the library's from
//! `dev/python/src/lamp/` and its `websockets` from
//! `dev/python/vendor/websockets/`, which `src/apps.rs` unpacks and
//! `src/pip.rs` makes wheels of, with `dev/python/pyproject.toml`. Without
//! them the lists are empty: the bridge serves a one-line page, refuses a
//! deploy, and has no wheels.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn main() {
    let crate_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let mirror = crate_dir.join("../mirror");
    let dist = mirror.join("dist");
    println!("cargo:rerun-if-changed=build.rs");
    // A path that is not there would run this again with every build, so
    // the nearest folder that is there is watched instead: `dev/` itself
    // until Mirror arrives, so its arrival is seen.
    if dist.is_dir() {
        println!("cargo:rerun-if-changed=../mirror/dist");
    } else if mirror.is_dir() {
        println!("cargo:rerun-if-changed=../mirror");
    } else {
        println!("cargo:rerun-if-changed=..");
    }
    let mut files = Vec::new();
    if dist.is_dir() {
        collect(&dist, "", &mut files).expect("read dev/mirror/dist");
    }
    files.sort();
    let mut code = String::from(
        "// Made by build.rs: each file under dev/mirror/dist, by its path there, and its bytes.\n\
         pub static FILES: &[(&str, &[u8])] = &[\n",
    );
    for (name, path) in &files {
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it"));
    write_if_changed(&out.join("viewer_files.rs"), &code);

    // The lamp library, as `lamp/…` and `websockets/…` under one folder.
    let python = crate_dir.join("../python");
    let mut library = Vec::new();
    for (from, under) in [("src/lamp", "lamp/"), ("vendor/websockets", "websockets/")] {
        let folder = python.join(from);
        if folder.is_dir() {
            println!("cargo:rerun-if-changed=../python/{from}");
            collect(&folder, under, &mut library).expect("read dev/python");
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
    // Its `pyproject.toml`, which names the wheels `/pip/` serves (`src/pip.rs`).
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
}

/// Written only when it changed, so what did not change rebuilds nothing.
fn write_if_changed(path: &Path, code: &str) {
    if fs::read_to_string(path).ok().as_deref() != Some(code) {
        fs::write(path, code).expect("write a built-in file list");
    }
}

/// Every file under `dir`, with its path below `dev/mirror/dist` (`/`
/// between parts) and its absolute path. Hidden files are left out; a path
/// that is not UTF-8 cannot be named in `include_bytes!` and is left out,
/// said.
fn collect(dir: &Path, prefix: &str, files: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            println!("cargo:warning=dev/mirror/dist: a file name that is not UTF-8 is left out");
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
                None => println!("cargo:warning=dev/mirror/dist/{named}: not UTF-8, left out"),
            }
        }
    }
    Ok(())
}
