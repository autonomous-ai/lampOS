//! Keep the pins' head delivery paired with the units installed at the switch.
//! Settings remain signed inputs; this local projection changes only the
//! compatibility bit, and the ordinary apply journal records the actual bytes.
use crate::{
    apply::{Act, Step},
    manifest::{self, Setting},
    unit,
};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

// Read-only prerequisite, deliberately unwired until the independent guard owns
// admission, writer exclusion and the immediately-before-write recheck.
pub(crate) mod capture;
pub(crate) mod plan_output;

pub(crate) const PINS: &str = "/etc/lampOS/controls/controls-pins.json";
const CONTROLS: &str = "lamp-controls.service";
const VOICE: &str = "lamp-voice.service";
const EXPRESSION: &str = "lamp-expression.service";
const BODY: &str = "lamp-body.service";
const BODY_ENV: &str = "/etc/lampOS/body/lamp.env";

pub(crate) const NEW_PINS: &str = "/etc/pai/controls/controls-pins.json";

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    controls: &'static str,
    voice: &'static str,
    expression: &'static str,
    body: &'static str,
    pins: &'static str,
    touch: &'static str,
    privacy: &'static str,
    bus: &'static str,
    default_bus: &'static str,
    calibration: [&'static str; 2],
    prefix: &'static str,
    media: &'static str,
}

const ORIGINAL: Layout = Layout {
    controls: CONTROLS,
    voice: VOICE,
    expression: EXPRESSION,
    body: BODY,
    pins: PINS,
    touch: "LAMP_HEAD_TOUCH",
    privacy: "LAMP_PRIVACY_CONTROLS",
    bus: "LAMP_BUS_ROOT",
    default_bus: "/run/lampos-bus",
    calibration: [BODY_ENV, "/var/lib/lampos-body/measured.env"],
    prefix: "lamp-.service.d",
    media: "etc/systemd/system/lampos-reachy-media.service",
};
const PRODUCT: Layout = Layout {
    controls: "pai-controls.service",
    voice: "pai-voice.service",
    expression: "pai-expression.service",
    body: "pai-body.service",
    pins: NEW_PINS,
    touch: "PAI_HEAD_TOUCH",
    privacy: "PAI_PRIVACY_CONTROLS",
    bus: "PAI_BUS_ROOT",
    default_bus: "/run/pai-bus",
    calibration: ["/etc/pai/body/lamp.env", "/var/lib/pai-body/measured.env"],
    prefix: "pai-.service.d",
    media: "etc/systemd/system/pai-reachy-media.service",
};

pub(crate) fn is_pins(path: &str) -> bool {
    matches!(path, PINS | NEW_PINS)
}

struct Live(Layout);

impl Live {
    fn select(units: &Path, carried: &BTreeMap<String, String>) -> Result<Self, String> {
        let new = carried.contains_key(PRODUCT.controls)
            || units
                .join(PRODUCT.controls)
                .try_exists()
                .map_err(|_| "cannot inspect Controls reader")?;
        if new && carried.contains_key(CONTROLS) {
            return Err("mixed Controls reader generations".into());
        }
        Ok(Self(if new { PRODUCT } else { ORIGINAL }))
    }
}

impl HeadInputs for Live {
    fn layout(&self) -> Layout {
        self.0
    }
    fn text(&mut self, path: &Path) -> Result<Option<String>, String> {
        OrdinaryInputs.text(path)
    }
    fn entries(&mut self, dir: &Path) -> Result<Option<ConfEntries>, String> {
        OrdinaryInputs.entries(dir)
    }
}

/// Read dependencies of the existing head-pair policy. A closed implementation
/// must distinguish a captured absence from an uncaptured key. This interface
/// supplies no authentication, exclusion, freshness or write authority.
pub(crate) trait HeadInputs {
    fn layout(&self) -> Layout {
        ORIGINAL
    }
    fn text(&mut self, path: &Path) -> Result<Option<String>, String>;
    fn entries(&mut self, directory: &Path) -> Result<Option<ConfEntries>, String>;
}

/// Owned and lazy: policy may reject an early file without consuming a later
/// directory error. Entries include ignored names so a collector can bound all
/// enumeration work before filtering. No iterator borrows its input provider.
pub(crate) type ConfEntries = Box<dyn Iterator<Item = Result<PathBuf, String>>>;

struct OrdinaryInputs;

impl HeadInputs for OrdinaryInputs {
    fn text(&mut self, path: &Path) -> Result<Option<String>, String> {
        read(path)
    }

