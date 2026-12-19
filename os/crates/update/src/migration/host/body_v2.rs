//! Lamp body v2 as the hardware kit put it on a 21233 lamp (its
//! `tools/body-v2/install.sh`, from 16 Dec 2026): one drop-in on lamp-body,
//! [`DROP_IN`], that runs the kit's own v2 lamp-body ([`LAMP_BODY`]) on the
//! low stand in [`STAND`]: `lamp.env`'s poses line with the stand taken from
//! this lamp's rest. The kit never changes `lamp.env`.
//!
//! The switch sets every drop-in on lamp-body aside as found (settings.rs),
//! this one included. The rename then recognises exactly the kit
//! ([`recognise`]): the drop-in byte for byte as the kit writes it for this
//! lamp's name and its installed lamp-body start line, the stand file as the
//! kit derives it from this lamp's `lamp.env`, and the kit's binary by
//! digest. Only then does the renamed Body get the same stand in the lamp's
//! own `lamp.env` with `--body v2` ([`Carried::converted`]), the form a v2
//! lamp has on this product (body.md, "The low stand"). A return puts both
//! back byte for byte. Anything else at the drop-in's path is set aside the
//! same way but not carried: that lamp's Body runs the poses its `lamp.env`
//! has.
use super::helpers::{path, read};
use crate::{manifest, regular_file};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The kit's drop-in on 21233's lamp-body.
pub(super) const DROP_IN: &str = "/etc/systemd/system/lamp-body.service.d/zz-hw-body-v2.conf";
/// The kit's stand file and lamp-body, which a return needs again: left
/// where they are.
const STAND: &str = "/opt/hw-first/body-v2/stand.env";
const LAMP_BODY: &str = "/opt/hw-first/body-v2/lamp-body";
/// The kit's lamp-body, built from 21233 (0fc31b4f00) with lamp body v2:
/// the kit's `lamp-body.sha256`, which its `put.sh` checks before it sends.
const LAMP_BODY_SHA: &str = "204d3bc0d43896602d295d208ee9061fc94da92d9c3606ec716cc0d36920ce29";
// Tests stand in for the kit's binary, which never enters the repository.
#[cfg(test)]
pub(super) const TEST_LAMP_BODY: &[u8] = b"a stand-in for the kit's lamp-body\n";
#[cfg(test)]
const TEST_BODY: Option<&[u8]> = Some(TEST_LAMP_BODY);
#[cfg(not(test))]
const TEST_BODY: Option<&[u8]> = None;
/// 21233's lamp-body, whose last start line the kit's drop-in repeats.
const UNIT: &str = "/etc/systemd/system/lamp-body.service";
/// The lamp's own `lamp.env`, before the rename and after the store move.
const OLD_ENV: &str = "/etc/lampOS/body/lamp.env";
pub(super) const NEW_ENV: &str = "/etc/pai/body/lamp.env";
/// The kit's low stand from rest (its `LOWER_*`, the hardware lead's pose
/// of 14 Dec 2026), the same as `pai-body-measure --low-stand`'s.
const LOWER_PITCH: i64 = -994;
const LOWER_SHOULDER: i64 = 431;
const LOWER_ELBOW: i64 = 1;
/// The kit's drop-in as its `install.sh` writes it, with this lamp's
/// `{id}` and lamp-body's start `{args}`. A data file: the text is the kit's,
/// compared byte for byte, and nothing here reads the names in it.
const KIT_DROP_IN: &str = include_str!("body_v2_kit.conf");
/// Above the poses line in the converted `lamp.env`.
const NOTE: &str = "# lamp body v2: the low stand the hardware kit put on this lamp (tools/body-v2), carried at the rename.";
const MOST_LAMP_BODY: u64 = 64 * 1024 * 1024;

/// What the switch needs of a recognised kit, in the durable receipt.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Carried {
    /// The digest of the kit's drop-in, set aside at the switch.
    pub drop_in: String,
    /// The digest of the lamp's own `lamp.env`, kept beside at the switch.
    pub lamp_env: String,
    /// The lamp's `lamp.env` with the kit's stand and `--body v2`.
    pub converted: String,
}

