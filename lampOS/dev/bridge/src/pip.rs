//! The lamp library served from the lamp itself, so a laptop installs it
//! offline and at once, from the same port as everything else:
//!
//! ```text
//! pip install --no-index --find-links http://lamp-xxxx.local:8765/pip/ --trusted-host lamp-xxxx.local --upgrade lampos-kit
//! ```
//!
//! The distribution is `lampos-kit`, imported as `lamp`, as its
//! `pyproject.toml` names it (PyPI's `lamp` is another project). `--no-index`
//! keeps PyPI out of it, so the install is the lamp's own and offline.
//! `--trusted-host`, because pip reads a page over plain HTTP only from a
//! host it is told to trust (loopback aside), and says it ignored it.
//!
//! Two wheels, made in memory at the first ask from the library built in
//! for deployed apps (`dev/python`, `build.rs`): `lampos_kit-<version>` of
//! `src/lamp/`, with the name, version, summary, licence, `requires-python`,
//! dependencies, URLs and console scripts its `pyproject.toml` gives; and
//! `websockets-<version>` of `vendor/websockets/`, with its licence. Each is
//! a zip of stored entries with `METADATA`, `WHEEL`, `RECORD` (each file's
//! sha256) and, for the library, `entry_points.txt`; the same files make the
//! same bytes.
//!
//! `/pip/` links both for `--find-links`; `/pip/simple/` is a PEP 503 simple
//! index of the same wheels, for `--index-url http://…:8765/pip/simple/`.
//! Every link is an absolute path with the wheel's `#sha256=`, which pip
//! checks.
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, fmt::Write as _};

/// What `/pip/` says without the library built in.
const NO_LIBRARY: &[u8] = b"the lamp library isn't built into this bridge\n";
const HTML: &str = "text/html; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
/// Every wheel's `WHEEL`: pure Python, any Python 3.
const WHEEL: &[u8] =
    b"Wheel-Version: 1.0\nGenerator: lamp-bridge\nRoot-Is-Purelib: true\nTag: py3-none-any\n";
/// The vendored websockets' metadata, as its own release gives it.
const WEBSOCKETS_SUMMARY: &str = "An implementation of the WebSocket Protocol (RFC 6455 & 7692)";
const WEBSOCKETS_LICENSE: &str = "BSD-3-Clause";
const WEBSOCKETS_PYTHON: &str = ">=3.9";

/// One wheel, whole, and what its links say of it.
#[derive(Clone, Debug)]
pub struct Wheel {
    /// The project's name as an index puts it (PEP 503): `lamp`.
    project: String,
    /// `<name>-<version>-py3-none-any.whl`.
    file: String,
    bytes: Vec<u8>,
    /// The wheel's sha256 in hex, each link's `#sha256=`.
    sha256: String,
    requires_python: Option<String>,
}

/// The wheels of `library` (`lamp/…`, `websockets/…`, as `build.rs` names
/// its files), named as `pyproject` says: none without the library, and
/// none, said once, when they can't be made.
pub fn made(library: &[(String, Vec<u8>)], pyproject: Option<&[u8]>) -> Vec<Wheel> {
    if library.is_empty() {
        return Vec::new();
    }
    wheels(library, pyproject).unwrap_or_else(|why| {
        eprintln!("lamp-bridge: no wheels for pip: {why}");
        Vec::new()
    })
}

