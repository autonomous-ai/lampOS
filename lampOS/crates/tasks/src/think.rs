//! HTTP client shared by the task watch judge.
use serde_json::{Value, json};
use std::sync::Arc;
use std::{
    fs::OpenOptions,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};
pub(crate) const ENDPOINT: &str = "http://127.0.0.1:7741/v1/deepseek/chat/completions";
/// [`ENDPOINT`], or in a `sim-paths` build at the forwarder port lamp-sim chose.
pub(crate) fn endpoint() -> String {
    match crate::gateway::sim_port("LAMP_SIM_FORWARDER_PORT") {
        Some(port) => ENDPOINT.replacen(":7741/", &format!(":{port}/"), 1),
        None => ENDPOINT.into(),
    }
}
pub const MAX_BODY_BYTES: usize = 64 * 1024;
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
pub const CONNECT_WAIT: Duration = Duration::from_millis(300);
/// The forwarder's HTTP-only client, waiting at most `model_wait` for an
/// answer (also `crate::watch_judge`'s, #10046).
pub(crate) fn client(model_wait: Duration) -> io::Result<reqwest::Client> {
    // reqwest's TLS features are unified across the workspace. Supply a
    // private provider so unrelated crates cannot make client construction
    // panic for lack of a global provider. No roots: this HTTP-only lane
    // cannot accidentally become an authenticated HTTPS client.
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| unavailable())?
    .with_root_certificates(rustls::RootCertStore::empty())
    .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(CONNECT_WAIT)
        .timeout(model_wait)
        .build()
        .map_err(|_| unavailable())
}

fn unavailable() -> io::Error {
    io::Error::other("think unavailable")
}

pub(crate) fn read_token(path: &Path) -> io::Result<String> {
    // NONBLOCK prevents a substituted FIFO from blocking startup before fstat.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| unavailable())?;
    if !file.metadata().map_err(|_| unavailable())?.is_file() {
        return Err(unavailable());
    }
    let mut text = String::new();
    file.take(130)
        .read_to_string(&mut text)
        .map_err(|_| unavailable())?;
    let token = text.trim();
    if text.len() >= 130 || !crate::hermes_config::token_is_plain(token) {
        return Err(unavailable());
    }
    Ok(token.to_owned())
}

/// One chat of `messages` through the forwarder at `endpoint` with its
/// local `token`, thinking off: the reply's text, or why none (also
/// `crate::watch_judge`'s, #10046).
pub(crate) async fn ask(
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
    messages: Vec<Value>,
) -> Result<String, &'static str> {
    let body = serde_json::to_vec(
        &json!({"model":crate::hermes_config::MODEL,"stream":false,"messages":messages}),
    )
    .map_err(|_| "invalid_request")?;
    if body.len() > MAX_BODY_BYTES {
        return Err("request_too_large");
    }
    // The credential is added only here, never accepted from the local caller.
    let mut response = client
        .post(endpoint)
        // The forwarder selects the real upstream (including own keys), so
        // it applies thinking=disabled only when that route is DeepSeek.
        .header("x-lamp-think-fast", "1")
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(backend_error)?;
    if !response.status().is_success() {
        return Err("backend_error");
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BODY_BYTES as u64)
    {
        return Err("backend_reply_too_large");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(backend_error)? {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err("backend_reply_too_large");
        }
        body.extend_from_slice(&chunk);
    }
    extract(&body)
}

fn backend_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "backend_timeout"
    } else {
        "backend_unavailable"
    }
}

fn extract(body: &[u8]) -> Result<String, &'static str> {
    let value: Value = serde_json::from_slice(body).map_err(|_| "backend_invalid_reply")?;
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .ok_or("backend_invalid_reply")?;
    let message = &choice["message"];
    if choice["finish_reason"] == "content_filter"
        || message.get("refusal").is_some_and(|v| !v.is_null())
    {
        return Err("backend_refused");
    }
    let text = message["content"].as_str().ok_or("backend_invalid_reply")?;
    if text.trim().is_empty() {
        return Err("backend_empty_reply");
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err("backend_reply_too_large");
    }
    Ok(text.to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        os::unix::fs::symlink,
        thread::{self, JoinHandle},
    };
    pub(crate) const TOKEN: &str = "test_local_token_01234567890123456789";
    pub(crate) fn stub(
        status: &str,
        body: &str,
        count: usize,
        delay: Duration,
    ) -> (String, JoinHandle<Vec<Value>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/deepseek/chat/completions",
            listener.local_addr().unwrap()
        );
        let status = status.to_owned();
        let body = body.to_owned();
        let worker = thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..count {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line, "POST /v1/deepseek/chat/completions HTTP/1.1\r\n");
                let mut length = 0;
                let mut auth = false;
                let mut fast = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.trim() == "x-lamp-think-fast: 1" {
                        fast = true;
                    }
                    if line.trim() == format!("authorization: Bearer {TOKEN}") {
                        auth = true;
                    }
                }
                assert!(auth);
                assert!(fast, "fast intent must reach the route-owning forwarder");
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                requests.push(serde_json::from_slice(&sent).unwrap());
                thread::sleep(delay);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
            requests
        });
        (endpoint, worker)
    }

    #[test]
    fn token_is_bounded_plain_regular_and_not_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        for bad in [
            "".into(),
            "x".repeat(131),
            format!("{TOKEN}\r\nAuthorization: bad"),
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(read_token(&path).is_err());
        }
        std::fs::write(&path, format!("{TOKEN}\n")).unwrap();
        assert_eq!(read_token(&path).unwrap(), TOKEN);
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(read_token(&link).is_err());
        assert!(read_token(dir.path()).is_err());
        let fifo = dir.path().join("fifo");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        assert!(read_token(&fifo).is_err());
    }
}