    fn entries(&mut self, directory: &Path) -> Result<Option<ConfEntries>, String> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("head touch overrides cannot be read: {error}")),
        };
        Ok(Some(Box::new(entries.map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| error.to_string())
        }))))
    }
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let failed = |error: io::Error| format!("{}: {error}", path.display());
    let flags = rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOCTTY;
    let mut file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    // Inspect the descriptor we will read. A FIFO must not wait for a writer;
    // regular symlinks and systemd's actual null-device masks remain valid.
    let meta = file.metadata().map_err(failed)?;
    if !meta.is_file() {
        if is_null_device(&meta) {
            return Ok(Some(String::new()));
        }
        return Err(format!(
            "{}: head touch needs a regular file or /dev/null mask",
            path.display()
        ));
    }
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(failed)?;
    Ok(Some(text))
}

fn is_null_device(meta: &fs::Metadata) -> bool {
    meta.file_type().is_char_device()
        && fs::metadata("/dev/null")
            .is_ok_and(|null| null.file_type().is_char_device() && null.rdev() == meta.rdev())
}

fn service(text: &str) -> String {
    let mut inside = false;
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('[') {
                inside = line == "[Service]";
                return None;
            }
            if !inside || line.starts_with(['#', ';']) {
                return None;
            }
            Some(match line.split_once('=') {
                Some((key, value)) => format!("{}={}", key.trim(), value.trim()),
                None => line.to_owned(),
            })
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one lamp-body option the factory's acceleration drop-in changes
/// (#7946).
const ACCELERATION_FLAG: &str = "--servo-acceleration";

/// Whether `drop_in` is the factory's acceleration drop-in for `unit`, the
/// installed lamp-body unit (#7946): its `[Service]` holds exactly an
/// `ExecStart=` reset and one `ExecStart=` that is the unit's own last
/// command word for word, but for the number after `--servo-acceleration`.
/// Such a drop-in changes nothing head touch reads, so it is no mode
/// override; anything else in it, or any other difference, still is.
pub fn acceleration_only(drop_in: &str, unit: &str) -> bool {
    // Nothing but its `[Service]` section: a `[Unit]` line, or any other
    // section, is more than an acceleration (sim-2's P3 on #7950).
    if drop_in
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ';']))
        .any(|line| line.starts_with('[') && line != "[Service]")
    {
        return false;
    }
    let lines = service(drop_in);
    let lines: Vec<&str> = lines.lines().collect();
    let [reset, command] = lines.as_slice() else {
        return false;
    };
    let Some(command) = command.strip_prefix("ExecStart=") else {
        return false;
    };
    let unit = service(unit);
    let Some(own) = unit
        .lines()
        .filter_map(|line| line.strip_prefix("ExecStart="))
        .rfind(|command| !command.is_empty())
    else {
        return false;
    };
    let (ours, theirs): (Vec<&str>, Vec<&str>) = (
        command.split_whitespace().collect(),
        own.split_whitespace().collect(),
    );
    if *reset != "ExecStart=" || ours.len() != theirs.len() {
        return false;
    }
    let mut differs = 0;
    for (index, (word, own_word)) in ours.iter().zip(&theirs).enumerate() {
        if word == own_word {
            continue;
        }
        let after_flag = index > 0
            && ours[index - 1] == ACCELERATION_FLAG
            && theirs[index - 1] == ACCELERATION_FLAG;
        if !after_flag || !word.parse::<u8>().is_ok_and(|value| value > 0) {
            return false;
        }
        differs += 1;
    }
    differs <= 1
}

/// The two words the HAT v2 kit's drop-in adds to lamp-controls' command
/// (#9865): its privacy slide read from the kit's `lamp-dev-privacy`.
const DEV_PRIVACY_FROM: [&str; 2] = ["--privacy-from", "/run/lamp-dev/privacy"];

/// The kit's drop-in's `[Unit]`: lamp-controls after `lamp-dev-privacy`.
const DEV_PRIVACY_UNIT: [&str; 2] = [
    "After=lamp-dev-privacy.service",
    "Wants=lamp-dev-privacy.service",
];

/// The kit's drop-in's copies before each start: its v2 controls files.
const DEV_PRIVACY_COPIES: [&str; 2] = [
    "ExecStartPre=+/bin/cp /etc/lampOS/controls/controls-hatv2.json /etc/lampOS/controls/controls.json",
    "ExecStartPre=+/bin/cp /etc/lampOS/controls/controls-pins-hatv2.json /etc/lampOS/controls/controls-pins.json",
];

/// One section's settings, as [`service`] reads `[Service]`, blank lines
/// left out.
fn section_lines(text: &str, name: &str) -> Vec<String> {
    let mut inside = false;
    text.lines()
        .map(str::trim)
        .filter_map(|line| {
            if line.starts_with('[') {
                inside = line == name;
                return None;
            }
            if !inside || line.is_empty() || line.starts_with(['#', ';']) {
                return None;
            }
            Some(match line.split_once('=') {
                Some((key, value)) => format!("{}={}", key.trim(), value.trim()),
                None => line.to_owned(),
            })
        })
        .collect()
}

