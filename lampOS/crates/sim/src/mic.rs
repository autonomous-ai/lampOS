//! The host's microphone as the ears' sound: 20 ms blocks of 16 kHz mono
//! S16LE given to the microphone feed (`mic_feed.rs`), which puts them on `mic1/audio`
//! as `lamp_msgs::Audio` carries them. The host's
//! microphone is opened by `ffmpeg` (PulseAudio on Linux, AVFoundation
//! on macOS; `LAMP_SIM_MIC` names another device), under a shell that closes
//! it when lamp-sim ends, even killed.
use crate::mic_feed::Feed;
use std::{
    io::{self, BufRead, Read},
    os::unix::process::CommandExt,
    process::Stdio,
};

/// Samples in a block (20 ms at 16 kHz), and its bytes.
const BLOCK_BYTES: usize = 320 * 2;

/// Publishes the host microphone until it ends. Returns why it did.
pub fn run(feed: &Feed) -> io::Result<()> {
    // Format and device reach the shell as environment values, never as text
    // of the script. `LAMP_SIM_MIC` names the device.
    let (host, default) = if cfg!(target_os = "macos") {
        ("avfoundation", ":0")
    } else {
        ("pulse", "default")
    };
    let given = std::env::var("LAMP_SIM_MIC").unwrap_or_else(|_| default.to_owned());
    let (format, device, pace) = input_of(host, &given);
    run_input(feed, format, &device, pace)
}

/// [`run`] for one input.
fn run_input(feed: &Feed, format: &str, device: &str, pace: &str) -> io::Result<()> {
    // `$PACE` is this file's own word (`-re` or nothing), never the developer's text.
    let script = "ffmpeg -loglevel error -nostdin $PACE -f \"$FORMAT\" -i \"$DEVICE\" -ac 1 -ar 16000 -f s16le - & F=$!; \
         while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do sleep 1; done; \
         kill $F 2>/dev/null";
    let mut child = crate::keys::command("sh")
        .args(["-c", script])
        .env("FORMAT", format)
        .env("DEVICE", device)
        .env("PACE", pace)
        .env("OWNER", std::process::id().to_string())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // The first thing said (why the device did not open) is kept; the rest is read and let go, so a talkative ffmpeg never waits.
    let said = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let mut lines = io::BufReader::new(stderr).lines().map_while(Result::ok);
            let first = lines.find(|line| !line.trim().is_empty());
            lines.for_each(drop);
            first
        })
    });
    let mut out = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no pipe"))?;
    let mut samples = [0u8; BLOCK_BYTES];
    let ended = loop {
        if let Err(error) = out.read_exact(&mut samples) {
            break error;
        }
        // The feed's own clock publishes it (mic_feed.rs): a device that opens late or stutters leaves no hole in the stream.
        feed.give(samples.to_vec());
    };
    let said = said.and_then(|reader| reader.join().ok().flatten());
    Err(said.map_or(ended, |line| io::Error::other(untagged(&line).to_owned())))
}

/// ffmpeg's line without its `[part @ 0x…]` tag.
fn untagged(line: &str) -> &str {
    let line = line.trim();
    line.strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
        .map_or(line, |(_, said)| said)
}

/// The one line said when the host's microphone cannot be read: why, what the lamp does without it, and how to get it back.
pub fn lost(error: &io::Error) -> String {
    format!(
        "lamp-sim: the host's microphone is not read ({error}). The lamp goes on with a silent microphone (nothing is heard, no room sounds or name): check that a microphone is there and this terminal may use it (or name one with LAMP_SIM_MIC), then start again"
    )
}

/// What ffmpeg opens for `LAMP_SIM_MIC`: the host's microphone (`host` is its
/// input format), or, when the value starts with `lavfi:`, a sound ffmpeg makes
/// itself (`lavfi:sine=frequency=440`), read at its own pace (`-re`: a made
/// source would otherwise come faster than real time and flood the bus), with
/// no host device opened: a machine with no microphone, or a test that must
/// hear the same sound every time. As with `LAMP_SIM_CAMERA`, a lavfi source
/// can read local files (`amovie=...`), so `LAMP_SIM_MIC` is the developer's own
/// setting, never taken from a request.
fn input_of(host: &'static str, given: &str) -> (&'static str, String, &'static str) {
    match given.strip_prefix("lavfi:") {
        Some(source) => ("lavfi", source.to_owned(), "-re"),
        None => (host, given.to_owned(), ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_that_cannot_be_opened_is_an_error_with_its_why_in_one_line() {
        // An input ffmpeg cannot open (or no ffmpeg at all): said by the program that failed, not "failed to fill whole buffer".
        let feed = Feed::default();
        let error = run_input(&feed, "lavfi", "no_such_filter_here", "").unwrap_err();
        assert!(!error.to_string().contains("fill whole buffer"), "{error}");
        let line = lost(&error);
        assert!(line.contains(&error.to_string()), "{line}");
        assert!(
            line.contains("goes on") && line.contains("start again"),
            "{line}"
        );
        assert!(!line.contains('\n'), "{line}");
    }

    #[test]
    fn ffmpegs_tag_is_left_off_its_line() {
        assert_eq!(
            untagged("[in#0 @ 0x57cc] Error opening input: No such process"),
            "Error opening input: No such process"
        );
        assert_eq!(
            untagged("sh: 1: ffmpeg: not found"),
            "sh: 1: ffmpeg: not found"
        );
    }

    #[test]
    fn a_lavfi_value_is_a_made_sound_at_its_own_pace_and_anything_else_the_hosts_microphone() {
        assert_eq!(
            input_of("avfoundation", "lavfi:sine=frequency=440"),
            ("lavfi", "sine=frequency=440".to_owned(), "-re")
        );
        assert_eq!(
            input_of("avfoundation", ":0"),
            ("avfoundation", ":0".to_owned(), "")
        );
        assert_eq!(
            input_of("pulse", "default"),
            ("pulse", "default".to_owned(), "")
        );
        // Only a leading `lavfi:` makes it one.
        assert_eq!(
            input_of("pulse", "x lavfi:sine"),
            ("pulse", "x lavfi:sine".to_owned(), "")
        );
    }
}