fn wheels(library: &[(String, Vec<u8>)], pyproject: Option<&[u8]>) -> Result<Vec<Wheel>, String> {
    let pyproject = pyproject.ok_or("dev/python/pyproject.toml isn't built in")?;
    let project = Project::read(
        std::str::from_utf8(pyproject).map_err(|_| "pyproject.toml isn't UTF-8".to_owned())?,
    )?;
    let package = |folder: &str| -> Vec<(&str, &[u8])> {
        library
            .iter()
            .filter(|(name, _)| name.starts_with(folder))
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect()
    };
    let lamp = package("lamp/");
    if lamp.is_empty() {
        return Err("the library has no lamp package".into());
    }
    let mut metadata = format!(
        "Metadata-Version: 2.1\nName: {}\nVersion: {}\n",
        project.name, project.version
    );
    if let Some(summary) = &project.description {
        let _ = writeln!(metadata, "Summary: {}", one_line(summary));
    }
    if let Some(license) = &project.license {
        let _ = writeln!(metadata, "License: {}", one_line(license));
    }
    if let Some(requires) = &project.requires_python {
        let _ = writeln!(metadata, "Requires-Python: {requires}");
    }
    for dependency in &project.dependencies {
        let _ = writeln!(metadata, "Requires-Dist: {dependency}");
    }
    for (label, url) in &project.urls {
        let _ = writeln!(metadata, "Project-URL: {label}, {url}");
    }
    let mut extra = Vec::new();
    if !project.scripts.is_empty() {
        let mut points = String::from("[console_scripts]\n");
        for (script, target) in &project.scripts {
            let _ = writeln!(points, "{script} = {target}");
        }
        extra.push(("entry_points.txt", points.into_bytes()));
    }
    let mut out = vec![wheel(
        &project.name,
        &project.version,
        &lamp,
        &metadata,
        extra,
        project.requires_python.clone(),
    )];
    let websockets = package("websockets/");
    if !websockets.is_empty() {
        let version = websockets
            .iter()
            .find(|(name, _)| *name == "websockets/version.py")
            .and_then(|(_, bytes)| websockets_version(&String::from_utf8_lossy(bytes)))
            .ok_or("the vendored websockets names no version")?;
        let metadata = format!(
            "Metadata-Version: 2.1\nName: websockets\nVersion: {version}\n\
             Summary: {WEBSOCKETS_SUMMARY}\nLicense: {WEBSOCKETS_LICENSE}\n\
             Requires-Python: {WEBSOCKETS_PYTHON}\n"
        );
        let licence = websockets
            .iter()
            .find(|(name, _)| *name == "websockets/LICENSE")
            .map(|(_, bytes)| ("LICENSE", bytes.to_vec()));
        out.push(wheel(
            "websockets",
            &version,
            &websockets,
            &metadata,
            licence.into_iter().collect(),
            Some(WEBSOCKETS_PYTHON.into()),
        ));
    }
    Ok(out)
}

/// A header's value on one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The distribution `pyproject` names and its version: `("lamp", "0.1.0")`.
pub fn distribution(pyproject: &[u8]) -> Option<(String, String)> {
    let project = Project::read(std::str::from_utf8(pyproject).ok()?).ok()?;
    Some((project.name, project.version))
}

/// What a wheel's metadata needs of `pyproject.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Project {
    name: String,
    version: String,
    description: Option<String>,
    license: Option<String>,
    requires_python: Option<String>,
    dependencies: Vec<String>,
    urls: Vec<(String, String)>,
    scripts: Vec<(String, String)>,
}

impl Project {
    /// The keys it needs, read as TOML: `[project]`'s strings and its
    /// `dependencies` (an array of strings, over one line or several),
    /// `[project.urls]` and `[project.scripts]`. What else the file says is
    /// passed over.
    fn read(text: &str) -> Result<Self, String> {
        let mut project = Self::default();
        let mut table = String::new();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                table = line
                    .trim_start_matches('[')
                    .split(']')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().trim_matches('"');
            let mut value = value.trim().to_owned();
            match (table.as_str(), key) {
                ("project", "name") => project.name = string(&value)?,
                ("project", "version") => project.version = string(&value)?,
                ("project", "description") => project.description = Some(string(&value)?),
                ("project", "license") => project.license = Some(string(&value)?),
                ("project", "requires-python") => {
                    project.requires_python = Some(string(&value)?);
                }
                ("project", "dependencies") => loop {
                    if let Some(items) = array(&value)? {
                        project.dependencies = items;
                        break;
                    }
                    let more = lines.next().ok_or("an unclosed dependencies array")?;
                    value.push('\n');
                    value.push_str(more);
                },
                ("project.urls", label) => project.urls.push((label.to_owned(), string(&value)?)),
                ("project.scripts", script) => {
                    project.scripts.push((script.to_owned(), string(&value)?));
                }
                _ => {}
            }
        }
        if project.name.is_empty() || project.version.is_empty() {
            return Err("pyproject.toml names no project or no version".into());
        }
        Ok(project)
    }
}

/// A value that is one string, a comment after it allowed.
fn string(value: &str) -> Result<String, String> {
    let (text, rest) = take_string(value.trim_start())?;
    let rest = rest.trim_start();
    if rest.is_empty() || rest.starts_with('#') {
        Ok(text)
    } else {
        Err(format!("more after a string: {value}"))
    }
}