/// Whether `drop_in` is the HAT v2 factory kit's privacy drop-in for
/// `unit`, a lamp-controls unit (#9865). The kit's `hatv2-setup.sh` wrote
/// it as `zz-hatv2-dev.conf` on every v2 lamp it set up on a build before
/// lamp-controls took v2's privacy section (#9964): the slide is read
/// backwards there, so lamp-controls reads the kit's `lamp-dev-privacy`
/// instead. It holds exactly a `[Unit]` of `Wants=` and `After=`
/// `lamp-dev-privacy.service`, and a `[Service]` of the kit's two copies of
/// its v2 controls files, an `ExecStart=` reset and one `ExecStart=` that is
/// the unit's own last command word for word with `--privacy-from
/// /run/lamp-dev/privacy` after it. The privacy of the lamp it is on rests
/// on it, so it is admitted and kept, never moved aside; anything else in
/// it, or any other difference, is still a mode override.
pub fn hatv2_dev_privacy(drop_in: &str, unit: &str) -> bool {
    if drop_in
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ';']))
        .enumerate()
        .any(|(index, line)| {
            // Before any section, or a third kind of section.
            (index == 0 && !line.starts_with('['))
                || (line.starts_with('[') && line != "[Unit]" && line != "[Service]")
        })
    {
        return false;
    }
    let mut own_unit = section_lines(drop_in, "[Unit]");
    own_unit.sort();
    if own_unit != DEV_PRIVACY_UNIT {
        return false;
    }
    let lines = section_lines(drop_in, "[Service]");
    let [first, second, reset, command] = lines.as_slice() else {
        return false;
    };
    if [first.as_str(), second.as_str()] != DEV_PRIVACY_COPIES || reset != "ExecStart=" {
        return false;
    }
    let Some(command) = command.strip_prefix("ExecStart=") else {
        return false;
    };
    let unit = service(unit);
    let Some(own) = unit
        .lines()
        .filter_map(|line| line.strip_prefix("ExecStart="))
        .rfind(|command| !command.is_empty())
    else {
        return false;
    };
    let (ours, theirs): (Vec<&str>, Vec<&str>) = (
        command.split_whitespace().collect(),
        own.split_whitespace().collect(),
    );
    ours.len() == theirs.len() + DEV_PRIVACY_FROM.len()
        && ours[..theirs.len()] == theirs[..]
        && ours[theirs.len()..] == DEV_PRIVACY_FROM
}

// The product uses literal Environment and ExecStart settings. Do not guess
// when a local override can change those: leave the installed lamp untouched.
// The exceptions, each only in its unit's own folder under /etc: lamp-body's
// factory acceleration drop-in ([`acceleration_only`], #7946), matched
// against the installed unit; and the HAT v2 kit's lamp-controls privacy
// drop-in ([`hatv2_dev_privacy`], #9865), matched against the installed unit
// and the build's, so that the command it keeps running is the build's own.
fn no_mode_overrides(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    name: &str,
    carried: &BTreeMap<String, String>,
) -> Result<(), String> {
    let layout = inputs.layout();
    // The installed unit, read only once a drop-in of it is found, so a lamp
    // without one reads exactly what it read before.
    let mut installed: Option<Option<String>> = None;
    for base in [
        "etc/systemd/system",
        "run/systemd/system",
        "usr/local/lib/systemd/system",
        "usr/lib/systemd/system",
        "lib/systemd/system",
    ] {
        let mut folders = vec![
            "service.d".to_owned(),
            layout.prefix.to_owned(),
            format!("{name}.d"),
        ];
        // systemd loads alias drop-ins too. Check even before the graph
        // installs its aliases. Legacy captures still read only old names.
        if let Some(part) = name.strip_prefix("pai-") {
            folders.extend([ORIGINAL.prefix.to_owned(), format!("lamp-{part}.d")]);
        }
        for folder in folders {
            let entries = match inputs.entries(&root.join(base).join(&folder))? {
                Some(entries) => entries,
                None => continue,
            };
            for entry in entries {
                let path = entry?;
                if path.extension().is_none_or(|ext| ext != "conf") {
                    continue;
                }
                let text = inputs.text(&path)?.unwrap_or_default();
                // The no-slide route still needs fresh controls/state and a
                // persistent mute. Never accept a generic privacy override.
                if name == layout.voice
                    && base == "etc/systemd/system"
                    && folder == format!("{name}.d")
                    && path.file_name() == Some("reachy-privacy.conf".as_ref())
                    && text == include_str!("../../../deploy/robots/reachy-mini/privacy.conf")
                    && inputs.text(&root.join(layout.media))?.is_some()
                {
                    continue;
                }
                // Only where the round moves it aside from (sim-2's P2 on
                // #7950): lamp-body's own folder under /etc.
                if name == layout.body
                    && base == "etc/systemd/system"
                    && folder == format!("{name}.d")
                {
                    // Reachy has no head pads. Only this exact product override,
                    // gated on the media unit, body marker and absent controls,
                    // can substitute its Python body for the serial driver.
                    if path.file_name() == Some("reachy.conf".as_ref())
                        && text == include_str!("../../../deploy/robots/reachy-mini/body.conf")
                        && inputs.text(&root.join(layout.media))?.is_some()
                    {
                        continue;
                    }
                    if installed.is_none() {
                        installed = Some(inputs.text(&root.join("etc/systemd/system").join(name))?);
                    }
                    if installed
                        .as_ref()
                        .and_then(Option::as_deref)
                        .is_some_and(|unit| acceleration_only(&text, unit))
                    {
                        continue;
                    }
                }
                // Only where the kit wrote it: lamp-controls' own folder
                // under /etc. The build's unit, when this switch carries
                // one, must still be the command the drop-in runs.
                if name == layout.controls
                    && base == "etc/systemd/system"
                    && folder == format!("{name}.d")
                {
                    if installed.is_none() {
                        installed = Some(inputs.text(&root.join("etc/systemd/system").join(name))?);
                    }
                    if installed
                        .as_ref()
                        .and_then(Option::as_deref)
                        .is_some_and(|unit| hatv2_dev_privacy(&text, unit))
                        && carried
                            .get(name)
                            .is_none_or(|build| hatv2_dev_privacy(&text, build))
                    {
                        continue;
                    }
                }
                if service(&text).lines().any(|line| {
                    line.ends_with('\\')
                        || line.starts_with("ExecStart=")
                        || line.starts_with(HEAD_READER)
                        || line == "Environment="
                        || line.starts_with("EnvironmentFile=")
                        || line.starts_with("PassEnvironment=")
                        || line.starts_with("UnsetEnvironment=")
                        || (line.starts_with("Environment=")
                            && (line.contains(layout.touch)
                                || line.contains(layout.bus)
                                || line.contains(layout.privacy)
                                || line.contains('\\')))
                }) {
                    return Err(format!(
                        "head touch mode has a local override in {}; pair its units and pins before updating",
                        path.display()
                    ));
                }
            }
        }
    }
    Ok(())
}

