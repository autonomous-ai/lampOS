//! `lamp-sim keys set|remove`: puts one voice key into the developer's own keys file (`keys.rs`: `~/.config/lampos/voice-keys.toml`)
//! so a person never writes TOML by hand. Moves no key anywhere but that file, and to the service's own address for one check.
//!
//! The rules:
//! - The key is read from a hidden prompt (terminal echo off) or, with `--stdin`, one line from standard input. Never from an
//!   argument (a command line is public to every process) and never from the environment.
//! - It is stored in the file `keys.rs` reads, mode 0600, whole-file written to a new 0600 file beside it and renamed into
//!   place (a reader never sees half a file), merged with the keys already there. The folder is made 0700 if it is new. A
//!   path inside a git work tree is refused: a key must not sit where `git add -A` can find it. A symbolic link, a file that
//!   is not yours, or one that others can read is refused with the line that fixes it (`--fix-mode` makes it 0600).
//! - Before it is kept, ONE request to the service's own address checks it (`curl`, which gets the key on its standard input
//!   as a config, never in an argument or its environment; 5 s, https only, no redirect followed): 401 and 403 refuse it and the
//!   file is not touched; any other answer, or no way to ask, stores nothing unless `--no-check` is given.
//! - Nothing printed holds a value: the name, the file and the length only.
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Stdio,
};

use crate::keys::{KEYS, MOST_KEY_BYTES, Refusal, from_file, text_of, wipe};

