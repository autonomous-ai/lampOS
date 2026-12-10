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
/// The voice's same-voice model (CAM++, 3D-Speaker), for `--same-voice`.
pub const SAME_VOICE: &str = "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx";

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

/// A fetch that is going nowhere is given up, so that a first run with a dead or stalled network says so in half a minute and not after
/// `--max-time`: no connection (the TLS handshake included) in `CONNECT_S` seconds, or under 1 KB/s for `STALL_S` seconds. A slow line that
/// still moves is waited for.
const CONNECT_S: u64 = 15;
const STALL_S: u64 = 30;

/// `url` into `to` with `curl`, over `proto` only (`=https` for a release), given up as said above; `set` is given the command before it runs.
fn download(
    url: &str,
    to: &Path,
    proto: &str,
    connect_s: u64,
    stall_s: u64,
    set: &dyn Fn(&mut std::process::Command),
) -> std::io::Result<bool> {
    let mut curl = crate::keys::command("curl");
    set(&mut curl);
    curl.args(["--fail", "--silent", "--show-error", "--location"])
        .args([
            "--proto",
            proto,
            "--proto-redir",
            proto,
            "--max-time",
            "900",
        ])
        .args(["--connect-timeout", &connect_s.to_string()])
        .args([
            "--speed-limit",
            "1024",
            "--speed-time",
            &stall_s.to_string(),
        ])
        .arg("--output")
        .arg(to)
        .arg(url)
        .status()
        .map(|status| status.success())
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
    let fetched = download(&pin.url, &temporary, "=https", CONNECT_S, STALL_S, set)
        .map_err(|error| format!("curl: {error} (it fetches the model on first use; install curl, or place {name} in {} by hand)", folder.display()))?;
    let result = if !fetched {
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

    /// A local server that does `serve` with each connection, on a thread that lives as long as the test process.
    fn server(serve: fn(std::net::TcpStream)) -> std::net::SocketAddr {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || serve(stream));
            }
        });
        at
    }

    fn gives_up(url: &str, proto: &str, name: &str) {
        let to = crate::test_root().join(format!("lamp-sim-{name}-{}", std::process::id()));
        let began = std::time::Instant::now();
        assert!(!download(url, &to, proto, 2, 2, &|_| {}).unwrap(), "{url}");
        assert!(
            began.elapsed() < std::time::Duration::from_secs(20),
            "{:?}",
            began.elapsed()
        );
        let _ = fs::remove_file(to);
    }

    #[test]
    fn a_connection_that_is_never_made_is_given_up_in_seconds() {
        // Accepted, and the TLS handshake never answered.
        let at = server(|stream| {
            std::thread::sleep(std::time::Duration::from_secs(60));
            drop(stream);
        });
        gives_up(&format!("https://{at}/model.onnx"), "=https", "mute");
    }

    #[test]
    fn a_transfer_that_stops_is_given_up_in_seconds() {
        // The headers and a few bytes of a large file, then nothing.
        let at = server(|mut stream| {
            use std::io::Write;
            let _ = std::io::Read::read(&mut stream, &mut [0u8; 1024]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\nabc");
            std::thread::sleep(std::time::Duration::from_secs(60));
        });
        gives_up(&format!("http://{at}/model.onnx"), "=http", "stalled");
    }

    #[test]
    fn the_same_voice_model_is_a_pinned_https_release_file() {
        let pin = pin_of(SAME_VOICE).unwrap();
        assert!(pin.url.starts_with("https://") && pin.url.ends_with(SAME_VOICE));
        assert!(pin.bytes > 1_000_000 && pin.sha256.len() == 64);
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