fn flag(text: &str, flag: &str) -> bool {
    text.lines()
        .filter_map(|line| line.strip_prefix("ExecStart="))
        .next_back()
        .is_some_and(|line| {
            line.split_whitespace()
                .any(|word| word.trim_matches(['\'', '"']) == flag)
        })
}

fn reader(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    name: &str,
) -> Result<Option<String>, String> {
    let layout = inputs.layout();
    no_mode_overrides(inputs, root, name, carried)?;
    let text = match carried.get(name) {
        Some(text) => text.clone(),
        None => match inputs.text(&units.join(name))? {
            Some(text) => text,
            None => return Ok(None),
        },
    };
    let program = unit::program(&text)
        .map(|program| program.binary)
        .or_else(|| unit::linked(&text).map(|(_, binary)| binary));
    if program.as_deref() != name.strip_suffix(".service") {
        return Err(format!(
            "head touch reader {name} is not a recognized lamp unit"
        ));
    }
    let text = service(&text);
    if text.lines().any(|line| {
        line.ends_with('\\')
            || (line.starts_with("ExecStart=")
                && (line.contains(['\\', '\'', '"', '%'])
                    || line.replace("${INVOCATION_ID}", "").contains('$')))
            || (line.starts_with("Environment=")
                && (line.contains('\\') || !line.matches('"').count().is_multiple_of(2)))
            || (line.starts_with("Environment=")
                && [layout.touch, layout.bus, layout.privacy]
                    .iter()
                    .any(|key| line.contains(key))
                && line.contains(['\'', '\t', '%']))
            || line == "Environment="
            || line.starts_with("EnvironmentFile=")
            || line.starts_with("PassEnvironment=")
            || line.starts_with("UnsetEnvironment=")
    }) {
        return Err(format!(
            "head touch mode in {name} is not a literal unit setting"
        ));
    }
    Ok(Some(text))
}

fn argument<'a>(text: &'a str, flag: &str) -> Result<Option<&'a str>, String> {
    let mut values = text
        .lines()
        .filter_map(|line| line.strip_prefix("ExecStart="));
    let exec = values.next().unwrap_or_default();
    if values.next().is_some() {
        return Err("head touch cannot infer multiple ExecStart directives".into());
    }
    let mut words = exec.split_whitespace();
    let mut value = None;
    while let Some(word) = words.next() {
        if word == flag {
            let next = words
                .next()
                .filter(|next| !next.starts_with('-'))
                .ok_or_else(|| format!("head touch needs a value for {flag}"))?;
            if next.contains(['$', '%']) {
                return Err(format!("head touch needs a literal value for {flag}"));
            }
            if value.replace(next).is_some() {
                return Err(format!("head touch cannot infer repeated {flag}"));
            }
        }
    }
    Ok(value)
}