/// A key's place in [`KEYS`] from what a person types: `deepgram` or `own.deepgram`.
pub fn resolve(name: &str) -> Result<usize, Refusal> {
    // The relay's two are `relay` and `relay_url` as a person says them (`key` alone would mean nothing).
    let name = match name {
        "relay" => "relay.key",
        "relay_url" => "relay.url",
        other => other,
    };
    KEYS.iter()
        .position(|(group, key, _)| {
            (*group != "relay" && name == *key) || name == format!("{group}.{key}")
        })
        .ok_or_else(|| {
            Refusal(format!(
                "no key called {name:?}: lamp-sim knows {}",
                KEYS.iter()
                    .map(|(group, key, _)| if *group == "relay" {
                        format!(
                            "relay{}",
                            if *key == "key" {
                                String::new()
                            } else {
                                format!("_{key}")
                            }
                        )
                    } else {
                        (*key).to_owned()
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
}

/// The place `path` really is: its deepest existing ancestor with every symbolic link resolved, then the names that do not exist yet.
/// A folder that is a link into a repository is the repository's.
fn really(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut rest = Vec::new();
    let mut at = absolute.as_path();
    loop {
        if let Ok(found) = std::fs::canonicalize(at) {
            return Some(
                rest.iter()
                    .rev()
                    .fold(found, |joined, name| joined.join(name)),
            );
        }
        rest.push(at.file_name()?.to_owned());
        at = at.parent()?;
    }
}

/// A path inside a git work tree (any folder above where it really is holds `.git`), links resolved.
fn in_git_tree(path: &Path) -> Option<PathBuf> {
    really(path)?
        .ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
        .map(Path::to_owned)
}

/// The file's text for the values: `[group]` tables in [`KEYS`]' order, each value a quoted string. The values are
/// text `text_of` accepts, so only `\` and `"` need escaping.
fn render(values: &[Option<String>]) -> String {
    let mut out = String::new();
    let mut group = "";
    for (at, (g, name, _)) in KEYS.iter().enumerate() {
        let Some(value) = &values[at] else { continue };
        if *g != group {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[{g}]\n"));
            group = g;
        }
        out.push_str(&format!(
            "{name} = \"{}\"\n",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    out
}

/// Checks the file and the folder are fit to keep keys in (not in a git tree; the file, if there, yours and not a link) and
/// gives the mode that must be fixed, if any: `Some(mode)` when others can read it.
fn fit(path: &Path) -> Result<Option<u32>, Refusal> {
    if let Some(tree) = in_git_tree(path) {
        return Err(Refusal(format!(
            "{} is inside the git work tree {}: keep the keys outside any repository",
            path.display(),
            tree.display()
        )));
    }
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Refusal(format!(
            "{} cannot be read ({})",
            path.display(),
            error.kind()
        ))),
        Ok(info) if info.file_type().is_symlink() => Err(Refusal(format!(
            "{} is a symbolic link; keep the keys in a file there, not a link to one",
            path.display()
        ))),
        Ok(info) if !info.is_file() => {
            Err(Refusal(format!("{} is not a regular file", path.display())))
        }
        Ok(info) if info.uid() != rustix::process::geteuid().as_raw() => Err(Refusal(format!(
            "{} is not owned by you; keys are kept only in your own file",
            path.display()
        ))),
        Ok(info) if info.mode() & 0o077 != 0 => Ok(Some(info.mode() & 0o777)),
        Ok(_) => Ok(None),
    }
}

/// Writes `values` to `path`: a new 0600 file in the same folder, written and synced, then renamed over the old one.
fn write_whole(path: &Path, values: &[Option<String>]) -> Result<(), Refusal> {
    let shown = path.display();
    let folder = path
        .parent()
        .filter(|f| !f.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !folder.exists() {
        // Only a folder this call makes is given 0700; an existing one is the person's to decide.
        let mut made = fs::DirBuilder::new();
        made.recursive(true).mode(0o700);
        made.create(folder)
            .map_err(|e| Refusal(format!("{shown}: cannot make its folder ({})", e.kind())))?;
    }
    let mut text = render(values);
    if text.len() as u64 > crate::keys::MOST_FILE_BYTES {
        let size = text.len();
        let mut bytes = std::mem::take(&mut text).into_bytes();
        bytes.iter_mut().for_each(|b| *b = 0);
        std::hint::black_box(&bytes);
        return Err(Refusal(format!(
            "{shown}: with this key the file would be {size} bytes, over the {} the reader takes; nothing was changed",
            crate::keys::MOST_FILE_BYTES
        )));
    }
    let temp = folder.join(format!(
        ".voice-keys.{}.{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos())
    ));
    let written = (|| -> io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    // The copy of the keys is wiped whatever happened; a temp file the rename did not take is removed.
    let mut bytes = std::mem::take(&mut text).into_bytes();
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(Refusal(format!(
            "{shown}: the keys could not be written ({}); nothing was changed",
            error.kind()
        )));
    }
    Ok(())
}

/// Where a set stands: what was kept and how long the value was (never the value).
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    pub length: usize,
    pub fixed_mode: Option<u32>,
    pub replaced: bool,
}

/// Keeps `value` as key `at`, merged with what the file holds. `fix_mode`: a file others can read is made 0600 first
/// (otherwise it is refused, with the `chmod` line). Nothing is written when anything is refused.
pub fn set(path: &Path, at: usize, value: &str, fix_mode: bool) -> Result<Kept, Refusal> {
    let (group, name, _) = KEYS[at];
    let full = format!("{group}.{name}");
    let value = text_of(&full, "the prompt", value)?
        .ok_or_else(|| Refusal(format!("{full} is empty: nothing was stored")))?;
    // A key is sent to the address beside it, so that address must be one lamp-voice would take: https, a host, no ? # or @.
    if matches!(full.as_str(), "own.deepseek_url" | "relay.url")
        && !crate::real_voice::service_url_ok(&value)
    {
        return Err(Refusal(format!(
            "{full} must be an https:// address with a host and no ? # or @: the key is sent there"
        )));
    }
    let loose = fit(path)?;
    let mut fixed_mode = None;
    if let Some(mode) = loose {
        if !fix_mode {
            return Err(Refusal(format!(
                "{} can be read by others (mode {mode:o}); run: chmod 600 {} (or give --fix-mode)",
                path.display(),
                path.display()
            )));
        }
        // On the file we have just seen, not through a link that appeared since: open without following, then chmod the fd.
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(path)
            .map_err(|e| Refusal(format!("{}: {}", path.display(), e.kind())))?;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| Refusal(format!("{}: {}", path.display(), e.kind())))?;
        fixed_mode = Some(mode);
    }
    let mut values = from_file(path)?;
    let replaced = values[at].is_some();
    values[at] = Some(value);
    let length = values[at].as_ref().map_or(0, |v| v.chars().count());
    let result = write_whole(path, &values);
    values.iter_mut().flatten().for_each(wipe);
    result?;
    Ok(Kept {
        name: full,
        length,
        fixed_mode,
        replaced,
    })
}

/// Takes key `at` out of the file; false when it was not there. The file is left in place (0600) even when it ends empty.
pub fn remove(path: &Path, at: usize) -> Result<bool, Refusal> {
    if let Some(mode) = fit(path)? {
        return Err(Refusal(format!(
            "{} can be read by others (mode {mode:o}); run: chmod 600 {}",
            path.display(),
            path.display()
        )));
    }
    let mut values = from_file(path)?;
    let was = values[at].is_some();
    if was {
        values[at] = None;
        let result = write_whole(path, &values);
        values.iter_mut().flatten().for_each(wipe);
        result?;
    }
    Ok(was)
}

// ---- the check -----------------------------------------------------------------------------------------------------

/// What the service said to the one request.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    Works,
    Refused,
    /// Not 2xx, 401 or 403 (402 and 429 too: the check does not look at an allowance, so they say nothing of the key), or no
    /// way to ask: said, and nothing stored without `--no-check`.
    Unknown(String),
    /// Nothing to ask (the DeepSeek address is not a secret).
    NotChecked,
}

/// The request for key `name`: the address and the header the service documents. None: not a secret to check.
fn request_for(name: &str, key: &str, deepseek_url: Option<&str>) -> Option<(String, String)> {
    Some(match name {
        // The company relay's (or `relay.url`'s) list of ElevenLabs' models, the GET the voice makes itself to warm its speech
        // connection: no text is sent, so nothing is billed. The key is a bearer, as on every relay service. `deepseek_url` is the
        // relay's address here.
        "relay" => (
            format!(
                "{}/models",
                crate::real_voice::relay_elevenlabs(
                    deepseek_url.unwrap_or(crate::real_voice::RELAY_URL)
                )
            ),
            format!("Authorization: Bearer {key}"),
        ),
        "deepseek" => (
            format!(
                "{}/models",
                deepseek_url
                    .unwrap_or("https://api.deepseek.com")
                    .trim_end_matches('/')
            ),
            format!("Authorization: Bearer {key}"),
        ),
        "deepgram" => (
            "https://api.deepgram.com/v1/auth/token".to_owned(),
            format!("Authorization: Token {key}"),
        ),
        "gemini" => (
            "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1".to_owned(),
            format!("x-goog-api-key: {key}"),
        ),
        "elevenlabs" => (
            "https://api.elevenlabs.io/v1/user".to_owned(),
            format!("xi-api-key: {key}"),
        ),
        "openai" => (
            "https://api.openai.com/v1/models".to_owned(),
            format!("Authorization: Bearer {key}"),
        ),
        _ => return None,
    })
}

/// One request, by `program` (`curl`): the address and the key's header are its config on STANDARD INPUT, so the key is in no
/// argument and no environment variable (`keys::command` drops every `LAMPOS_VOICE_*`); `--proto =https` and no `-L`: an
/// address that is not https, or a redirect, is never followed with the key.
pub fn check_with(program: &str, name: &str, key: &str, deepseek_url: Option<&str>) -> Checked {
    let Some((url, header)) = request_for(name, key, deepseek_url) else {
        return Checked::NotChecked;
    };
    send_check(program, &url, &header, &[])
}

/// The one request of [`check_with`]: `--disable` is the FIRST argument, so curl reads no `.curlrc` of the user's (a default
/// configuration could add a second address to send the header to, or a trace file that writes it down); `extra` is environment
/// for a test that gives curl a home of its own.
pub(crate) fn send_check(
    program: &str,
    url: &str,
    header: &str,
    extra: &[(&str, &std::ffi::OsStr)],
) -> Checked {
    if !url.starts_with("https://") {
        return Checked::Unknown("the address is not https".to_owned());
    }
    let mut config = format!("url = \"{url}\"\nheader = \"{header}\"\n");
    let spawned = crate::keys::command(program)
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--max-time",
            "5",
            "--proto",
            "=https",
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}",
            "--config",
            "-",
        ])
        .envs(extra.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            wipe(&mut config);
            return Checked::Unknown(format!("cannot run {program} ({})", error.kind()));
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    wipe(&mut config);
    let Ok(output) = child.wait_with_output() else {
        return Checked::Unknown(format!("{program} did not finish"));
    };
    let code = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    match code.parse::<u16>() {
        Ok(200..=299) => Checked::Works,
        Ok(401 | 403) => Checked::Refused,
        Ok(0) | Err(_) => Checked::Unknown("the service could not be reached".to_owned()),
        Ok(other) => Checked::Unknown(format!("the service answered {other}")),
    }
}

/// The one line the start says about the relay key in use: accepted, refused (401/403), or set but the relay could not check
/// it now (no answer, 402/429, or nothing to ask). Never the key.
pub fn relay_start_line(curl: &str, key: &str, url: Option<&str>) -> String {
    relay_start(curl, key, url).0
}

/// [`relay_start_line`], and whether it is bad news a person must see on the terminal (a refusal, or no answer): the quiet start
/// shows only those; an accepted or unchecked key is only in the log.
pub fn relay_start(curl: &str, key: &str, url: Option<&str>) -> (String, bool) {
    match check_with(curl, "relay", key, url) {
        Checked::Works => ("relay key: accepted by the relay (its allowance is not checked)".to_owned(), false),
        Checked::NotChecked => ("relay key: set".to_owned(), false),
        Checked::Refused => (
            "relay key: refused (401/403): the voice and the agent will not answer; check LAMP_RELAY_KEY".to_owned(),
            true,
        ),
        Checked::Unknown(why) => (
            format!(
                "relay key: set, the relay could not check it now ({why}): try again; is the network, or LAMP_RELAY_URL, right?"
            ),
            true,
        ),
    }
}

// ---- the prompt ----------------------------------------------------------------------------------------------------

/// One line of at most [`MOST_KEY_BYTES`] bytes (the line end taken off) from `reader`, read byte by byte so nothing is
/// buffered beyond it. A longer line is refused without keeping any of it.
pub fn read_line(reader: &mut dyn Read) -> Result<String, Refusal> {
    let mut bytes = Vec::new();
    let mut one = [0_u8; 1];
    loop {
        match reader.read(&mut one) {
            Ok(0) => break,
            Ok(_) if one[0] == b'\n' => break,
            Ok(_) => {
                if bytes.len() > MOST_KEY_BYTES {
                    bytes.iter_mut().for_each(|b| *b = 0);
                    return Err(Refusal(format!("the key is over {MOST_KEY_BYTES} bytes")));
                }
                bytes.push(one[0]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(Refusal(format!("cannot read the key ({})", error.kind()))),
        }
    }
    let text = String::from_utf8(bytes).map_err(|error| {
        let mut bytes = error.into_bytes();
        bytes.iter_mut().for_each(|b| *b = 0);
        Refusal("the key is not UTF-8 text".to_owned())
    })?;
    Ok(text)
}

/// Terminal echo off while it lives; restored on drop, so an error or a cancel leaves the terminal as it was. (An interrupt does not
/// unwind: the prompt turns SIGINT, SIGTERM and SIGHUP into a flag its read loop looks at, so even those end through this drop.)
struct NoEcho<'a> {
    fd: rustix::fd::BorrowedFd<'a>,
    saved: rustix::termios::Termios,
}

impl<'a> NoEcho<'a> {
    fn on(fd: rustix::fd::BorrowedFd<'a>) -> io::Result<NoEcho<'a>> {
        let saved = rustix::termios::tcgetattr(fd)?;
        let mut quiet = saved.clone();
        quiet.local_modes &= !rustix::termios::LocalModes::ECHO;
        rustix::termios::tcsetattr(fd, rustix::termios::OptionalActions::Flush, &quiet)?;
        Ok(NoEcho { fd, saved })
    }
}

impl Drop for NoEcho<'_> {
    fn drop(&mut self) {
        let _ = rustix::termios::tcsetattr(
            self.fd,
            rustix::termios::OptionalActions::Flush,
            &self.saved,
        );
    }
}

/// One line from the terminal `fd`, waiting in 100 ms looks so that `stop` (set by a signal) is seen at once; at most [`MOST_KEY_BYTES`].
fn read_tty(
    fd: rustix::fd::BorrowedFd<'_>,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<String, Refusal> {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::sync::atomic::Ordering;
    let mut bytes = Vec::new();
    let cancelled = |bytes: &mut Vec<u8>| {
        bytes.iter_mut().for_each(|b| *b = 0);
        Refusal("interrupted at the prompt: nothing was stored".to_owned())
    };
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(cancelled(&mut bytes));
        }
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        let look = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 100_000_000,
        };
        match poll(&mut fds, Some(&look)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(Refusal(format!("cannot read the key ({error})"))),
        }
        let mut one = [0u8; 1];
        match rustix::io::read(fd, &mut one) {
            Ok(0) => break,
            Ok(_) if one[0] == b'\n' => break,
            Ok(_) => {
                if bytes.len() > MOST_KEY_BYTES {
                    bytes.iter_mut().for_each(|b| *b = 0);
                    return Err(Refusal(format!("the key is over {MOST_KEY_BYTES} bytes")));
                }
                bytes.push(one[0]);
            }
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(Refusal(format!("cannot read the key ({error})"))),
        }
    }
    String::from_utf8(bytes).map_err(|error| {
        let mut bytes = error.into_bytes();
        bytes.iter_mut().for_each(|b| *b = 0);
        Refusal("the key is not UTF-8 text".to_owned())
    })
}

/// The prompt on terminal `fd`: echo off, `question` on standard error, one line, echo back on whatever happened.
fn prompt_on(
    fd: rustix::fd::BorrowedFd<'_>,
    question: &str,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<String, Refusal> {
    let quiet = NoEcho::on(fd)
        .map_err(|e| Refusal(format!("cannot turn the terminal's echo off ({e})")))?;
    eprint!("{question}");
    let _ = io::stderr().flush();
    let line = read_tty(fd, stop);
    drop(quiet);
    eprintln!();
    line
}

/// The key from the terminal with echo off, after `question` on standard error. Refused when standard input is not a terminal
/// (use `--stdin`). An interrupt (SIGINT, SIGTERM, SIGHUP) puts the echo back and stores nothing.
pub fn prompt(question: &str) -> Result<String, Refusal> {
    let stdin = rustix::stdio::stdin();
    if !rustix::termios::isatty(stdin) {
        return Err(Refusal(
            "standard input is not a terminal: type the key at the prompt, or pipe ONE line and give --stdin".to_owned(),
        ));
    }
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ids: Vec<_> = [
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ]
    .into_iter()
    .filter_map(|signal| signal_hook::flag::register(signal, std::sync::Arc::clone(&stop)).ok())
    .collect();
    let line = prompt_on(stdin, question, &stop);
    for id in ids {
        signal_hook::low_level::unregister(id);
    }
    line
}

// ---- the command ---------------------------------------------------------------------------------------------------

/// `lamp-sim keys set NAME [--stdin] [--no-check] [--fix-mode]`, `keys remove NAME`. Returns the text for standard output and
/// the exit code; `curl` is the program for the check (a test gives a stub).
pub fn command(
    args: &[String],
    path: &Path,
    curl: &str,
    read_key: &mut dyn FnMut(&str) -> Result<String, Refusal>,
) -> (String, i32) {
    let usage = "usage: lamp-sim keys | keys set NAME [--stdin] [--no-check] [--fix-mode] | keys remove NAME (NAME: gemini, deepseek, deepseek_url, deepgram, elevenlabs, openai, relay or relay_url)\n";
    let flags: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| a.starts_with("--"))
        .collect();
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let allowed: &[&str] = if words.first() == Some(&"set") {
        &["--stdin", "--no-check", "--fix-mode"]
    } else {
        &[]
    };
    if let Some(bad) = flags.iter().find(|f| !allowed.contains(f)) {
        return (format!("lamp-sim: no such option {bad}\n{usage}"), 2);
    }
    let fail = |refusal: Refusal| (format!("lamp-sim: {refusal}\n"), 2);
    match words.as_slice() {
        ["set", name] => {
            let at = match resolve(name) {
                Ok(at) => at,
                Err(refusal) => return fail(refusal),
            };
            let (group, key_name, _) = KEYS[at];
            // Refuse a bad file before asking for anything.
            if let Err(refusal) = fit(path).and_then(|loose| match loose {
                Some(mode) if !flags.contains(&"--fix-mode") => Err(Refusal(format!(
                    "{} can be read by others (mode {mode:o}); run: chmod 600 {} (or give --fix-mode)",
                    path.display(),
                    path.display()
                ))),
                _ => Ok(()),
            }) {
                return fail(refusal);
            }
            let question = format!(
                "{group}.{key_name} (kept in {}, mode 0600; nothing is shown as you type): ",
                path.display()
            );
            let mut value = match read_key(&question) {
                Ok(value) => value,
                Err(refusal) => return fail(refusal),
            };
            let outcome = (|| {
                let checked = if flags.contains(&"--no-check") {
                    Checked::NotChecked
                } else {
                    let relay = group == "relay" && key_name == "key";
                    let url = if key_name == "deepseek" || relay {
                        crate::keys::load_in(&|_| None, Some(path), &[])
                            .ok()
                            .and_then(|k| {
                                if relay { k.relay_url } else { k.deepseek_url }
                                    .map(|u| u.expose().trim().to_owned())
                            })
                    } else {
                        None
                    };
                    check_with(
                        curl,
                        if relay { "relay" } else { key_name },
                        value.trim_end_matches(['\r', '\n']),
                        url.as_deref(),
                    )
                };
                let said = match &checked {
                    Checked::Works => "the service accepted it",
                    Checked::NotChecked => "not checked",
                    Checked::Refused => {
                        return Err(Refusal(format!(
                            "{group}.{key_name} was refused by the service (401/403); nothing was stored"
                        )));
                    }
                    Checked::Unknown(why) => {
                        if !flags.contains(&"--no-check") {
                            return Err(Refusal(format!(
                                "{group}.{key_name} could not be checked ({why}); nothing was stored (give --no-check to store it unchecked)"
                            )));
                        }
                        "not checked"
                    }
                };
                let kept = set(path, at, &value, flags.contains(&"--fix-mode"))?;
                Ok(format!(
                    "{} {} ({} characters, {said}) in {}, mode 0600{}\n",
                    kept.name,
                    if kept.replaced { "replaced" } else { "stored" },
                    kept.length,
                    path.display(),
                    kept.fixed_mode.map_or_else(String::new, |m| format!(
                        "; the file's mode was {m:o}, now 600"
                    ))
                ))
            })();
            wipe(&mut value);
            match outcome {
                Ok(text) => (text, 0),
                Err(refusal) => fail(refusal),
            }
        }
        ["remove", name] => {
            match resolve(name).and_then(|at| remove(path, at).map(|was| (at, was))) {
                Ok((at, true)) => (
                    format!(
                        "{}.{} removed from {}\n",
                        KEYS[at].0,
                        KEYS[at].1,
                        path.display()
                    ),
                    0,
                ),
                Ok((at, false)) => (
                    format!(
                        "{}.{} was not in {}\n",
                        KEYS[at].0,
                        KEYS[at].1,
                        path.display()
                    ),
                    0,
                ),
                Err(refusal) => fail(refusal),
            }
        }
        _ => (usage.to_owned(), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    use std::{thread, time::Duration};

    const KEY: &str = "test-key-not-real-store";
    const OTHER: &str = "test-key-not-real-other";

    fn folder(name: &str) -> PathBuf {
        let dir = crate::test_root().join(format!("lsm-kstore-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(name: &str) -> usize {
        resolve(name).unwrap()
    }

    /// A stand-in `curl`: records its arguments, its environment and its standard input beside itself, answers `code`.
    fn stub(dir: &Path, code: &str) -> String {
        let path = dir.join("curl-stub");
        fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"$@\" > \"{d}/argv\"\nenv > \"{d}/env\"\ncat > \"{d}/stdin\"\nprintf %s {code}\n",
                d = dir.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        // A parallel test's fork can hold this file's write end for a moment, and exec then says "text file busy" (ETXTBSY):
        // run it once, harmlessly, until that has passed.
        for _ in 0..200 {
            let tried = std::process::Command::new(&path)
                .stdin(std::process::Stdio::null())
                .output();
            match tried {
                Err(error) if error.raw_os_error() == Some(26) => {
                    thread::sleep(Duration::from_millis(10))
                }
                _ => break,
            }
        }
        path.display().to_string()
    }

    #[test]
    fn a_key_is_stored_0600_in_a_new_0700_folder_and_the_others_in_the_file_stay() {
        let dir = folder("set");
        let path = dir.join("lampos/voice-keys.toml");
        let first = set(&path, at("deepgram"), OTHER, false).unwrap();
        assert_eq!(
            first,
            Kept {
                name: "own.deepgram".into(),
                length: OTHER.len(),
                fixed_mode: None,
                replaced: false
            }
        );
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
            0o700
        );
        let second = set(&path, at("gemini"), KEY, false).unwrap();
        assert!(!second.replaced);
        assert!(
            set(&path, at("gemini"), "test-key-not-real-new", false)
                .unwrap()
                .replaced
        );
        let keys = crate::keys::load(&|_| None, Some(&path)).unwrap();
        assert_eq!(keys.deepgram.as_ref().unwrap().expose(), OTHER);
        assert_eq!(
            keys.gemini.as_ref().unwrap().expose(),
            "test-key-not-real-new"
        );
        // No temporary file is left beside it.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_quote_and_a_backslash_in_a_key_round_trip() {
        let dir = folder("quote");
        let path = dir.join("keys.toml");
        let odd = r#"a"b\c d"#;
        set(&path, at("openai"), odd, false).unwrap();
        let keys = crate::keys::load(&|_| None, Some(&path)).unwrap();
        assert_eq!(keys.openai.as_ref().unwrap().expose(), odd);
    }

    #[test]
    fn a_path_in_a_git_tree_a_link_a_loose_file_and_an_empty_key_are_refused_and_change_nothing() {
        let dir = folder("refuse");
        let tree = dir.join("repo");
        fs::create_dir_all(tree.join(".git")).unwrap();
        let inside = tree.join("sub/keys.toml");
        assert!(
            set(&inside, at("gemini"), KEY, false)
                .unwrap_err()
                .0
                .contains("git work tree")
        );
        assert!(!tree.join("sub").exists());

        let real = dir.join("real.toml");
        fs::write(&real, "").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("link.toml");
        symlink(&real, &link).unwrap();
        assert!(
            set(&link, at("gemini"), KEY, false)
                .unwrap_err()
                .0
                .contains("symbolic link")
        );

        let loose = dir.join("loose.toml");
        fs::write(&loose, "[own]\ndeepgram = \"test-key-not-real-old\"\n").unwrap();
        fs::set_permissions(&loose, fs::Permissions::from_mode(0o644)).unwrap();
        let refused = set(&loose, at("gemini"), KEY, false).unwrap_err().0;
        assert!(
            refused.contains("chmod 600") && refused.contains("--fix-mode"),
            "{refused}"
        );
        assert_eq!(fs::metadata(&loose).unwrap().mode() & 0o777, 0o644);
        assert!(!fs::read_to_string(&loose).unwrap().contains(KEY));

        let fixed = set(&loose, at("gemini"), KEY, true).unwrap();
        assert_eq!(fixed.fixed_mode, Some(0o644));
        assert_eq!(fs::metadata(&loose).unwrap().mode() & 0o777, 0o600);
        assert!(
            fs::read_to_string(&loose)
                .unwrap()
                .contains("test-key-not-real-old")
        );

        assert!(
            set(&dir.join("e.toml"), at("gemini"), "", false)
                .unwrap_err()
                .0
                .contains("empty")
        );
        assert!(set(&dir.join("e.toml"), at("gemini"), "a\u{7}b", false).is_err());
        assert!(!dir.join("e.toml").exists());
    }

    #[test]
    fn remove_takes_one_key_out_and_says_when_it_was_not_there() {
        let dir = folder("remove");
        let path = dir.join("keys.toml");
        set(&path, at("gemini"), KEY, false).unwrap();
        set(&path, at("deepgram"), OTHER, false).unwrap();
        assert!(remove(&path, at("gemini")).unwrap());
        assert!(!remove(&path, at("gemini")).unwrap());
        let keys = crate::keys::load(&|_| None, Some(&path)).unwrap();
        assert!(keys.gemini.is_none());
        assert!(keys.deepgram.is_some());
        assert!(!fs::read_to_string(&path).unwrap().contains(KEY));
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        // No file: nothing to remove, no file made.
        assert!(!remove(&dir.join("none.toml"), 0).unwrap());
        assert!(!dir.join("none.toml").exists());
    }

    #[test]
    fn the_check_puts_the_key_on_standard_input_only_and_reads_the_answer() {
        let dir = folder("check");
        for (code, want) in [
            ("200", Checked::Works),
            ("401", Checked::Refused),
            ("403", Checked::Refused),
            ("500", Checked::Unknown("the service answered 500".into())),
            (
                "000",
                Checked::Unknown("the service could not be reached".into()),
            ),
        ] {
            let program = stub(&dir, code);
            assert_eq!(check_with(&program, "deepgram", KEY, None), want, "{code}");
            let argv = fs::read_to_string(dir.join("argv")).unwrap();
            let env = fs::read_to_string(dir.join("env")).unwrap();
            let stdin = fs::read_to_string(dir.join("stdin")).unwrap();
            assert!(
                !argv.contains(KEY) && !env.contains(KEY),
                "the key is in an argument or the environment"
            );
            // (`keys::command` drops every LAMPOS_VOICE_* of lamp-sim's own environment; keys.rs tests that rule.)
            assert!(
                !env.contains("LAMPOS_VOICE_"),
                "a key variable reached the check"
            );
            assert!(
                argv.starts_with("--disable "),
                "curl must read no .curlrc: {argv}"
            );
            assert!(argv.contains("--proto =https") && !argv.contains(" -L"));
            assert!(
                stdin.contains("url = \"https://api.deepgram.com/v1/auth/token\"")
                    && stdin.contains(&format!("Token {KEY}")),
                "{stdin}"
            );
        }
        // A DeepSeek key goes to the person's own https address; the address itself is no secret and is not checked.
        let program = stub(&dir, "200");
        assert_eq!(
            check_with(&program, "deepseek", KEY, Some("https://x.invalid/v1/")),
            Checked::Works
        );
        assert!(
            fs::read_to_string(dir.join("stdin"))
                .unwrap()
                .contains("url = \"https://x.invalid/v1/models\"")
        );
        assert_eq!(
            check_with(&program, "deepseek_url", "https://x.invalid", None),
            Checked::NotChecked
        );
        assert!(matches!(
            check_with(&program, "deepseek", KEY, Some("http://x.invalid")),
            Checked::Unknown(_)
        ));
        assert!(matches!(
            check_with("/nonexistent/curl", "openai", KEY, None),
            Checked::Unknown(_)
        ));
    }

    fn run(dir: &Path, words: &[&str], code: &str, key: &str) -> (String, i32) {
        let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        let program = stub(dir, code);
        let mut give = |_: &str| Ok(key.to_owned());
        command(&args, &dir.join("keys.toml"), &program, &mut give)
    }

    #[test]
    fn the_command_stores_after_a_good_check_and_never_says_a_value() {
        let dir = folder("command");
        let (out, code) = run(&dir, &["set", "deepgram"], "200", KEY);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("own.deepgram stored")
                && out.contains("the service accepted it")
                && !out.contains(KEY),
            "{out}"
        );
        assert!(out.contains(&format!("{} characters", KEY.len())));
        // Refused by the service: nothing is stored over the old one.
        let (out, code) = run(&dir, &["set", "deepgram"], "401", "test-key-not-real-bad");
        assert_eq!(code, 2);
        assert!(
            out.contains("refused by the service") && !out.contains("test-key-not-real-bad"),
            "{out}"
        );
        assert!(
            fs::read_to_string(dir.join("keys.toml"))
                .unwrap()
                .contains(KEY)
        );
        // Could not check: not stored without --no-check, stored with it.
        let (out, code) = run(&dir, &["set", "openai"], "500", OTHER);
        assert_eq!(code, 2);
        assert!(out.contains("--no-check") && !out.contains(OTHER));
        assert!(
            !fs::read_to_string(dir.join("keys.toml"))
                .unwrap()
                .contains(OTHER)
        );
        let (out, code) = run(&dir, &["set", "openai", "--no-check"], "500", OTHER);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("not checked") && !out.contains(OTHER));
        // Remove, a bad name, a bad option, and no key typed.
        let (out, code) = run(&dir, &["remove", "openai"], "200", "");
        assert_eq!((code, out.contains("removed")), (0, true));
        assert_eq!(run(&dir, &["set", "nope"], "200", KEY).1, 2);
        assert_eq!(run(&dir, &["set", "openai", "--key=abc"], "200", KEY).1, 2);
        assert_eq!(run(&dir, &["set", "openai"], "200", "").1, 2);
    }

    /// The relay key's check, against a stand-in curl (no real relay, no real key): the one request it makes, and every answer.
    #[test]
    fn the_relay_key_is_checked_with_one_cheap_request_and_valid_invalid_and_quota_are_told_apart()
    {
        let dir = folder("relay-check");
        // The company relay by default, or `relay.url`; the key is a bearer on standard input only, and the request carries no text.
        let program = stub(&dir, "200");
        assert_eq!(check_with(&program, "relay", KEY, None), Checked::Works);
        let sent = fs::read_to_string(dir.join("stdin")).unwrap();
        assert!(
            sent.contains(
                "url = \"https://campaign-api.autonomous.ai/api/v1/ai/v1/elevenlabs/models\""
            ) && sent.contains(&format!("Authorization: Bearer {KEY}")),
            "{sent}"
        );
        assert!(!fs::read_to_string(dir.join("argv")).unwrap().contains(KEY));
        assert_eq!(
            check_with(
                &program,
                "relay",
                KEY,
                Some("https://relay.example.invalid/team/ai/")
            ),
            Checked::Works
        );
        assert!(
            fs::read_to_string(dir.join("stdin"))
                .unwrap()
                .contains("url = \"https://relay.example.invalid/team/ai/v1/elevenlabs/models\"")
        );
        for (code, want) in [
            ("200", Checked::Works),
            ("401", Checked::Refused),
            ("403", Checked::Refused),
            ("402", Checked::Unknown("the service answered 402".into())),
            ("429", Checked::Unknown("the service answered 429".into())),
            ("500", Checked::Unknown("the service answered 500".into())),
            (
                "000",
                Checked::Unknown("the service could not be reached".into()),
            ),
        ] {
            let program = stub(&dir, code);
            assert_eq!(check_with(&program, "relay", KEY, None), want, "{code}");
        }
        // `keys set relay`: valid is stored; invalid stores nothing; out of quota is stored and said; no answer stores nothing.
        let (out, code) = run(&dir, &["set", "relay"], "200", KEY);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("relay.key stored")
                && out.contains("the service accepted it")
                && !out.contains(KEY),
            "{out}"
        );
        let (out, code) = run(&dir, &["set", "relay"], "401", OTHER);
        assert_eq!(code, 2);
        assert!(
            out.contains("relay.key was refused") && !out.contains(OTHER),
            "{out}"
        );
        assert!(
            !fs::read_to_string(dir.join("keys.toml"))
                .unwrap()
                .contains(OTHER)
        );
        let (out, code) = run(&dir, &["set", "relay"], "429", OTHER);
        assert_eq!(code, 2, "{out}");
        assert!(
            out.contains("could not be checked")
                && out.contains("--no-check")
                && !out.contains(OTHER),
            "{out}"
        );
        assert!(
            !fs::read_to_string(dir.join("keys.toml"))
                .unwrap()
                .contains(OTHER)
        );
        let (out, code) = run(&dir, &["set", "relay"], "000", KEY);
        assert_eq!(code, 2);
        assert!(
            out.contains("could not be checked") && out.contains("--no-check"),
            "{out}"
        );
        // The address a key goes to is read from the file, so a staging relay is the one asked.
        let (_, code) = run(
            &dir,
            &["set", "relay_url"],
            "200",
            "https://relay.example.invalid/team/ai",
        );
        assert_eq!(code, 0);
        let (out, _) = run(&dir, &["set", "relay"], "200", KEY);
        assert!(out.contains("accepted"), "{out}");
        assert!(
            fs::read_to_string(dir.join("stdin"))
                .unwrap()
                .contains("url = \"https://relay.example.invalid/team/ai/v1/elevenlabs/models\"")
        );
    }

    /// The start's one line: nothing when the relay takes the key, one sentence each when it refuses, is out of quota or does not
    /// answer, and never the key.
    #[test]
    fn the_start_says_one_line_when_the_relay_refuses_runs_out_or_does_not_answer() {
        let dir = folder("relay-start");
        let line = |code: &str| relay_start_line(&stub(&dir, code), KEY, None);
        assert_eq!(
            line("200"),
            "relay key: accepted by the relay (its allowance is not checked)"
        );
        for (code, word) in [
            ("401", "refused"),
            ("403", "refused"),
            ("402", "relay key: set, the relay could not check it now"),
            ("429", "relay key: set, the relay could not check it now"),
            ("000", "relay key: set, the relay could not check it now"),
            ("500", "relay key: set, the relay could not check it now"),
        ] {
            let said = line(code);
            assert!(
                said.contains(word) && !said.contains(KEY) && !said.contains('\n'),
                "{code}: {said}"
            );
        }
    }

    /// Only a refusal or no answer is for the quiet start's terminal; an accepted key stays in the log.
    #[test]
    fn only_a_refusal_or_no_answer_is_for_the_terminal() {
        let dir = folder("relay-start-terminal");
        for (code, terminal) in [
            ("200", false),
            ("401", true),
            ("403", true),
            ("402", true),
            ("429", true),
            ("000", true),
            ("500", true),
        ] {
            let (line, bad) = relay_start(&stub(&dir, code), KEY, None);
            assert_eq!(bad, terminal, "{code}: {line}");
        }
    }

    #[test]
    fn a_line_is_read_up_to_its_end_and_a_long_one_is_refused() {
        assert_eq!(read_line(&mut &b"abc\nrest"[..]).unwrap(), "abc");
        assert_eq!(read_line(&mut &b""[..]).unwrap(), "");
        let long = vec![b'a'; MOST_KEY_BYTES + 10];
        assert!(read_line(&mut &long[..]).is_err());
        assert!(read_line(&mut &[0xff_u8, b'\n'][..]).is_err());
    }

    #[test]
    fn a_tty_less_standard_input_is_refused_by_the_prompt() {
        // The test's standard input is not a terminal.
        if !rustix::termios::isatty(rustix::stdio::stdin()) {
            assert!(prompt("x: ").unwrap_err().0.contains("--stdin"));
        }
    }

    #[test]
    fn the_names_a_person_types_are_the_files() {
        assert_eq!(at("deepgram"), at("own.deepgram"));
        assert_eq!(at("gemini"), at("main.gemini"));
        assert_eq!(at("relay"), at("relay.key"));
        assert_eq!(at("relay_url"), at("relay.url"));
        assert!(resolve("key").is_err());
    }

    #[test]
    fn curl_reads_no_curlrc_of_the_users_so_it_adds_no_address_and_writes_no_trace() {
        // A real curl, with a home whose .curlrc asks for a trace of everything: with `--disable` first it is not read.
        if std::process::Command::new("curl")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = folder("curlrc");
        let trace = dir.join("trace.txt");
        fs::write(
            dir.join(".curlrc"),
            format!(
                "trace = \"{}\"\nurl = \"https://127.0.0.1:9/second\"\n",
                trace.display()
            ),
        )
        .unwrap();
        let result = send_check(
            "curl",
            "https://127.0.0.1:9/first",
            &format!("Authorization: Token {KEY}"),
            &[
                ("HOME", dir.as_os_str()),
                ("CURL_HOME", dir.as_os_str()),
                ("XDG_CONFIG_HOME", dir.as_os_str()),
            ],
        );
        assert!(matches!(result, Checked::Unknown(_)), "{result:?}");
        assert!(
            !trace.exists(),
            "a .curlrc was read: {}",
            fs::read_to_string(&trace).unwrap_or_default().len()
        );
    }

    #[test]
    fn a_folder_that_is_a_link_into_a_repository_is_the_repositorys() {
        let dir = folder("parentlink");
        let repo = dir.join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("inside")).unwrap();
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        symlink(repo.join("inside"), outside.join("link")).unwrap();
        for path in [
            outside.join("link/keys.toml"),
            outside.join("link/new/keys.toml"),
        ] {
            let refused = set(&path, at("gemini"), KEY, false).unwrap_err().0;
            assert!(refused.contains("git work tree"), "{refused}");
        }
        assert!(!repo.join("inside/keys.toml").exists() && !repo.join("inside/new").exists());
    }

    #[test]
    fn an_update_that_would_make_the_file_too_big_to_read_is_refused_and_the_old_file_stays() {
        let dir = folder("toobig");
        let path = dir.join("keys.toml");
        let big = |c: char| c.to_string().repeat(4096);
        for (name, c) in [("deepseek", 'a'), ("deepgram", 'b'), ("elevenlabs", 'c')] {
            set(&path, at(name), &big(c), false).unwrap();
        }
        let before = fs::read(&path).unwrap();
        let refused = set(&path, at("openai"), &big('d'), false).unwrap_err().0;
        assert!(
            refused.contains("over the") && refused.contains("nothing was changed"),
            "{refused}"
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "the old file is untouched"
        );
        assert!(
            crate::keys::load(&|_| None, Some(&path)).is_ok(),
            "and still readable"
        );
        assert!(remove(&path, at("deepseek")).unwrap());
    }

    fn pty() -> (rustix::fd::OwnedFd, rustix::fd::OwnedFd) {
        use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let slave = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(std::ffi::OsStr::from_bytes(name.to_bytes()))
            .unwrap();
        (master, slave.into())
    }

    fn echo_on(fd: rustix::fd::BorrowedFd<'_>) -> bool {
        rustix::termios::tcgetattr(fd)
            .unwrap()
            .local_modes
            .contains(rustix::termios::LocalModes::ECHO)
    }

    #[test]
    fn the_prompt_reads_a_line_with_echo_off_and_puts_it_back() {
        use std::os::fd::AsFd;
        use std::sync::atomic::AtomicBool;
        let (master, slave) = pty();
        assert!(echo_on(slave.as_fd()));
        let stop = AtomicBool::new(false);
        let line = thread::scope(|scope| {
            let reader = scope.spawn(|| prompt_on(slave.as_fd(), "key: ", &stop));
            thread::sleep(Duration::from_millis(400));
            assert!(
                !echo_on(slave.as_fd()),
                "echo is off while the key is typed"
            );
            rustix::io::write(&master, b"test-key-not-real-typed\n").unwrap();
            reader.join().unwrap()
        });
        assert_eq!(line.unwrap(), "test-key-not-real-typed");
        assert!(echo_on(slave.as_fd()), "echo is back");
    }

    #[test]
    fn an_interrupt_at_the_prompt_stores_nothing_and_puts_the_echo_back() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_master, slave) = pty();
        let stop = AtomicBool::new(false);
        let line = thread::scope(|scope| {
            let reader = scope.spawn(|| prompt_on(slave.as_fd(), "key: ", &stop));
            thread::sleep(Duration::from_millis(400));
            assert!(!echo_on(slave.as_fd()));
            stop.store(true, Ordering::Relaxed); // what SIGINT, SIGTERM and SIGHUP do (signal_hook::flag)
            reader.join().unwrap()
        });
        assert!(line.unwrap_err().0.contains("interrupted"));
        assert!(echo_on(slave.as_fd()), "the terminal is as it was");
    }
}
