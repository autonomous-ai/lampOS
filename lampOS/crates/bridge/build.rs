//! The viewer's page (`viewer/dist/`, built by the viewer's own tools) is
//! put into the binary: this writes one list of each file's path under
//! `viewer/dist/` and its bytes (`include_bytes!`), which `src/http.rs`
//! serves. With no `viewer/dist/` the list is empty and the bridge serves a
//! one-line page saying so.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn main() {
    let crate_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let viewer = crate_dir.join("viewer");
    let dist = viewer.join("dist");
    println!("cargo:rerun-if-changed=build.rs");
    // A path that is not there would run this again with every build, so
    // the nearest folder that is there is watched instead.
    if dist.is_dir() {
        println!("cargo:rerun-if-changed=viewer/dist");
    } else if viewer.is_dir() {
        println!("cargo:rerun-if-changed=viewer");
    } else {
        println!("cargo:rerun-if-changed=.");
    }
    let mut files = Vec::new();
    if dist.is_dir() {
        collect(&dist, "", &mut files).expect("read viewer/dist");
    }
    files.sort();
    let mut code = String::from(
        "// Made by build.rs: each file under viewer/dist, by its path there, and its bytes.\n\
         pub static FILES: &[(&str, &[u8])] = &[\n",
    );
    for (name, path) in &files {
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it")).join("viewer_files.rs");
    // Written only when it changed, so an unchanged viewer rebuilds nothing.
    if fs::read_to_string(&out).ok().as_deref() != Some(code.as_str()) {
        fs::write(&out, code).expect("write the viewer's file list");
    }
}

/// Every file under `dir`, with its path below `viewer/dist` (`/` between
/// parts) and its absolute path. Hidden files are left out; a path that is
/// not UTF-8 cannot be named in `include_bytes!` and is left out, said.
fn collect(dir: &Path, prefix: &str, files: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            println!("cargo:warning=viewer/dist: a file name that is not UTF-8 is left out");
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
            match path.to_str() {
                Some(absolute) => files.push((named, absolute.to_owned())),
                None => println!("cargo:warning=viewer/dist/{named}: not UTF-8, left out"),
            }
        }
    }
    Ok(())
}