/// Resolve the configuration actually read by Controls. Unused product settings
/// are ordinary files, not evidence about this lamp's head delivery.
pub(crate) fn active_pins(
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    active_pins_with(&mut Live::select(units, carried)?, root, units, carried)
}

fn active_pins_with(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let controls = inputs.layout().controls;
    let Some(text) = reader(inputs, root, units, carried, controls)? else {
        return Ok(None);
    };
    let Some(path) = argument(&text, "--pins")? else {
        return Ok(None);
    };
    if !Path::new(path).is_absolute() || Path::new(path).file_name().is_none() {
        return Err("head touch needs an absolute Controls pins filename".into());
    }
    Ok(Some(path.into()))
}

fn bus_root(
    layout: Layout,
    text: &str,
    flag: Option<&str>,
    empty_is_default: bool,
) -> Result<String, String> {
    let explicit = flag.map(|flag| argument(text, flag)).transpose()?.flatten();
    let environment = unit::environment(text, layout.bus);
    let root = explicit
        .or_else(|| {
            environment
                .as_deref()
                .filter(|root| !empty_is_default || !root.is_empty())
        })
        .unwrap_or(layout.default_bus);
    if !Path::new(root).is_absolute() {
        return Err("head touch needs an absolute bus root".into());
    }
    Ok(root.into())
}

// Body deliberately reads its factory calibration and expands the hostname and
// poses in ExecStart. Admit only those known exceptions to the literal reader.
// A calibration file can override Environment= too, so inspect its resulting
// bytes rather than assuming it contains poses. These per-lamp calibration
// paths are not allowed manifest settings; install and update preserve them.
fn body_reader(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
) -> Result<String, String> {
    let layout = inputs.layout();
    let text = match carried.get(layout.body) {
        Some(text) => text.clone(),
        None => inputs
            .text(&units.join(layout.body))?
            .ok_or("head touch needs installed lamp-body.service")?,
    };
    let mut normalized = Vec::new();
    let mut commands = 0;
    for line in service(&text).lines() {
        let calibration_path = line
            .strip_prefix("EnvironmentFile=")
            .map(|path| path.strip_prefix('-').unwrap_or(path))
            .filter(|path| layout.calibration.contains(path));
        if let Some(path) = calibration_path {
            let calibration = inputs.text(&root.join(path.trim_start_matches('/')))?;
            // A new lamp may not have measured poses yet. The required file
            // then prevents Body from starting, as it did before this check.
            for line in calibration.as_deref().unwrap_or_default().lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with(['#', ';']) {
                    continue;
                }
                let poses = line
                    .strip_prefix("BODY_POSES=\"")
                    .and_then(|value| value.strip_suffix('"'));
                if poses.is_none_or(|value| value.contains(['"', '\\'])) {
                    return Err("head touch needs Body calibration to contain only literal BODY_POSES; its environment could change the sleep reader".into());
                }
            }
            continue;
        }
        if let Some(command) = line.strip_prefix("ExecStart=") {
            commands += 1;
            let command = command
                .split_whitespace()
                .map(|word| match word {
                    "%H" => "lamp-hostname",
                    "$BODY_POSES" => "",
                    _ => word,
                })
                .collect::<Vec<_>>()
                .join(" ");
            normalized.push(format!("ExecStart={command}"));
        } else {
            normalized.push(line.to_owned());
        }
    }
    if commands != 1 {
        return Err("head touch needs one literal Body ExecStart".into());
    }
    let normalized = BTreeMap::from([(
        layout.body.to_owned(),
        format!("[Service]\n{}", normalized.join("\n")),
    )]);
    reader(inputs, root, units, &normalized, layout.body)?
        .ok_or("head touch needs installed lamp-body.service".into())
}

// New units identify the built-in reader with service metadata. A missing
// environment variable alone cannot distinguish them from pre-touch units.
const HEAD_READER: &str = "X-LampOS-HeadReader=";

#[derive(PartialEq, Eq)]
enum HeadReader {
    Absent,
    Switched,
    BuiltIn,
}

fn head_reader(layout: Layout, service: &str) -> Result<HeadReader, String> {
    let mut versions = service
        .lines()
        .filter_map(|line| line.strip_prefix(HEAD_READER));
    let switch = unit::environment(service, layout.touch);
    match (versions.next(), versions.next(), switch.as_deref()) {
        (Some("1"), None, None) => Ok(HeadReader::BuiltIn),
        (None, None, Some("on")) => Ok(HeadReader::Switched),
        (None, None, _) => Ok(HeadReader::Absent),
        _ => Err("head touch needs an unambiguous reader version".into()),
    }
}