fn text(root: &Path, name: &str, most: usize) -> Result<Option<String>, String> {
    read(root, &path(root, name, false)?, 0o644, most as u64)
        .map_err(|why| format!("{why} {name}"))?
        .map(|bytes| String::from_utf8(bytes).map_err(|_| format!("{} {name}", not_kit("text"))))
        .transpose()
}

fn not_kit(why: &str) -> String {
    format!("lamp body v2 drop-in is not the kit's: {why}")
}

/// The kit's drop-in for lamp `id` whose lamp-body starts with `args`.
fn drop_in(id: &str, args: &str) -> String {
    KIT_DROP_IN.replace("{id}", id).replace("{args}", args)
}

/// What `grep -oE -- '<flag> [0-9,]+'` finds first in `text`: the digits
/// and commas after the first `<flag> ` followed by at least one.
fn first_list<'a>(text: &'a str, flag: &str) -> Option<(usize, &'a str)> {
    let lead = format!("{flag} ");
    let mut from = 0;
    while let Some(at) = text[from..].find(&lead) {
        let start = from + at + lead.len();
        let len = text[start..]
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b',')
            .count();
        if len > 0 {
            return Some((from + at, &text[start..start + len]));
        }
        from = start;
    }
    None
}

/// Exactly `n` counts as bash reads them: decimal, no leading zero.
fn counts(list: &str, n: usize) -> Option<Vec<i64>> {
    let fields: Vec<&str> = list.split(',').collect();
    if fields.len() != n
        || fields
            .iter()
            .any(|f| f.is_empty() || f.len() > 5 || f.len() > 1 && f.starts_with('0'))
    {
        return None;
    }
    fields.iter().map(|f| f.parse().ok()).collect()
}

/// The kit's stand from `lamp.env`: pitch, roll and yaw from `--home`,
/// shoulder and elbow from `--folded-arm`, each with the kit's offset.
fn stand(lamp_env: &str) -> Option<String> {
    let home = counts(first_list(lamp_env, "--home")?.1, 3)?;
    let arm = counts(first_list(lamp_env, "--folded-arm")?.1, 2)?;
    let pose = [
        home[0] + LOWER_PITCH,
        home[1],
        home[2],
        arm[0] + LOWER_SHOULDER,
        arm[1] + LOWER_ELBOW,
    ];
    pose.iter()
        .all(|c| (0..=4095).contains(c))
        .then(|| pose.map(|c| c.to_string()).join(","))
}

/// `line` with its first stand replaced by `stand`, as the kit's `sed`.
fn with_stand(line: &str, stand: &str) -> Option<String> {
    let (at, old) = first_list(line, "--stand")?;
    let end = at + "--stand ".len() + old.len();
    Some(format!("{}--stand {stand}{}", &line[..at], &line[end..]))
}

/// The kit on the lamp under `root`, exactly as it puts it there, or none:
/// no file at [`DROP_IN`], or one that is not exactly the kit's. Never a
/// refusal: settings.rs sets whatever is there aside as found.
pub(super) fn recognise(root: &Path) -> Option<Carried> {
    recognise_why(root).ok().flatten()
}

