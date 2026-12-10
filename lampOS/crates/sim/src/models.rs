//! The weights `--faces` reads, fetched once on first use (not baked into the image) and kept in the lamp's own folder, on the developer's
//! own computer. The pins are the product's: `deploy/product/models.json`, the same release URLs, sizes and SHA-256 that `lamp-update install`
//! checks before it places a model on a lamp. A file is kept only when its size and SHA-256 match, written under a temporary name and
//! renamed into place, whole or not at all. `curl` does the transfer (https only, redirects only to https).
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// The product's pins, as `lamp-update` carries them.
const PINS: &str = include_str!("../../../deploy/product/models.json");

/// What `--faces` can read, by the file name the product places.
pub const DETECTOR: &str = "face_detection_yunet_2023mar.onnx";
pub const MESH: &str = "face_mesh_v2.onnx";
pub const BLENDSHAPES: &str = "face_blendshapes.onnx";
pub const SFACE: &str = lamp_eyes::who::MODEL_FILE;

#[derive(serde::Deserialize)]
struct Pins {
    models: Vec<Pin>,
}

#[derive(serde::Deserialize)]
struct Pin {
    path: String,
    url: String,
    bytes: u64,
    sha256: String,
}

fn pin_of(name: &str) -> Result<Pin, String> {
    let pins: Pins = serde_json::from_str(PINS).map_err(|error| format!("models.json: {error}"))?;
    pins.models
        .into_iter()
        .find(|pin| pin.path.rsplit('/').next() == Some(name))
        .ok_or_else(|| format!("{name} is not in the product's models.json"))
}

/// Whether `path` is the pinned file: its size and SHA-256.
fn is_pinned(path: &Path, bytes: u64, sha256: &str) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    if file.metadata().map(|meta| meta.len()).ok() != Some(bytes) {
        return false;
    }
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hash.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        == sha256
}

/// `name` in `folder`: there already and pinned, else fetched from the product's release. The path of the kept file.
pub fn ensure(folder: &Path, name: &str) -> Result<PathBuf, String> {
    ensure_through(folder, name, &|_| {})
}

/// [`ensure`], with `set` given the fetching command before it runs.
pub(crate) fn ensure_through(
    folder: &Path,
    name: &str,
    set: &dyn Fn(&mut std::process::Command),
) -> Result<PathBuf, String> {
    let pin = pin_of(name)?;
    let at = folder.join(name);
    if is_pinned(&at, pin.bytes, &pin.sha256) {
        return Ok(at);
    }
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let temporary = folder.join(format!(".{name}.fetching"));
    eprintln!(
        "lamp-sim: fetching {name} ({} bytes) from the product's model release, once: {}",
        pin.bytes, pin.url
    );
    let mut curl = crate::keys::command("curl");
    set(&mut curl);
    let status = curl
        // A network that never answers is a failure in 20 s, not a lamp that waits.
        .args(["--connect-timeout", "20"])
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https", "--max-time", "900"])
        .arg("--output")
        .arg(&temporary)
        .arg(&pin.url)
        .status()
        .map_err(|error| format!("curl: {error} (it fetches the model on first use; install curl, or place {name} in {} by hand)", folder.display()))?;
    let result = if !status.success() {
        Err(format!("curl could not fetch {}", pin.url))
    } else if !is_pinned(&temporary, pin.bytes, &pin.sha256) {
        Err(format!(
            "{name} does not match the product's pinned size and SHA-256: not kept"
        ))
    } else {
        fs::rename(&temporary, &at).map_err(|error| format!("{}: {error}", at.display()))
    };
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map(|()| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_products_pins_name_the_models_faces_reads_and_agree_with_the_eyes() {
        for (name, bytes, sha) in [
            (
                DETECTOR,
                lamp_eyes::faces::MODEL_BYTES,
                lamp_eyes::faces::MODEL_SHA256,
            ),
            (
                MESH,
                lamp_eyes::mesh::MODEL_BYTES,
                lamp_eyes::mesh::MODEL_SHA256,
            ),
            (
                BLENDSHAPES,
                lamp_eyes::blendshapes::MODEL_BYTES,
                lamp_eyes::blendshapes::MODEL_SHA256,
            ),
            (
                SFACE,
                lamp_eyes::who::MODEL_BYTES,
                lamp_eyes::who::MODEL_SHA256,
            ),
        ] {
            let pin = pin_of(name).unwrap();
            assert_eq!((pin.bytes, pin.sha256.as_str()), (bytes, sha), "{name}");
            assert!(pin.url.starts_with("https://"), "{name}");
        }
    }

    #[test]
    fn a_file_is_kept_only_when_it_is_the_pinned_one() {
        let folder = crate::test_root().join(format!("lamp-sim-models-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("x");
        fs::write(&file, b"abc").unwrap();
        // SHA-256 of "abc".
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(is_pinned(&file, 3, sha));
        assert!(!is_pinned(&file, 4, sha));
        assert!(!is_pinned(&file, 3, &sha.replace('b', "c")));
        assert!(!is_pinned(&folder.join("missing"), 3, sha));
        let _ = fs::remove_dir_all(&folder);
    }
}