fn legacy(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
) -> Result<bool, String> {
    let layout = inputs.layout();
    let mut texts = Vec::new();
    for name in [layout.voice, layout.expression, layout.controls] {
        texts.push(
            reader(inputs, root, units, carried, name)?
                .ok_or_else(|| format!("head touch needs installed {name}"))?,
        );
    }
    let mode = head_reader(layout, &texts[0])?;
    let voice = mode != HeadReader::Absent;
    let expression = flag(&texts[1], "--head-touch");
    let mute = argument(&texts[0], "--controls-mute")?
        .is_some_and(|path| Path::new(path).is_absolute() && Path::new(path).file_name().is_some());
    if voice != expression || (voice && !mute) {
        return Err(
            "head touch needs Voice, its --controls-mute and Expression enabled together".into(),
        );
    }
    let controls = bus_root(layout, &texts[2], Some("--bus-root"), true)?;
    let expression_root = bus_root(layout, &texts[1], Some("--bus-root"), true)?;
    let privacy = unit::environment(&texts[0], layout.privacy);
    let privacy_matches = !matches!(privacy.as_deref(), Some("on" | "no-slide"))
        || Path::new(&bus_root(layout, &texts[0], None, false)?) == Path::new(&controls);
    let voice_matches = !voice
        || Path::new(&bus_root(
            layout,
            &texts[0],
            Some("--controls-bus-root"),
            false,
        )?) == Path::new(&controls);
    if Path::new(&expression_root) != Path::new(&controls) || !privacy_matches || !voice_matches {
        return Err("head touch needs its enabled readers and Controls on the same bus, including the enabled privacy reader".into());
    }
    if voice {
        let body = body_reader(inputs, root, units, carried)?;
        if head_reader(layout, &body)? != mode
            || Path::new(&bus_root(layout, &body, None, true)?) != Path::new(&controls)
        {
            return Err("head touch needs Body's sleep reader enabled on the same bus as Voice and Controls".into());
        }
    } else {
        // A partial downgrade must not leave an installed built-in reader
        // beside a legacy Voice. Unrelated legacy rounds need no Body query.
        let body = match carried.get(layout.body) {
            Some(text) => Some(text.clone()),
            None if carried.contains_key(layout.voice)
                || carried.contains_key(layout.expression) =>
            {
                inputs.text(&units.join(layout.body))?
            }
            None => None,
        };
        if let Some(text) = body
            && head_reader(layout, &service(&text))? == HeadReader::BuiltIn
        {
            return Err("the built-in Body head reader needs its paired Voice".into());
        }
    }
    Ok(!voice)
}

fn pins(text: &str) -> Result<Option<serde_json::Map<String, serde_json::Value>>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("head pins cannot be read: {e}"))?;
    let object = value.as_object().ok_or("head pins are not an object")?;
    Ok(object
        .get("head_pads")
        .and_then(|pads| pads.as_array())
        .is_some_and(|pads| !pads.is_empty())
        .then(|| object.clone()))
}

/// Installation replaces the base product units but preserves local drop-ins.
/// Check their resulting reader mode before install changes users, links, units
/// or pins. The same conservative override rules as an update round apply.
pub(crate) fn preflight_install(
    root: &Path,
    units: &Path,
    product: &[(&str, &str)],
    settings: &[(&str, &str)],
) -> Result<(), String> {
    let text = settings
        .iter()
        .find_map(|(path, text)| (*path == NEW_PINS).then_some(*text))
        .ok_or("install has no product Controls pins")?;
    let Some(object) = pins(text)? else {
        return Ok(());
    };
    let carried = product
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    let wanted = legacy(&mut Live(PRODUCT), root, units, &carried)?;
    let configured = object
        .get("legacy_head")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if configured != wanted {
        return Err("install head pins do not match the resulting product readers".into());
    }
    Ok(())
}

/// Only a build-owned write/record is adapted; custom pins stay custom.
pub(crate) fn project(
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    settings: &[Setting],
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    project_with(
        &mut Live::select(units, carried)?,
        root,
        units,
        carried,
        settings,
        steps,
    )
}

pub(crate) fn project_with(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    settings: &[Setting],
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    project_with_formatter(inputs, root, units, carried, settings, steps, |object| {
        Ok(format!(
            "{}\n",
            serde_json::to_string_pretty(object).map_err(|error| error.to_string())?
        ))
    })
}

