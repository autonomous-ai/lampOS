//! The port's plain HTTP: a GET is answered with one of Mirror's files (the
//! kit's viewer), put into the binary at build time (`build.rs`, from
//! `dev/mirror/dist/`); `/` is its `index.html`. Without Mirror built in, `/`
//! is a one-line page
//! saying so. Under `/pip` it is the lamp library as wheels for a laptop's
//! pip (`crate::pip`); `/version` is what this bridge is, as JSON
//! (`crate::version`). A request that asks for a WebSocket is the protocol's
//! (`crate::client`), told apart before anything is read.
use crate::{
    apps::{Apps, AppsConfig},
    pip, version,
};
use serde_json::Value;
use std::io;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

mod viewer {
    include!(concat!(env!("OUT_DIR"), "/viewer_files.rs"));
}

/// The longest request head taken.
const MOST_HEAD: usize = 16 * 1024;

/// What `/` is without Mirror built in.
const PLACEHOLDER: &[u8] = b"<!doctype html><meta charset=\"utf-8\"><title>lamp-bridge</title><p>lamp-bridge: Mirror is not built into this binary; the lamp's topics and services are at ws://this-address:8765 (foxglove.websocket.v1).</p>\n";

const HTML: &str = "text/html; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";

/// A request's head, as far as the bridge reads it.
#[derive(Debug, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    pub target: String,
    /// It asks for a WebSocket (`Upgrade: websocket`).
    pub websocket: bool,
    /// Its bytes, up to and with the empty line that ends it.
    pub length: usize,
    /// Its `Host`, the lamp as the asker named it.
    pub host: Option<String>,
}

/// The request's head, looked at without taking it from the connection, so
/// that a WebSocket handshake still reads all of it.
pub async fn peek_head(stream: &TcpStream) -> io::Result<Head> {
    let mut buffer = vec![0; MOST_HEAD];
    loop {
        let read = stream.peek(&mut buffer).await?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if let Some(end) = buffer[..read]
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        {
            return parse(&buffer[..end + 4])
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an HTTP request"));
        }
        if read == buffer.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a request head over 16 KiB",
            ));
        }
        // The rest of the head has not come yet: a peek would return at once
        // with the same bytes.
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

pub fn parse(head: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    if !first.next()?.starts_with("HTTP/") {
        return None;
    }
    let (mut websocket, mut host) = (false, None);
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        let name = name.trim();
        if name.eq_ignore_ascii_case("upgrade") {
            websocket |= value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("websocket"));
        } else if name.eq_ignore_ascii_case("host") {
            host = Some(value.trim().to_owned());
        }
    }
    Some(Head {
        method,
        target,
        websocket,
        length: head.len(),
        host,
    })
}

/// Take the request's head from the connection, answer it and close. The
/// library `config` gives deployed apps is the one `/pip` and `/version`
/// tell of.
pub async fn answer(mut stream: TcpStream, head: &Head, apps: &Apps, config: &AppsConfig) {
    let mut taken = vec![0; head.length];
    if stream.read_exact(&mut taken).await.is_err() {
        return;
    }
    let _ = stream.write_all(&respond(head, apps, config)).await;
    let _ = stream.shutdown().await;
}

/// The whole response to the request `head`.
pub fn respond(head: &Head, apps: &Apps, config: &AppsConfig) -> Vec<u8> {
    let head_only = head.method == "HEAD";
    if head.method != "GET" && !head_only {
        return reply(
            "405 Method Not Allowed",
            TEXT,
            b"only GET and HEAD\n",
            false,
            "Allow: GET, HEAD\r\n",
        );
    }
    let path = head.target.split(['?', '#']).next().unwrap_or("/");
    if path == "/version" {
        let mut body = Value::Object(version::fields(config)).to_string();
        body.push('\n');
        return reply("200 OK", "application/json", body.as_bytes(), head_only, "");
    }
    if let Some((status, kind, body)) =
        pip::serve(path, head.host.as_deref(), || apps.wheels(config))
    {
        return reply(status, kind, &body, head_only, "");
    }
    match file(path) {
        Some((name, bytes)) => reply("200 OK", content_type(name), bytes, head_only, ""),
        None if path == "/" || path == "/index.html" => {
            reply("200 OK", HTML, PLACEHOLDER, head_only, "")
        }
        None => reply("404 Not Found", TEXT, b"not found\n", head_only, ""),
    }
}