/// The TOML string `text` starts with, basic (`"…"`, with its common
/// escapes) or literal (`'…'`), and what follows it.
fn take_string(text: &str) -> Result<(String, &str), String> {
    let mut chars = text.char_indices();
    let quote = match chars.next() {
        Some((_, quote @ ('"' | '\''))) => quote,
        _ => return Err(format!("not a string: {text}")),
    };
    let mut out = String::new();
    while let Some((at, c)) = chars.next() {
        match c {
            c if c == quote => return Ok((out, &text[at + 1..])),
            '\\' if quote == '"' => match chars.next() {
                Some((_, 'n')) => out.push('\n'),
                Some((_, 't')) => out.push('\t'),
                Some((_, '"')) => out.push('"'),
                Some((_, '\\')) => out.push('\\'),
                _ => return Err(format!("an escape this reader doesn't take: {text}")),
            },
            '\n' => break,
            c => out.push(c),
        }
    }
    Err(format!("an unclosed string: {text}"))
}

/// The strings of a one-level array, with comments and over lines; `None`
/// while its `]` hasn't come.
fn array(text: &str) -> Result<Option<Vec<String>>, String> {
    let mut rest = text
        .trim_start()
        .strip_prefix('[')
        .ok_or_else(|| format!("not an array: {text}"))?;
    let mut items = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if rest.starts_with('#') {
            rest = rest.split_once('\n').map_or("", |(_, after)| after);
            continue;
        }
        if rest.is_empty() {
            return Ok(None);
        }
        if rest.starts_with(']') {
            return Ok(Some(items));
        }
        let (item, after) = take_string(rest)?;
        items.push(item);
        rest = after;
    }
}

/// The version websockets' `version.py` says it is released as:
/// `tag = version = commit = "15.0.1"`.
fn websockets_version(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (names, value) = line.rsplit_once('=')?;
        if !names.split('=').any(|name| name.trim() == "version") {
            return None;
        }
        string(value).ok()
    })
}

/// A project's name as an index puts it (PEP 503): lower case, each run of
/// `-`, `_` and `.` one `-`.
fn canonical(name: &str) -> String {
    let mut out = String::new();
    for part in name.split(['-', '_', '.']).filter(|part| !part.is_empty()) {
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&part.to_ascii_lowercase());
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// A file name as `RECORD`, a CSV file, takes it.
fn csv(name: &str) -> Cow<'_, str> {
    if name.contains([',', '"', '\n']) {
        Cow::Owned(format!("\"{}\"", name.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(name)
    }
}

/// A wheel of `files` (by their paths at its root) and its dist-info:
/// `METADATA`, `WHEEL`, the `extra` files, and `RECORD` last.
fn wheel(
    name: &str,
    version: &str,
    files: &[(&str, &[u8])],
    metadata: &str,
    extra: Vec<(&str, Vec<u8>)>,
    requires_python: Option<String>,
) -> Wheel {
    // A wheel's file and dist-info name the project with `_` for each run
    // of `-`, `_` and `.`.
    let stem = format!("{}-{version}", canonical(name).replace('-', "_"));
    let dist_info = format!("{stem}.dist-info");
    let mut entries: Vec<(String, Cow<'_, [u8]>)> = files
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), Cow::Borrowed(*bytes)))
        .collect();
    entries.push((
        format!("{dist_info}/METADATA"),
        Cow::Owned(metadata.as_bytes().to_vec()),
    ));
    entries.push((format!("{dist_info}/WHEEL"), Cow::Borrowed(WHEEL)));
    for (file, bytes) in extra {
        entries.push((format!("{dist_info}/{file}"), Cow::Owned(bytes)));
    }
    let mut record = String::new();
    for (file, bytes) in &entries {
        let digest = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(bytes));
        let _ = writeln!(record, "{},sha256={digest},{}", csv(file), bytes.len());
    }
    let _ = writeln!(record, "{},,", csv(&format!("{dist_info}/RECORD")));
    entries.push((
        format!("{dist_info}/RECORD"),
        Cow::Owned(record.into_bytes()),
    ));
    let bytes = zip(&entries);
    Wheel {
        project: canonical(name),
        file: format!("{stem}-py3-none-any.whl"),
        sha256: hex(&Sha256::digest(&bytes)),
        bytes,
        requires_python,
    }
}