// Both entry points use this exact policy. The ordinary formatter keeps its
// existing bytes/errors; only the future-plan entry point caps derived output.
fn project_with_formatter(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    settings: &[Setting],
    steps: &mut Vec<Step>,
    serialize: fn(&serde_json::Map<String, serde_json::Value>) -> Result<String, String>,
) -> Result<(), String> {
    let pins_path = inputs.layout().pins;
    if active_pins_with(inputs, root, units, carried)?.as_deref() != Some(pins_path) {
        return Ok(());
    }
    let Some(setting) = settings
        .iter()
        .find(|setting| setting.path == pins_path && !setting.removed)
    else {
        return Ok(());
    };
    let Some(text) = setting.text.as_deref() else {
        return Ok(());
    };
    let Some(mut object) = pins(text)? else {
        return Ok(());
    };
    let wanted = legacy(inputs, root, units, carried)?;
    if object
        .get("legacy_head")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
        == wanted
    {
        return Ok(());
    }
    let at = match steps.iter().position(|step| step.setting.path == pins_path) {
        Some(at) if matches!(steps[at].act, Act::Write | Act::Record) => at,
        Some(_) => return Ok(()),
        None => {
            // plan omits an already-recorded exact copy of the signed input.
            let Some(current) = inputs.text(&root.join(pins_path.trim_start_matches('/')))? else {
                return Ok(());
            };
            if Some(manifest::sha256_hex(current.as_bytes())) != setting.sha256 {
                return Ok(());
            }
            steps.push(Step {
                setting: setting.clone(),
                act: Act::Record,
            });
            steps.len() - 1
        }
    };
    object.insert("legacy_head".into(), wanted.into());
    let text = serialize(&object)?;
    steps[at].setting.text = Some(text.clone());
    steps[at].setting.sha256 = Some(manifest::sha256_hex(text.as_bytes()));
    steps[at].act = if inputs
        .text(&root.join(pins_path.trim_start_matches('/')))?
        .as_deref()
        == Some(text.as_str())
    {
        Act::Record
    } else {
        Act::Write
    };
    Ok(())
}

/// Check the result, including settings kept as the lamp's own or by an older
/// installed applier. Called before any service restarts; a mismatch rolls back.
pub(crate) fn verify(
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    steps: &[Step],
) -> Result<(), String> {
    verify_with(
        &mut Live::select(units, carried)?,
        root,
        units,
        carried,
        steps,
    )
}