/// Mirror's file at `path`, by its name under `dev/mirror/dist`: a folder's
/// is its `index.html`.
fn file(path: &str) -> Option<(&'static str, &'static [u8])> {
    let name = path.strip_prefix('/')?;
    let name = if name.is_empty() || name.ends_with('/') {
        format!("{name}index.html")
    } else {
        name.to_owned()
    };
    viewer::FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(file, bytes)| (*file, *bytes))
}

fn reply(status: &str, content_type: &str, body: &[u8], head_only: bool, extra: &str) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\n\
         X-Content-Type-Options: nosniff\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    if !head_only {
        out.extend_from_slice(body);
    }
    out
}

/// A file's type by its extension, as a browser needs it to run a module
/// script or show a picture.
pub fn content_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => HTML,
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        "stl" => "model/stl",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" | "md" => TEXT,
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer to `method` on `target`, with no library to serve.
    fn respond(method: &str, target: &str) -> Vec<u8> {
        let head =
            parse(format!("{method} {target} HTTP/1.1\r\nHost: lamp\r\n\r\n").as_bytes()).unwrap();
        let config = AppsConfig {
            library: Vec::new(),
            pyproject: None,
            ..AppsConfig::default()
        };
        super::respond(&head, &Apps::default(), &config)
    }

    #[test]
    fn version_is_what_the_bridge_is_as_json() {
        let answer = String::from_utf8(respond("GET", "/version")).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert!(
            head.contains("Content-Type: application/json\r\n"),
            "{head}"
        );
        let fields: Value = serde_json::from_str(body).unwrap();
        assert_eq!(fields["bridge_version"], version::VERSION);
        assert_eq!(fields["bridge_commit"], version::COMMIT);
        assert!(
            fields.get("library").is_none(),
            "no library built in here: {fields}"
        );
    }

    #[test]
    fn a_head_says_whether_it_asks_for_a_websocket() {
        let head = b"GET / HTTP/1.1\r\nHost: lamp\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Protocol: foxglove.websocket.v1\r\n\r\n";
        let read = parse(head).unwrap();
        assert!(read.websocket);
        assert_eq!(read.length, head.len());
        assert_eq!(read.host.as_deref(), Some("lamp"));
        let plain = parse(b"GET /assets/a.js?v=1 HTTP/1.1\r\nHost: lamp\r\n\r\n").unwrap();
        assert!(!plain.websocket);
        assert_eq!(plain.target, "/assets/a.js?v=1");
        assert!(parse(b"hello\r\n\r\n").is_none());
    }

    #[test]
    fn index_is_the_viewers_page_or_one_line_saying_none_is_built_in() {
        let page = respond("GET", "/");
        let text = String::from_utf8_lossy(&page);
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
        assert!(
            text.contains("Content-Type: text/html; charset=utf-8\r\n"),
            "{text}"
        );
        if viewer::FILES.iter().all(|(name, _)| *name != "index.html") {
            assert!(text.ends_with(std::str::from_utf8(PLACEHOLDER).unwrap()));
        }
        let head = String::from_utf8_lossy(&respond("HEAD", "/")).into_owned();
        assert!(head.ends_with("\r\n\r\n"), "no body for HEAD");
        assert!(
            String::from_utf8_lossy(&respond("GET", "/nothing-here.js"))
                .starts_with("HTTP/1.1 404")
        );
        assert!(String::from_utf8_lossy(&respond("POST", "/")).starts_with("HTTP/1.1 405"));
        // Every file built in is served by its own path, with its type.
        for (name, bytes) in viewer::FILES {
            let answer = respond("GET", &format!("/{name}"));
            assert!(answer.ends_with(bytes), "{name}");
            let text = String::from_utf8_lossy(&answer[..answer.len() - bytes.len()]).into_owned();
            assert!(text.contains(content_type(name)), "{name}");
        }
    }

    #[test]
    fn a_browser_gets_the_types_it_runs() {
        assert_eq!(content_type("index.html"), HTML);
        assert_eq!(
            content_type("assets/index-abc.js"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(content_type("a.CSS"), "text/css; charset=utf-8");
        assert_eq!(content_type("lamp.glb"), "model/gltf-binary");
        assert_eq!(content_type("noext"), "application/octet-stream");
    }
}