/// CRC-32 (IEEE 802.3, reflected), as zip checks each entry by.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
        crc
    })
}

/// A zip of `entries`, each stored as it is (not compressed), its name in
/// UTF-8, its time 1980-01-01 00:00 so the same files make the same bytes,
/// and its mode a plain file's 0644. The library is far under zip's 4 GiB
/// and 65,535 entries.
fn zip(entries: &[(String, Cow<'_, [u8]>)]) -> Vec<u8> {
    /// 1 January 1980 in MS-DOS's date: day 1, month 1, year 1980 + 0.
    const DATE: u16 = (1 << 5) | 1;
    const NEEDS: u16 = 20;
    const UTF8_NAMES: u16 = 1 << 11;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, bytes) in entries {
        let offset = out.len() as u32;
        let crc = crc32(bytes);
        let size = bytes.len() as u32;
        let name = name.as_bytes();
        let length = name.len() as u16;
        // The local header, then the bytes.
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        for half in [NEEDS, UTF8_NAMES, 0, 0, DATE] {
            out.extend_from_slice(&half.to_le_bytes());
        }
        for word in [crc, size, size] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(bytes);
        // Its entry in the central directory: made on Unix, by zip 2.0.
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        for half in [(3 << 8) | NEEDS, NEEDS, UTF8_NAMES, 0, 0, DATE] {
            central.extend_from_slice(&half.to_le_bytes());
        }
        for word in [crc, size, size] {
            central.extend_from_slice(&word.to_le_bytes());
        }
        // Name, extra field, comment, disk, internal attributes.
        for half in [length, 0, 0, 0, 0] {
            central.extend_from_slice(&half.to_le_bytes());
        }
        central.extend_from_slice(&(0o100_644u32 << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }
    let count = entries.len() as u16;
    let at = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    for half in [0, 0, count, count] {
        out.extend_from_slice(&half.to_le_bytes());
    }
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A page of `body` (HTML), titled.
fn page(title: &str, body: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{title}</title></head>\n\
         <body>\n<h1>{title}</h1>\n{body}</body></html>\n"
    )
    .into_bytes()
}

/// A wheel's link: its absolute path with its sha256, and the Pythons it
/// takes.
fn link(wheel: &Wheel) -> String {
    let requires = wheel
        .requires_python
        .as_deref()
        .map(|requires| format!(" data-requires-python=\"{}\"", escape(requires)))
        .unwrap_or_default();
    format!(
        "<a href=\"/pip/{file}#sha256={sha256}\"{requires}>{file}</a><br>\n",
        file = wheel.file,
        sha256 = wheel.sha256,
    )
}

/// The line that installs the library from this lamp, its name as the
/// request's `Host` gave it.
pub fn install_line(host: Option<&str>, project: &str) -> String {
    let host = host.unwrap_or("<lamp>:8765");
    // `--trusted-host` takes the name without the port.
    let name = match host.rsplit_once(':') {
        Some((name, port))
            if !port.is_empty()
                && port.bytes().all(|byte| byte.is_ascii_digit())
                && (!name.contains(':') || name.ends_with(']')) =>
        {
            name
        }
        _ => host,
    };
    format!(
        "pip install --no-index --find-links http://{host}/pip/ --trusted-host {name} --upgrade {project}"
    )
}

/// A response: status, content type and body.
pub type Answer<'a> = (&'static str, &'static str, Cow<'a, [u8]>);

/// The answer to a GET of `path` when it is under `/pip`, the wheels asked
/// for only then; `None` for any other path.
pub fn serve<'a>(
    path: &str,
    host: Option<&str>,
    wheels: impl FnOnce() -> &'a [Wheel],
) -> Option<Answer<'a>> {
    let rest = path.strip_prefix("/pip")?;
    if !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }
    let rest = rest.trim_start_matches('/');
    let wheels = wheels();
    let not_found = || ("404 Not Found", TEXT, Cow::Borrowed(&b"not found\n"[..]));
    let Some(first) = wheels.first() else {
        return Some(("404 Not Found", TEXT, Cow::Borrowed(NO_LIBRARY)));
    };
    if rest.is_empty() {
        let body = format!(
            "<p>Install the lamp's Python library from this lamp:</p>\n<pre>{}</pre>\n{}",
            escape(&install_line(host, &first.project)),
            wheels.iter().map(link).collect::<String>()
        );
        return Some((
            "200 OK",
            HTML,
            Cow::Owned(page("The lamp's Python library", &body)),
        ));
    }
    if let Some(project) = rest.strip_prefix("simple") {
        let project = canonical(project.trim_matches('/'));
        if project.is_empty() {
            let mut projects: Vec<&str> =
                wheels.iter().map(|wheel| wheel.project.as_str()).collect();
            projects.dedup();
            let body: String = projects
                .iter()
                .map(|project| format!("<a href=\"/pip/simple/{project}/\">{project}</a><br>\n"))
                .collect();
            return Some(("200 OK", HTML, Cow::Owned(page("Simple index", &body))));
        }
        let body: String = wheels
            .iter()
            .filter(|wheel| wheel.project == project)
            .map(link)
            .collect();
        if body.is_empty() {
            return Some(not_found());
        }
        return Some((
            "200 OK",
            HTML,
            Cow::Owned(page(&format!("Links for {project}"), &body)),
        ));
    }
    Some(
        wheels
            .iter()
            .find(|wheel| wheel.file == rest)
            .map_or_else(not_found, |wheel| {
                (
                    "200 OK",
                    "application/zip",
                    Cow::Borrowed(wheel.bytes.as_slice()),
                )
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `dev/python/pyproject.toml` is, its comments too.
    const PYPROJECT: &str = r#"[build-system]
requires = ["setuptools>=77"]
build-backend = "setuptools.build_meta"

[project]
name = "lamp"
version = "0.1.0"
description = "Develop for your lamp from your laptop, like ROS: list, listen, publish and call over the lamp's bridge (Foxglove WebSocket protocol v1, JSON)"
requires-python = ">=3.10"
license = "Apache-2.0"
# One runtime dependency.
dependencies = ["websockets>=15,<17"]

[project.optional-dependencies]
test = ["pytest>=8"]

# The command, short like ls and cd; lampctl is the same by a longer name.
[project.scripts]
lm = "lamp.cli:main"
lampctl = "lamp.cli:main"

[project.urls]
Source = "https://github.com/autonomous-ai/lampOS/tree/lamp-voice/lampOS/dev/python"

[tool.setuptools.packages.find]
where = ["src"]
"#;

    fn library(files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
        files
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
            .collect()
    }

    #[test]
    fn pyproject_is_read_as_toml_says() {
        let project = Project::read(PYPROJECT).unwrap();
        assert_eq!(project.name, "lamp");
        assert_eq!(project.version, "0.1.0");
        assert!(
            project
                .description
                .as_deref()
                .unwrap()
                .starts_with("Develop for your lamp")
        );
        assert_eq!(project.license.as_deref(), Some("Apache-2.0"));
        assert_eq!(project.requires_python.as_deref(), Some(">=3.10"));
        assert_eq!(project.dependencies, ["websockets>=15,<17"]);
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            project.scripts,
            [
                pair("lm", "lamp.cli:main"),
                pair("lampctl", "lamp.cli:main")
            ]
        );
        assert_eq!(project.urls.len(), 1);
        // Arrays over lines with comments, literal strings and escapes.
        let other = Project::read(
            "[project]\nname = 'Lamp.Kit' # a comment\nversion = \"1.2\"\n\
             description = \"say \\\"hi\\\"\"\ndependencies = [\n  # why\n  \"a>=1\",\n  'b<2', # b\n]\n",
        )
        .unwrap();
        assert_eq!(other.name, "Lamp.Kit");
        assert_eq!(other.description.as_deref(), Some("say \"hi\""));
        assert_eq!(other.dependencies, ["a>=1", "b<2"]);
        assert!(
            Project::read("[project]\nname = \"x\"\n").is_err(),
            "no version"
        );
        assert!(Project::read("[project]\nname = \"x\nversion = \"1\"\n").is_err());
        assert!(
            Project::read("[project]\nname = \"x\"\nversion = \"1\"\ndependencies = [\"a\"\n")
                .is_err()
        );
        assert_eq!(
            websockets_version("released = True\n\ntag = version = commit = \"15.0.1\"\n")
                .as_deref(),
            Some("15.0.1")
        );
        assert_eq!(canonical("Lamp.Kit__x"), "lamp-kit-x");
    }

    #[test]
    fn crc32_is_zips() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// Each entry of a zip made here, read by its central directory as an
    /// unzipper does: its name and bytes, its CRC and sizes checked.
    fn unzip(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        let half = |at: usize| usize::from(u16::from_le_bytes([zip[at], zip[at + 1]]));
        let word = |at: usize| u32::from_le_bytes(zip[at..at + 4].try_into().unwrap());
        let end = zip.len() - 22;
        assert_eq!(word(end), 0x0605_4b50, "the end of the central directory");
        let (count, size, mut at) = (
            half(end + 10),
            word(end + 12) as usize,
            word(end + 16) as usize,
        );
        assert_eq!(at + size, end, "the central directory runs to its end");
        let mut out = Vec::new();
        for _ in 0..count {
            assert_eq!(word(at), 0x0201_4b50);
            let (crc, stored, length) = (word(at + 16), word(at + 20) as usize, half(at + 28));
            assert_eq!(stored, word(at + 24) as usize, "stored: as long as it is");
            assert_eq!(half(at + 10), 0, "stored, not compressed");
            let name = String::from_utf8(zip[at + 46..at + 46 + length].to_vec()).unwrap();
            let local = word(at + 42) as usize;
            assert_eq!(word(local), 0x0403_4b50);
            assert_eq!(&zip[local + 30..local + 30 + length], name.as_bytes());
            let start = local + 30 + length + half(local + 28);
            let bytes = zip[start..start + stored].to_vec();
            assert_eq!(crc32(&bytes), crc, "{name}");
            out.push((name, bytes));
            at += 46 + length + half(at + 30) + half(at + 32);
        }
        out
    }

    #[test]
    fn the_wheels_hold_their_files_metadata_scripts_and_record() {
        let library = library(&[
            ("lamp/__init__.py", b"from .client import Lamp\n"),
            ("lamp/cli.py", b"def main():\n    pass\n"),
            ("websockets/LICENSE", b"BSD 3-Clause"),
            ("websockets/__init__.py", b""),
            (
                "websockets/version.py",
                b"tag = version = commit = \"15.0.1\"\n",
            ),
        ]);
        let made = made(&library, Some(PYPROJECT.as_bytes()));
        assert_eq!(made.len(), 2);
        let lamp = &made[0];
        assert_eq!(lamp.file, "lamp-0.1.0-py3-none-any.whl");
        assert_eq!(lamp.sha256, hex(&Sha256::digest(&lamp.bytes)));
        let inside = unzip(&lamp.bytes);
        let names: Vec<&str> = inside.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "lamp/__init__.py",
                "lamp/cli.py",
                "lamp-0.1.0.dist-info/METADATA",
                "lamp-0.1.0.dist-info/WHEEL",
                "lamp-0.1.0.dist-info/entry_points.txt",
                "lamp-0.1.0.dist-info/RECORD",
            ]
        );
        assert_eq!(inside[0].1, b"from .client import Lamp\n");
        let text = |name: &str| {
            String::from_utf8(inside.iter().find(|(n, _)| n == name).unwrap().1.clone()).unwrap()
        };
        let metadata = text("lamp-0.1.0.dist-info/METADATA");
        for line in [
            "Metadata-Version: 2.1\nName: lamp\nVersion: 0.1.0\n",
            "\nRequires-Python: >=3.10\n",
            "\nRequires-Dist: websockets>=15,<17\n",
            "\nLicense: Apache-2.0\n",
            "\nProject-URL: Source, https://",
        ] {
            assert!(metadata.contains(line), "{line:?} in {metadata}");
        }
        assert_eq!(
            text("lamp-0.1.0.dist-info/entry_points.txt"),
            "[console_scripts]\nlm = lamp.cli:main\nlampctl = lamp.cli:main\n"
        );
        let record = text("lamp-0.1.0.dist-info/RECORD");
        for (name, bytes) in &inside[..5] {
            let digest =
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(bytes));
            assert!(
                record.contains(&format!("{name},sha256={digest},{}\n", bytes.len())),
                "{name} in {record}"
            );
        }
        assert!(
            record.ends_with("\nlamp-0.1.0.dist-info/RECORD,,\n"),
            "{record}"
        );
        let websockets = &made[1];
        assert_eq!(websockets.file, "websockets-15.0.1-py3-none-any.whl");
        let inside = unzip(&websockets.bytes);
        assert!(inside.iter().any(
            |(name, bytes)| name == "websockets-15.0.1.dist-info/LICENSE"
                && bytes == b"BSD 3-Clause"
        ));
        assert!(
            inside
                .iter()
                .any(|(name, _)| name == "websockets/version.py")
        );
        // The same files make the same bytes.
        assert_eq!(
            super::made(&library, Some(PYPROJECT.as_bytes()))[0].sha256,
            lamp.sha256
        );
        // None without the library; none, said, without its pyproject.
        assert!(super::made(&[], None).is_empty());
        assert!(super::made(&library, None).is_empty());
    }

    #[test]
    fn the_pages_link_the_wheels_for_find_links_and_pep_503() {
        let library = library(&[
            ("lamp/__init__.py", b""),
            (
                "websockets/version.py",
                b"tag = version = commit = \"15.0.1\"\n",
            ),
        ]);
        let made = made(&library, Some(PYPROJECT.as_bytes()));
        let get = |path: &str| {
            let (status, kind, body) = serve(path, Some("lamp-0000.local:8765"), || &made).unwrap();
            (status, kind, String::from_utf8_lossy(&body).into_owned())
        };
        let (status, kind, body) = get("/pip/");
        assert_eq!((status, kind), ("200 OK", HTML));
        assert!(
            body.contains(&format!(
                "<a href=\"/pip/lamp-0.1.0-py3-none-any.whl#sha256={}\" data-requires-python=\"&gt;=3.10\">",
                made[0].sha256
            )),
            "{body}"
        );
        assert!(
            body.contains("\"/pip/websockets-15.0.1-py3-none-any.whl#sha256="),
            "{body}"
        );
        assert!(
            body.contains("pip install --no-index --find-links http://lamp-0000.local:8765/pip/ --trusted-host lamp-0000.local --upgrade lamp"),
            "{body}"
        );
        assert_eq!(get("/pip").2, body, "with or without the slash");
        let (_, _, simple) = get("/pip/simple/");
        assert!(
            simple.contains("<a href=\"/pip/simple/lamp/\">lamp</a>"),
            "{simple}"
        );
        assert!(
            simple.contains("<a href=\"/pip/simple/websockets/\">websockets</a>"),
            "{simple}"
        );
        let (_, _, lamp) = get("/pip/simple/lamp/");
        assert!(
            lamp.contains("href=\"/pip/lamp-0.1.0-py3-none-any.whl#sha256="),
            "{lamp}"
        );
        assert!(!lamp.contains("websockets-"), "{lamp}");
        assert_eq!(
            get("/pip/simple/Lamp").2,
            lamp,
            "names as an index puts them"
        );
        assert_eq!(get("/pip/simple/nothing/").0, "404 Not Found");
        let (status, kind, wheel) =
            serve("/pip/lamp-0.1.0-py3-none-any.whl", None, || &made).unwrap();
        assert_eq!((status, kind), ("200 OK", "application/zip"));
        assert_eq!(&*wheel, made[0].bytes.as_slice());
        assert_eq!(get("/pip/nope.whl").0, "404 Not Found");
        // Other paths are not pip's, and never make the wheels.
        assert!(serve("/pipe", None, || unreachable!()).is_none());
        assert!(serve("/", None, || unreachable!()).is_none());
        let (status, _, body) = serve("/pip/", None, || &[]).unwrap();
        assert_eq!(
            (status, &*body),
            ("404 Not Found", NO_LIBRARY),
            "no library, nothing to serve"
        );
    }

    #[test]
    fn the_install_line_names_the_lamp_as_it_was_asked() {
        assert_eq!(
            install_line(Some("lamp-4ace.local:8765"), "lamp"),
            "pip install --no-index --find-links http://lamp-4ace.local:8765/pip/ --trusted-host lamp-4ace.local --upgrade lamp"
        );
        assert!(
            install_line(Some("192.168.1.20"), "lamp").contains("--trusted-host 192.168.1.20 ")
        );
        assert!(install_line(Some("[fe80::1]:8765"), "lamp").contains("--trusted-host [fe80::1] "));
        assert!(
            install_line(None, "lamp").contains("http://<lamp>:8765/pip/ --trusted-host <lamp> ")
        );
    }
}
