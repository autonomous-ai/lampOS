//! Translate only path fields, after data commit and before live return seals.
//! Both operations run with writers stopped. Never open the referenced files.
use super::copy;
use rustix::fs::{self, AtFlags, Mode, OFlags};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};

const BAD: &str = "cannot translate private settings";
const TEMP: &str = ".migration-setting.tmp";
const MAX: u64 = 16_384;
const ROOTS: &[(&str, &str)] = &[
    ("/etc/lampOS/", "/etc/pai/"),
    ("/var/lib/lampOS/", "/var/lib/pai/"),
    ("/var/lib/lampos-", "/var/lib/pai-"),
    ("/opt/lampOS/", "/opt/pai/"),
    ("/run/lampos-", "/run/pai-"),
];

// Borrow the original tokens so unrelated JSON (including request extras,
// formatting and numeric precision) survives a round trip byte for byte.
#[derive(Deserialize)]
struct Voice<'a> {
    #[serde(borrow)]
    credential_file: Option<&'a RawValue>,
    instruction_file: Option<&'a RawValue>,
    llm_credential_file: Option<&'a RawValue>,
    stt_credential_file: Option<&'a RawValue>,
    deepgram_credential_file: Option<&'a RawValue>,
    tts_credential_file: Option<&'a RawValue>,
    search_credential_file: Option<&'a RawValue>,
}

// Use TOML source spans. Names, descriptions, comments and other values
// can contain the same strings without being file references.
pub(super) fn profile(input: &str, forward: bool) -> io::Result<String> {
    #[derive(Deserialize)]
    struct Profile {
        expression: Option<Expression>,
        controls: Option<Controls>,
    }
    #[derive(Deserialize)]
    struct Expression {
        catalogue: Option<toml::Spanned<String>>,
    }
    #[derive(Deserialize)]
    struct Controls {
        pins: Option<toml::Spanned<String>>,
    }
    let profile: Profile = toml::from_str(input).map_err(|_| io::Error::other(BAD))?;
    let mut result = input.to_owned();
    let mut fields = [
        profile.expression.and_then(|e| e.catalogue),
        profile.controls.and_then(|c| c.pins),
    ];
    fields.sort_by_key(|f| std::cmp::Reverse(f.as_ref().map(|v| v.span().start)));
    for field in fields.into_iter().flatten() {
        let span = field.span();
        let path = field.get_ref();
        if let Some(new) = mapped(path, forward) {
            let raw = &input[span.clone()];
            let quote = &raw[..1];
            if raw != format!("{quote}{path}{quote}") {
                return Err(io::Error::other(BAD));
            }
            result.replace_range(span, &format!("{quote}{new}{quote}"));
        }
    }
    Ok(result)
}

fn mapped(path: &str, forward: bool) -> Option<String> {
    ROOTS.iter().find_map(|&(old, new)| {
        let (from, to) = if forward { (old, new) } else { (new, old) };
        path.strip_prefix(from).map(|tail| format!("{to}{tail}"))
    })
}

fn translate(input: &str, forward: bool) -> io::Result<String> {
    let v: Voice = serde_json::from_str(input)?;
    let mut edits = Vec::new();
    for token in [
        v.credential_file,
        v.instruction_file,
        v.llm_credential_file,
        v.stt_credential_file,
        v.deepgram_credential_file,
        v.tts_credential_file,
        v.search_credential_file,
    ]
    .into_iter()
    .flatten()
    {
        let path: String = serde_json::from_str(token.get())?;
        if let Some(new) = mapped(&path, forward) {
            let start = token.get().as_ptr() as usize - input.as_ptr() as usize;
            edits.push((
                start..start + token.get().len(),
                serde_json::to_string(&new)?,
            ));
        }
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut result = input.to_owned();
    for (range, text) in edits.into_iter().rev() {
        result.replace_range(range, &text);
    }
    if result.len() as u64 > MAX {
        return Err(io::Error::other(BAD));
    }
    Ok(result)
}

pub(super) fn check(root: &Path, records: &Path, forward: bool) -> Result<(), String> {
    if !std::fs::symlink_metadata(records.join(TEMP))
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return Err(BAD.into());
    }
    walk(root, None, forward, "etc/pai").map_err(|_| BAD.into())
}

pub(super) fn apply(root: &Path, records: &Path, forward: bool) -> Result<(), String> {
    walk(root, Some(records), forward, "etc/pai").map_err(|_| BAD.into())
}

pub(super) fn check_originals(root: &Path, records: &Path) -> Result<(), String> {
    if !super::job::absent(&records.join(TEMP)) {
        return Err(BAD.into());
    }
    walk(root, None, true, "etc/lampOS").map_err(|_| BAD.into())
}

fn walk(root: &Path, records: Option<&Path>, forward: bool, folder: &str) -> io::Result<()> {
    // The updater lock and Switch own this single private scratch name.
    // A cut can leave a short write, or either complete settings file.
    let scratch = records.map(File::open).transpose()?;
    if let Some(dir) = &scratch {
        match fs::unlinkat(dir, TEMP, AtFlags::empty()) {
            Ok(()) => dir.sync_all()?,
            Err(rustix::io::Errno::NOENT) => (),
            Err(e) => return Err(e.into()),
        }
    }
    for filename in ["voice/provider.json", "voice/second.json", "robot.toml"] {
        let robot = filename == "robot.toml";
        let limit = if robot { 64 * 1024 } else { MAX };
        let forbidden = if robot { 0o7022 } else { 0o7077 };
        let path = root.join(folder).join(filename);
        let (parent, name) = match copy::location(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        let flags = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let file = match fs::openat(&parent, name, flags | OFlags::RDONLY, Mode::empty()) {
            Err(rustix::io::Errno::NOENT) => continue,
            result => File::from(result?),
        };
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.nlink() != 1
            || meta.mode() & forbidden != 0
            || meta.uid() != rustix::process::geteuid().as_raw()
            || meta.len() > limit
        {
            return Err(io::Error::other(BAD));
        }
        let mut input = String::new();
        (&file).take(limit + 1).read_to_string(&mut input)?;
        if input.len() as u64 != meta.len() {
            return Err(io::Error::other(BAD));
        }
        let output = if robot {
            profile(&input, forward)?
        } else {
            translate(&input, forward)?
        };
        if output.len() as u64 > limit {
            return Err(io::Error::other(BAD));
        }
        let Some(dir) = &scratch else { continue };
        if output == input {
            continue;
        }
        let attrs = copy::attributes(&file)?;
        let mut out = File::from(fs::openat(
            dir,
            TEMP,
            flags | OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY,
            Mode::RUSR | Mode::WUSR,
        )?);
        out.write_all(output.as_bytes())?;
        copy::finish(&out, &meta, &attrs)?;
        if copy::attributes(&out)? != attrs {
            return Err(io::Error::other(BAD));
        }
        fs::renameat(dir, TEMP, &parent, name)?;
        parent.sync_all()?;
        dir.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
