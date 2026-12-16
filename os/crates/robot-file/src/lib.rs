//! One robot profile: hardware facts in robot.toml and instructions in ROBOT.md.
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};

pub const ROBOT_PATH: &str = "/etc/lampOS/robot.toml";

pub const WORDS_PATH: &str = "/etc/lampOS/ROBOT.md";
/// Leave 12 KiB of the 16 KiB voice instruction for parts and runtime context.
pub const MAX_WORDS_BYTES: usize = 4096;
pub const MAX_ROBOT_BYTES: usize = 64 * 1024;
pub const PARTS_DIR: &str = "/etc/lampOS/parts";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Voice,
    Ears,
    Eyes,
    Body,
    Light,
    Air,
    Expression,
    Controls,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::Voice,
        Self::Ears,
        Self::Eyes,
        Self::Body,
        Self::Light,
        Self::Air,
        Self::Expression,
        Self::Controls,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Ears => "ears",
            Self::Eyes => "eyes",
            Self::Body => "body",
            Self::Light => "light",
            Self::Air => "air",
            Self::Expression => "expression",
            Self::Controls => "controls",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotFile {
    #[serde(default = "schema_one")]
    pub schema: u8,
    pub id: String,
    pub name: String,
    /// Exact UTF-8 text from the sibling ROBOT.md, including its final newline.
    #[serde(skip)]
    pub words: String,
    pub limits: Option<BTreeMap<String, f64>>,
    pub agent: Option<Agent>,
    pub voice: Voice,
    pub ears: Option<Ears>,
    pub eyes: Option<Eyes>,
    pub body: Option<Body>,
    pub light: Option<Light>,
    pub air: Option<Air>,
    pub expression: Option<Expression>,
    pub controls: Option<Controls>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub default: AgentKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Codex,
    Claude,
    Hermes,
    Openclaw,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    pub microphone: Option<String>,
    pub speaker: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ears {
    pub device: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Eyes {
    pub driver: Option<String>,
    pub usb: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub program: Option<String>,
    pub device: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub pixels: Option<usize>,
    pub spi: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Air {
    pub bus_number: Option<u8>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expression {
    pub catalogue: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Controls {
    pub pins: Option<String>,
}

fn schema_one() -> u8 {
    1
}

fn plain(value: &str) -> bool {
    !value.trim().is_empty() && !value.contains(char::is_control)
}

fn spi_device(path: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    path.strip_prefix("/dev/spidev")
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(bus, device)| digits(bus) && digits(device))
}

/// No links, device streams or unbounded reads on the startup path.
fn read_text(path: &Path, limit: usize) -> io::Result<Option<String>> {
    use rustix::fs::{Mode, OFlags, open};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match open(path, flags, Mode::empty()) {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} must be a regular file", path.display()),
        ));
    }
    let mut text = String::new();
    file.take(limit as u64 + 1).read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} exceeds {limit} bytes", path.display()),
        ));
    }
    Ok(Some(text))
}