/// [`recognise`], with why a file at [`DROP_IN`] is not the kit's.
fn recognise_why(root: &Path) -> Result<Option<Carried>, String> {
    let Some(found) = text(root, DROP_IN, manifest::MOST_SETTINGS_BYTES)? else {
        return Ok(None);
    };
    let host = regular_file::read(&root.join("etc/hostname"), 64)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    let id = host
        .trim()
        .strip_prefix("lamp-")
        .filter(|id| {
            id.len() == 4
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        .ok_or_else(|| not_kit("no lamp name"))?;
    let unit = text(root, UNIT, manifest::MOST_UNIT_BYTES as usize)?
        .ok_or_else(|| not_kit("no installed lamp-body"))?;
    // The kit's `grep '^ExecStart=/' | tail -1`, then `${start#* }`.
    let args = unit
        .lines()
        .rfind(|l| l.starts_with("ExecStart=/"))
        .and_then(|start| start.split_once(' '))
        .filter(|(command, rest)| command.ends_with("/lamp-body") && rest.contains("$BODY_POSES"))
        .map(|(_, rest)| rest)
        .ok_or_else(|| not_kit("lamp-body's start line is not 21233's"))?;
    if found != drop_in(id, args) {
        return Err(not_kit("its bytes"));
    }
    let lamp_env = text(root, OLD_ENV, manifest::MOST_SETTINGS_BYTES)?
        .ok_or_else(|| not_kit("no lamp.env"))?;
    let mut poses = lamp_env.lines().filter(|l| l.starts_with("BODY_POSES="));
    let (Some(line), None) = (poses.next(), poses.next()) else {
        return Err(not_kit("lamp.env has not one poses line"));
    };
    let low = stand(&lamp_env).ok_or_else(|| not_kit("no stand from lamp.env"))?;
    let kit_line = with_stand(line, &low).ok_or_else(|| not_kit("no --stand in lamp.env"))?;
    if text(root, STAND, manifest::MOST_SETTINGS_BYTES)?.as_deref()
        != Some(&format!("{kit_line}\n"))
    {
        return Err(not_kit("its stand file"));
    }
    let body = regular_file::read(&root.join(&LAMP_BODY[1..]), MOST_LAMP_BODY)
        .map_err(|_| not_kit("no lamp-body"))?;
    let sha = manifest::sha256_hex(&body);
    if sha != LAMP_BODY_SHA && TEST_BODY != Some(body.as_slice()) {
        return Err(not_kit("its lamp-body"));
    }
    let value = kit_line
        .strip_prefix("BODY_POSES=\"")
        .and_then(|v| v.strip_suffix('"'))
        .filter(|v| !v.contains(['"', '\\', '$', '`']) && !v.split(' ').any(|w| w == "--body"))
        .ok_or_else(|| not_kit("lamp.env's poses are not literal"))?;
    let mut converted = String::with_capacity(lamp_env.len() + NOTE.len() + 64);
    for piece in lamp_env.split_inclusive('\n') {
        if piece.trim_end_matches('\n') == line {
            converted.push_str(NOTE);
            converted.push('\n');
            converted.push_str(&format!("BODY_POSES=\"{value} --body v2\""));
            if piece.ends_with('\n') {
                converted.push('\n');
            }
        } else {
            converted.push_str(piece);
        }
    }
    Ok(Some(Carried {
        drop_in: manifest::sha256_hex(found.as_bytes()),
        lamp_env: manifest::sha256_hex(lamp_env.as_bytes()),
        converted,
    }))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::records;
    use std::{fs, os::unix::fs::PermissionsExt};

    /// lamp-9adf's kit files as it ran on 18 Dec 2026 (read-only, from the
    /// lamp): its drop-in, stand file and `lamp.env`.
    pub(in crate::migration) const DROP_IN_9ADF: &str =
        include_str!("../../../tests/fixtures/body-v2/zz-hw-body-v2.conf");
    pub(in crate::migration) const STAND_9ADF: &str =
        include_str!("../../../tests/fixtures/body-v2/stand.env");
    pub(in crate::migration) const LAMP_ENV_9ADF: &str =
        include_str!("../../../tests/fixtures/body-v2/lamp.env");

    /// The kit as lamp-9adf has it, on a 21233 fixture under `root`.
    pub(in crate::migration) fn put_kit(root: &Path) {
        let put = |name: &str, bytes: &[u8], mode: u32| {
            let file = root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::set_permissions(file.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
            records::write_whole(&file, bytes, mode).unwrap();
        };
        put("etc/hostname", b"lamp-9adf\n", 0o644);
        put(&DROP_IN[1..], DROP_IN_9ADF.as_bytes(), 0o644);
        put(&STAND[1..], STAND_9ADF.as_bytes(), 0o644);
        put(&LAMP_BODY[1..], TEST_LAMP_BODY, 0o755);
        put(&OLD_ENV[1..], LAMP_ENV_9ADF.as_bytes(), 0o644);
    }

    fn unit_root() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let units = root.join("etc/systemd/system");
        fs::create_dir_all(&units).unwrap();
        fs::write(
            units.join("lamp-body.service"),
            include_str!("../../../tests/fixtures/21233/product/lamp-body.service.fixture"),
        )
        .unwrap();
        fs::set_permissions(
            units.join("lamp-body.service"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        tmp
    }

    #[test]
    fn the_kits_files_on_lamp_9adf_are_recognised_and_given_main_s_form() {
        let tmp = unit_root();
        let root = tmp.path().canonicalize().unwrap();
        put_kit(&root);
        let kit = recognise(&root).unwrap();
        assert_eq!(kit.drop_in, manifest::sha256_hex(DROP_IN_9ADF.as_bytes()));
        assert_eq!(kit.lamp_env, manifest::sha256_hex(LAMP_ENV_9ADF.as_bytes()));
        // The kit's stand, this lamp's (rest 1989,1955,1988 and 2408,2043),
        // with --body v2: everything else in lamp.env as it was.
        let poses = "BODY_POSES=\"--home 1989,1955,1988 --folded-arm 2408,2043 --stand 995,1955,1988,2839,2044 --pitch-window 1740,2030 --torque on --gaze 755,555 --body v2\"";
        let expected = LAMP_ENV_9ADF.replace(
            LAMP_ENV_9ADF
                .lines()
                .find(|l| l.starts_with("BODY_POSES="))
                .unwrap(),
            &format!("{NOTE}\n{poses}"),
        );
        assert_eq!(kit.converted, expected);
        assert_eq!(STAND_9ADF.trim_end(), poses.replace(" --body v2", ""));
        // The kit's numbers are the measure's own (#11334).
        assert_eq!((LOWER_PITCH, LOWER_SHOULDER, LOWER_ELBOW), (-994, 431, 1));
        // The template is lamp-9adf's file with its name and start line.
        assert!(KIT_DROP_IN.contains(STAND) && KIT_DROP_IN.contains(LAMP_BODY));
        assert_eq!(DROP_IN_9ADF.matches("9adf").count(), 1);
    }

    #[test]
    fn anything_not_exactly_the_kits_is_not_carried() {
        type Change = Box<dyn Fn(&Path)>;
        let edit = |name: &'static str, from: &'static str, to: &'static str| {
            move |root: &Path| {
                let file = root.join(&name[1..]);
                let text = fs::read_to_string(&file).unwrap();
                assert!(text.contains(from), "{name}: {from}");
                fs::write(&file, text.replacen(from, to, 1)).unwrap();
            }
        };
        let cases: Vec<(&str, Change)> = vec![
            (
                "an edited drop-in",
                Box::new(edit(DROP_IN, "the lower stand", "the low stand")),
            ),
            (
                "another lamp's drop-in",
                Box::new(edit(DROP_IN, "install.sh 9adf off", "install.sh 3595 off")),
            ),
            (
                "a line added",
                Box::new(edit(DROP_IN, "[Service]\n", "[Service]\nNice=5\n")),
            ),
            (
                "an edited stand",
                Box::new(edit(STAND, "--stand 995,", "--stand 996,")),
            ),
            (
                "a lamp.env the stand is not from",
                Box::new(edit(OLD_ENV, "--folded-arm 2408,", "--folded-arm 2409,")),
            ),
            (
                "another lamp-body",
                Box::new(|root: &Path| fs::write(root.join(&LAMP_BODY[1..]), b"other\n").unwrap()),
            ),
            (
                "another lamp's name",
                Box::new(|root: &Path| {
                    fs::write(root.join("etc/hostname"), b"lamp-3595\n").unwrap()
                }),
            ),
            (
                "another start line",
                Box::new(edit(UNIT, "--speed 300 ", "--speed 301 ")),
            ),
        ];
        for (what, change) in cases {
            let tmp = unit_root();
            let root = tmp.path().canonicalize().unwrap();
            put_kit(&root);
            change(&root);
            // Not carried, never refused: the switch sets it aside as found.
            assert_eq!(recognise(&root), None, "{what}");
            let why = recognise_why(&root).expect_err(what);
            assert!(
                why.starts_with("lamp body v2 drop-in is not the kit's"),
                "{what}: {why}"
            );
        }
        // No drop-in: nothing to carry, and nothing else is read.
        let tmp = unit_root();
        let root = tmp.path().canonicalize().unwrap();
        assert_eq!(recognise_why(&root).unwrap(), None);
        assert_eq!(recognise(&root), None);
    }
}