pub(crate) fn verify_with(
    inputs: &mut dyn HeadInputs,
    root: &Path,
    units: &Path,
    carried: &BTreeMap<String, String>,
    steps: &[Step],
) -> Result<(), String> {
    let Some(path) = active_pins_with(inputs, root, units, carried)? else {
        return Ok(());
    };
    let text = match steps.iter().find(|step| step.setting.path == path) {
        Some(step) if matches!(step.act, Act::Write | Act::Merge(_)) => step.setting.text.clone(),
        Some(step) if step.act == Act::Remove => None,
        _ => inputs.text(&root.join(path.trim_start_matches('/')))?,
    };
    let Some(text) = text else {
        return Ok(());
    };
    let Some(object) = pins(&text)? else {
        return Ok(());
    };
    let wanted = legacy(inputs, root, units, carried)?;
    if object
        .get("legacy_head")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
        != wanted
    {
        return Err("head pins do not match the installed readers; pair the units and pins, and refresh lamp-update-back with install if it predates this check".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_product_requires_agreement_of_all_renamed_head_readers() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let units = root.join("etc/systemd/system");
        let check = || {
            preflight_install(
                root,
                &units,
                crate::install::PRODUCT,
                crate::install::SETTINGS,
            )
        };
        check().unwrap();
        fs::create_dir_all(&units).unwrap();
        fs::write(
            units.join("pai-voice.service"),
            include_str!("../../../deploy/product/pai-voice.service"),
        )
        .unwrap();
        std::os::unix::fs::symlink("pai-voice.service", units.join("lamp-voice.service")).unwrap();
        check().unwrap();
        for dir in [
            "lamp-voice.service.d",
            "lamp-.service.d",
            "pai-.service.d",
            "pai-body.service.d",
            "pai-voice.service.d",
            "pai-controls.service.d",
        ] {
            let folder = units.join(dir);
            fs::create_dir_all(&folder).unwrap();
            let path = folder.join("local.conf");
            fs::write(&path, "[Service]\nEnvironment=PAI_HEAD_TOUCH=off\n").unwrap();
            assert!(check().is_err(), "{dir}");
            fs::remove_file(path).unwrap();
        }
        check().unwrap();
    }

    #[test]
    fn null_masks_do_not_admit_other_character_devices() {
        // Inspect metadata only: an erroneous reader of /dev/zero could
        // allocate without bound before a watchdog has time to stop it.
        let null = fs::metadata("/dev/null").unwrap();
        let zero = fs::metadata("/dev/zero").unwrap();
        assert!(null.file_type().is_char_device());
        assert!(zero.file_type().is_char_device());
        assert_ne!(null.rdev(), zero.rdev());
        assert!(is_null_device(&null));
        assert!(!is_null_device(&zero));
    }

    /// lampOS's lamp-controls unit as installed on lamp-9e5f and lamp-c08a,
    /// 14 Dec (builds 18439, 18890 and 20540 install the same command).
    const CONTROLS_UNIT: &str = "[Unit]\nDescription=lampOS controls\n[Service]\n\
        Environment=LAMP_PRIVACY_CONTROLS=on\n\
        ExecStart=/opt/lampOS/controls/current/lamp-controls serve --touch --config /etc/lampOS/controls/controls.json --pins /etc/lampOS/controls/controls-pins.json --bus-root /run/lampos-bus --enable\n";

    /// The kit's `zz-hatv2-dev.conf` as its `hatv2-setup.sh` wrote it on
    /// both lamps (sha256 314ae6d58e2c0e91…), comments included.
    const KIT_DROP_IN: &str = "\
# HAT v2 internal dev lamp (9 Dec 2026): lamp-controls on a v2 map until lampOS ships its own (#9865).
# Pins: Touch 2 (line 98, active low, pull-up) as head-4; no buttons; no reset (line 100 floats on v2 and
# gives phantom reset presses); lines 37/96/97 left free (MUTE_AMP for lamp-amp-auto, fan tacho, ENA_PWR).
# Both files are put back before each start, in case an update rewrote them; the lamp's own are kept as
# *.before-hatv2-dev.json. Privacy: read from /run/lamp-dev/privacy (lamp-dev-privacy.service), so privacy
# ON is slide position 2. Remove this drop-in and lamp-dev-privacy once lampOS has its own HAT v2 map.
[Unit]
Wants=lamp-dev-privacy.service
After=lamp-dev-privacy.service
[Service]
ExecStartPre=+/bin/cp /etc/lampOS/controls/controls-hatv2.json /etc/lampOS/controls/controls.json
ExecStartPre=+/bin/cp /etc/lampOS/controls/controls-pins-hatv2.json /etc/lampOS/controls/controls-pins.json
ExecStart=
ExecStart=/opt/lampOS/controls/current/lamp-controls serve --touch --config /etc/lampOS/controls/controls.json --pins /etc/lampOS/controls/controls-pins.json --bus-root /run/lampos-bus --enable --privacy-from /run/lamp-dev/privacy
";

    #[test]
    fn the_hatv2_kits_privacy_drop_in_is_known_as_written() {
        assert!(hatv2_dev_privacy(KIT_DROP_IN, CONTROLS_UNIT));
        // Its [Unit] lines in either order, and blank lines, change nothing.
        let swapped = KIT_DROP_IN
            .replace(
                "Wants=lamp-dev-privacy.service\nAfter=lamp-dev-privacy.service\n",
                "After=lamp-dev-privacy.service\n\nWants=lamp-dev-privacy.service\n",
            )
            .replace("[Service]\n", "\n[Service]\n");
        assert!(hatv2_dev_privacy(&swapped, CONTROLS_UNIT));
    }

    #[test]
    fn any_other_hatv2_privacy_drop_in_is_still_a_mode_override() {
        let command = "--bus-root /run/lampos-bus --enable --privacy-from /run/lamp-dev/privacy";
        for other in [
            // Another file, or no file, for the slide.
            KIT_DROP_IN.replace("/run/lamp-dev/privacy\n", "/run/other\n"),
            KIT_DROP_IN.replace(" --privacy-from /run/lamp-dev/privacy", ""),
            // Any other option changed or added in the command.
            KIT_DROP_IN.replace(
                command,
                "--bus-root /run/other --enable --privacy-from /run/lamp-dev/privacy",
            ),
            KIT_DROP_IN.replace(command, &format!("{command} --record /tmp/x")),
            KIT_DROP_IN.replace(" --touch", ""),
            // More, less or other in [Service] or [Unit], or another section.
            format!("{KIT_DROP_IN}Environment=LAMP_HEAD_TOUCH=off\n"),
            format!("{KIT_DROP_IN}ExecStartPre=+/bin/true\n"),
            KIT_DROP_IN.replace("controls-pins-hatv2.json", "controls-pins-other.json"),
            KIT_DROP_IN.replace("ExecStart=\n", ""),
            KIT_DROP_IN.replace("Wants=lamp-dev-privacy.service\n", ""),
            KIT_DROP_IN.replace("[Unit]\n", "[Unit]\nDescription=x\n"),
            format!("{KIT_DROP_IN}[Install]\nWantedBy=multi-user.target\n"),
            KIT_DROP_IN.replace("[Unit]\n", ""),
        ] {
            assert!(!hatv2_dev_privacy(&other, CONTROLS_UNIT), "{other}");
        }
        // The same drop-in over a unit whose command is another.
        let unit = CONTROLS_UNIT.replace(" --enable", " --enable --record /tmp/x");
        assert!(!hatv2_dev_privacy(KIT_DROP_IN, &unit));
        assert!(!hatv2_dev_privacy(KIT_DROP_IN, "[Service]\nExecStart=\n"));
    }
}

#[cfg(test)]
mod input_tests;