impl RobotFile {
    pub fn parse(text: &str, words: &str) -> Result<Self, String> {
        if text.len() > MAX_ROBOT_BYTES {
            return Err(format!("robot.toml exceeds {MAX_ROBOT_BYTES} bytes"));
        }
        if words.len() > MAX_WORDS_BYTES || words.trim().is_empty() || words.contains('\0') {
            return Err(format!(
                "ROBOT.md must be nonblank, NUL-free and at most {MAX_WORDS_BYTES} UTF-8 bytes"
            ));
        }
        if !words.contains("robot.toml") {
            return Err("ROBOT.md must refer to robot.toml".into());
        }
        // Serde can decode a struct from a positional array. Only tables
        // declare hardware, including empty and inline tables.
        let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
        for name in Part::ALL.map(Part::as_str).into_iter().chain(["agent"]) {
            if table.get(name).is_some_and(|value| !value.is_table()) {
                return Err(format!("{name} must be a table"));
            }
        }
        let mut file: Self = table
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        file.validate()?;
        file.words = words.to_owned();
        Ok(file)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        Self::optional(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .ok_or_else(|| format!("{} and ROBOT.md are missing", path.display()))
    }

    /// Only a machine with neither file is a legacy installation.
    pub fn installed() -> io::Result<Option<Self>> {
        Self::optional(Path::new(ROBOT_PATH))
    }

    fn optional(path: &Path) -> io::Result<Option<Self>> {
        let facts = read_text(path, MAX_ROBOT_BYTES)?;
        let words = read_text(&path.with_file_name("ROBOT.md"), MAX_WORDS_BYTES)?;
        match (facts, words) {
            (None, None) => Ok(None),
            (Some(text), Some(words)) => Self::parse(&text, &words)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "robot.toml and ROBOT.md are both required",
            )),
        }
    }

    pub fn read_robot(dir: &Path) -> Result<Self, String> {
        let file = Self::read(&dir.join("robot.toml"))?;
        file.check_folder(dir)?;
        Ok(file)
    }

    pub fn check_folder(&self, dir: &Path) -> Result<(), String> {
        if dir.file_name() != Some(self.id.as_ref()) {
            return Err(format!("id {} does not match {}", self.id, dir.display()));
        }
        Ok(())
    }

    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::Voice => true,
            Part::Ears => self.ears.is_some(),
            Part::Eyes => self.eyes.is_some(),
            Part::Body => self.body.is_some(),
            Part::Light => self.light.is_some(),
            Part::Air => self.air.is_some(),
            Part::Expression => self.expression.is_some(),
            Part::Controls => self.controls.is_some(),
        }
    }

    pub fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        Part::ALL.into_iter().filter(|&part| self.has(part))
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema != 1 {
            return Err("expected schema = 1".into());
        }
        // Reserve one source folder for the copyable, self-tested profile.
        let valid_start = self.id == "_template"
            || self
                .id
                .starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit());
        if !valid_start
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
        {
            return Err("invalid robot id".into());
        }
        if !plain(&self.name) {
            return Err("invalid name".into());
        }
        if let Some(limits) = &self.limits {
            for (name, value) in limits {
                if !plain(name) || !value.is_finite() {
                    return Err("limits must have names and finite numeric values".into());
                }
            }
        }
        for value in [
            self.voice.microphone.as_deref(),
            self.voice.speaker.as_deref(),
            self.eyes.as_ref().and_then(|s| s.driver.as_deref()),
            self.body.as_ref().and_then(|s| s.program.as_deref()),
            self.ears.as_ref().and_then(|s| s.device.as_deref()),
            self.eyes.as_ref().and_then(|s| s.usb.as_deref()),
            self.body.as_ref().and_then(|s| s.device.as_deref()),
            self.expression
                .as_ref()
                .and_then(|s| s.catalogue.as_deref()),
            self.controls.as_ref().and_then(|s| s.pins.as_deref()),
        ]
        .into_iter()
        .flatten()
        {
            if !plain(value) {
                return Err("invalid device setting".into());
            }
        }
        if let Some(light) = &self.light {
            if light.pixels.is_some_and(|n| !(1..=159).contains(&n)) {
                return Err("light.pixels must be in 1..=159".into());
            }
            if light.spi.as_deref().is_some_and(|s| !spi_device(s)) {
                return Err("light.spi must be /dev/spidevN.M".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORDS: &str = "You are a desktop robot. See robot.toml for my parts.\n";
    fn parse(text: &str) -> Result<RobotFile, String> {
        RobotFile::parse(text, WORDS)
    }
    const MINIMAL: &str = r#"
id = "reachy-mini"
name = "Reachy Mini"
[voice]
"#;

    #[test]
    fn product_lamp_declares_every_part() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/robots/lamp");
        let lamp = parse(&std::fs::read_to_string(dir.join("robot.toml")).unwrap()).unwrap();
        assert_eq!(lamp.parts().collect::<Vec<_>>(), Part::ALL);
        for part in Part::ALL {
            assert_eq!(part.as_str(), format!("{part:?}").to_lowercase());
        }
        assert!(lamp.agent.is_none());
        assert_eq!(lamp.light.unwrap().pixels, Some(32));

        assert!(RobotFile::optional(&dir).is_err());
    }

    #[test]
    fn voice_is_required_and_sufficient() {
        let robot = parse(MINIMAL).unwrap();
        assert_eq!(robot.parts().collect::<Vec<_>>(), [Part::Voice]);
        assert!(robot.check_folder(Path::new("robots/reachy-mini")).is_ok());
        assert!(robot.check_folder(Path::new("robots/lamp")).is_err());
        assert!(parse(&MINIMAL.replace("[voice]", "[eyes]")).is_err());
    }

    #[test]
    fn agent_is_a_preference_only() {
        for (name, kind) in [
            ("codex", AgentKind::Codex),
            ("claude", AgentKind::Claude),
            ("hermes", AgentKind::Hermes),
            ("openclaw", AgentKind::Openclaw),
        ] {
            let text = format!("{MINIMAL}\n[agent]\ndefault = '{name}'");
            let robot = parse(&text).unwrap();
            assert_eq!(robot.parts().collect::<Vec<_>>(), [Part::Voice]);
            assert_eq!(robot.agent.unwrap().default, kind);
        }
    }

    #[test]
    fn only_part_tables_add_markers() {
        let text = format!(
            r#"{MINIMAL}
[eyes]
driver = "rpicam"
[body]
program = "body/run"
[limits]
speed = 1
angle = 0.5
"#
        );
        let robot = parse(&text).unwrap();
        assert_eq!(
            robot.parts().collect::<Vec<_>>(),
            [Part::Voice, Part::Eyes, Part::Body]
        );
        assert_eq!(robot.eyes.unwrap().driver.as_deref(), Some("rpicam"));
        assert_eq!(robot.body.unwrap().program.as_deref(), Some("body/run"));
        assert_eq!(robot.limits.unwrap()["speed"], 1.0);
    }

    #[test]
    fn only_tables_can_declare_hardware() {
        let header = MINIMAL.split("[voice]").next().unwrap();
        for declaration in [
            "voice = ['mic', 'speaker']",
            "ears = ['mic']\n[voice]",
            "[[voice]]",
            "[voice]\n[[eyes]]",
        ] {
            assert!(
                parse(&format!("{header}{declaration}")).is_err(),
                "{declaration}"
            );
        }
        let inline = parse(&format!("{header}voice = {{}}\nears = {{device='mic'}}")).unwrap();
        assert_eq!(inline.ears.unwrap().device.as_deref(), Some("mic"));
    }

    #[test]
    fn reject_schema_drift_and_invalid_settings() {
        for top in [
            "agent = ['codex']",
            "schema = 2",
            "describe = 'old words'",
            "words = 'inline'",
            "parts = ['voice']",
            "soul = 'SOUL.md'",
            "extra = true",
        ] {
            assert!(parse(&format!("{top}\n{MINIMAL}")).is_err(), "{top}");
        }
        for (from, to) in [
            ("reachy-mini", "../a"),
            ("reachy-mini", "_template2"),
            ("reachy-mini", "_other"),
            ("Reachy Mini", " "),
        ] {
            assert!(parse(&MINIMAL.replace(from, to)).is_err());
        }
        for extra in [
            "[voice]",
            "enabled=true",
            "[body]\nprogram = ''",
            "[eyes]\ndriver = 1",
            "[limits]\na = nan",
            "[limits]\na = true",
            "[light]\npixels=0",
            "[light]\npixels=160",
            "[light]\nspi='/dev/spidev.2'",
            "[agent]",
            "[agent]\ndefault = 'picoclaw'",
            "[agent]\ndefault = 'codex'\nenabled = true",
            "[wings]",
        ] {
            assert!(parse(&format!("{MINIMAL}{extra}")).is_err(), "{extra}");
        }
    }

    #[test]
    fn missing_pair_is_legacy_but_a_half_pair_is_an_error() {
        use std::fs;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("reachy-mini");
        fs::create_dir(&dir).unwrap();
        let facts = dir.join("robot.toml");
        let words = dir.join("ROBOT.md");
        assert!(RobotFile::optional(&facts).unwrap().is_none());
        assert!(RobotFile::read_robot(&dir).is_err());
        fs::write(&facts, MINIMAL).unwrap();
        assert!(RobotFile::optional(&facts).is_err());
        fs::write(&words, WORDS).unwrap();
        assert_eq!(RobotFile::read_robot(&dir).unwrap().words, WORDS);
        fs::remove_file(&facts).unwrap();
        assert!(RobotFile::optional(&facts).is_err());
        fs::write(&facts, MINIMAL).unwrap();
        for bad in [vec![0xff], vec![b'x'; MAX_WORDS_BYTES + 1]] {
            fs::write(&words, bad).unwrap();
            assert!(RobotFile::read(&facts).is_err());
        }
        fs::remove_file(&words).unwrap();
        std::os::unix::fs::symlink(&facts, &words).unwrap();
        assert!(RobotFile::read(&facts).is_err());
    }

    #[test]
    fn words_are_bounded_in_bytes_and_refer_to_the_facts() {
        let full = format!("robot.toml{}", "é".repeat((MAX_WORDS_BYTES - 10) / 2));
        assert_eq!(full.len(), MAX_WORDS_BYTES);
        assert_eq!(RobotFile::parse(MINIMAL, &full).unwrap().words, full);
        for bad in [
            "",
            "  \n",
            "No pointer",
            "robot.toml\0",
            &format!("{full}x"),
        ] {
            assert!(RobotFile::parse(MINIMAL, bad).is_err());
        }
    }
}
