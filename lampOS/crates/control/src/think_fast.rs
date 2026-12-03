//! `think.fast`: a short answer from the lamp's chat model, asked of
//! lamp-tasks' think socket (`think.sock` in its folder, `LAMP_TASKS_THINK=on`
//! there): one request line `{"prompt", "system"?}`, one answer line
//! `{"text"}` or `{"error": "<code>"}`. For a paired computer the owner gave
//! `agent`, and for the ROS-style layer's `think/fast` service (docs/ros-door.md);
//! never an app's. The lamp's model, key and endpoint stay lamp-tasks': the
//! caller names none.
use crate::protocol::{Error, ErrorCode};
use serde_json::{Value, json};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// The socket's name in lamp-tasks' folder.
pub const SOCKET: &str = "think.sock";
/// The longest prompt lamp-tasks takes, in bytes.
pub const PROMPT_MAX_BYTES: usize = 8_192;
/// The longest system line lamp-tasks takes, in bytes.
pub const SYSTEM_MAX_BYTES: usize = 4_096;
/// Its own model wait is 8 s and its client's 9 s: this waits a little more.
const WAIT: Duration = Duration::from_secs(10);
/// The most an answer may be.
const ANSWER_MOST: u64 = 100 * 1024;

pub const OFF: &str = "Thinking fast is off on this lamp.";
pub const NOT_FOR_APPS: &str = "think.fast is not for an installed app yet.";

/// The request's own bounds, said before any socket is touched.
pub fn check(text: &str, system: Option<&str>) -> Result<(), String> {
    if text.trim().is_empty() || text.len() > PROMPT_MAX_BYTES {
        return Err(format!(
            "text: 1 to {PROMPT_MAX_BYTES} bytes, not only white space"
        ));
    }
    if system.is_some_and(|system| system.len() > SYSTEM_MAX_BYTES) {
        return Err(format!("system: at most {SYSTEM_MAX_BYTES} bytes"));
    }
    Ok(())
}

/// Asks the model through the socket at `dir/think.sock`: `{"text": ...}`, or
/// why not as the door says it. A missing socket is `off`: lamp-tasks has no
/// think lane on this lamp.
pub fn think(dir: &Path, text: &str, system: Option<&str>) -> Result<Value, Error> {
    let socket = dir.join(SOCKET);
    let mut stream = match UnixStream::connect(&socket) {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Err(Error::new(ErrorCode::Off, OFF));
        }
        Err(_) => return Err(unreachable()),
    };
    stream
        .set_read_timeout(Some(WAIT))
        .map_err(|_| unreachable())?;
    stream
        .set_write_timeout(Some(WAIT))
        .map_err(|_| unreachable())?;
    let mut line = json!({"prompt": text});
    if let Some(system) = system {
        line["system"] = json!(system);
    }
    let mut bytes = line.to_string().into_bytes();
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(|_| unreachable())?;
    let mut answer = String::new();
    BufReader::new(stream.take(ANSWER_MOST))
        .read_line(&mut answer)
        .map_err(|_| unreachable())?;
    let answer: Value = serde_json::from_str(answer.trim()).map_err(|_| unreachable())?;
    if let Some(text) = answer["text"].as_str() {
        return Ok(json!({"text": text}));
    }
    // lamp-tasks' codes, as the door's.
    Err(match answer["error"].as_str() {
        Some("invalid_request" | "request_too_large") => {
            Error::new(ErrorCode::BadRequest, "the lamp would not take that text")
        }
        Some("busy") => Error::new(
            ErrorCode::Busy,
            "the lamp is thinking of other things: try again",
        ),
        Some("backend_refused") => {
            Error::new(ErrorCode::Refused, "the model would not answer that")
        }
        _ => unreachable(),
    })
}

fn unreachable() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "The lamp's model isn't reachable right now.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// A folder of its own, made fresh.
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("think-fast-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A think socket that answers each line with `reply`, handing the line
    /// it read back for the test to look at.
    fn socket(
        name: &str,
        reply: &'static str,
    ) -> (std::path::PathBuf, std::thread::JoinHandle<String>) {
        let dir = folder(name);
        let listener = UnixListener::bind(dir.join(SOCKET)).unwrap();
        let serving = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            (&stream).write_all(reply.as_bytes()).unwrap();
            line
        });
        (dir, serving)
    }

    /// The prompt and the system line go as lamp-tasks reads them, the model
    /// is never named, and its text comes back.
    #[test]
    fn a_prompt_goes_to_the_socket_and_its_text_comes_back() {
        let (dir, serving) = socket("text", "{\"text\":\"Two.\"}\n");
        let answer = think(&dir, "What is one and one?", Some("Be brief.")).unwrap();
        assert_eq!(answer, json!({"text": "Two."}));
        let sent: Value = serde_json::from_str(&serving.join().unwrap()).unwrap();
        assert_eq!(
            sent,
            json!({"prompt": "What is one and one?", "system": "Be brief."})
        );
    }

    /// No socket is `off`; lamp-tasks' codes are the door's.
    #[test]
    fn no_socket_is_off_and_lamp_tasks_codes_are_the_doors() {
        let nowhere = folder("nowhere");
        assert_eq!(think(&nowhere, "x", None).unwrap_err().code, ErrorCode::Off);
        for (said, code) in [
            ("{\"error\":\"busy\"}\n", ErrorCode::Busy),
            ("{\"error\":\"invalid_request\"}\n", ErrorCode::BadRequest),
            ("{\"error\":\"backend_refused\"}\n", ErrorCode::Refused),
            ("{\"error\":\"backend_timeout\"}\n", ErrorCode::Unavailable),
            ("not json\n", ErrorCode::Unavailable),
        ] {
            let (dir, serving) = socket(&format!("code-{}", said.len()), said);
            assert_eq!(think(&dir, "x", None).unwrap_err().code, code, "{said}");
            serving.join().unwrap();
        }
    }

    #[test]
    fn the_bounds_are_checked_before_any_socket() {
        assert!(check("hello", None).is_ok());
        assert!(check("   ", None).is_err());
        assert!(check(&"x".repeat(PROMPT_MAX_BYTES + 1), None).is_err());
        assert!(check("hi", Some(&"x".repeat(SYSTEM_MAX_BYTES + 1))).is_err());
    }
}
