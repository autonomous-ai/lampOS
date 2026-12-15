//! Schema 1 of robots/<id>/robot.toml. Each part is declared by its table.
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io, path::Path};

pub const ROBOT_PATH: &str = "/etc/lampOS/robot.toml";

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
    pub describe: String,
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

impl RobotFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        // Serde can decode a struct from a positional array. Only tables
        // declare hardware, including empty and inline tables.
        let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
        for name in Part::ALL.map(Part::as_str).into_iter().chain(["agent"]) {
            if table.get(name).is_some_and(|value| !value.is_table()) {
                return Err(format!("{name} must be a table"));
            }
        }
        let file: Self = table
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        file.validate()?;
        Ok(file)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        Self::read_at(path).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn read_at(path: &Path) -> io::Result<Self> {
        Self::parse(&fs::read_to_string(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub fn installed() -> io::Result<Option<Self>> {
        Self::optional(Path::new(ROBOT_PATH))
    }

    fn optional(path: &Path) -> io::Result<Option<Self>> {
        match Self::read_at(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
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
        if !self
            .id
            .starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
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
        if !plain(&self.describe) || self.describe.chars().count() > 512 {
            return Err("describe must be a short description (1–512 characters)".into());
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
    const MINIMAL: &str = r#"
id = "reachy-mini"
name = "Reachy Mini"
describe = "You are a desktop robot."
[voice]
"#;

    #[test]
    fn product_lamp_declares_every_part() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/robots/lamp");
        let lamp = RobotFile::read_robot(&dir).unwrap();
        assert_eq!(lamp.parts().collect::<Vec<_>>(), Part::ALL);
        for part in Part::ALL {
            assert_eq!(part.as_str(), format!("{part:?}").to_lowercase());
        }
        assert!(lamp.agent.is_none());
        assert_eq!(lamp.light.unwrap().pixels, Some(32));
        assert!(RobotFile::optional(&dir.join("absent")).unwrap().is_none());
        assert!(RobotFile::optional(&dir).is_err());
    }

    #[test]
    fn voice_is_required_and_sufficient() {
        let robot = RobotFile::parse(MINIMAL).unwrap();
        assert_eq!(robot.parts().collect::<Vec<_>>(), [Part::Voice]);
        assert!(robot.check_folder(Path::new("robots/reachy-mini")).is_ok());
        assert!(robot.check_folder(Path::new("robots/lamp")).is_err());
        assert!(RobotFile::parse(&MINIMAL.replace("[voice]", "[eyes]")).is_err());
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
            let robot = RobotFile::parse(&text).unwrap();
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
        let robot = RobotFile::parse(&text).unwrap();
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
                RobotFile::parse(&format!("{header}{declaration}")).is_err(),
                "{declaration}"
            );
        }
        let inline =
            RobotFile::parse(&format!("{header}voice = {{}}\nears = {{device='mic'}}")).unwrap();
        assert_eq!(inline.ears.unwrap().device.as_deref(), Some("mic"));
    }

    #[test]
    fn reject_schema_drift_and_invalid_settings() {
        for top in [
            "agent = ['codex']",
            "schema = 2",
            "parts = ['voice']",
            "soul = 'SOUL.md'",
            "extra = true",
        ] {
            assert!(
                RobotFile::parse(&format!("{top}\n{MINIMAL}")).is_err(),
                "{top}"
            );
        }
        for (from, to) in [
            ("reachy-mini", "../a"),
            ("Reachy Mini", " "),
            ("You are a desktop robot.", ""),
        ] {
            assert!(RobotFile::parse(&MINIMAL.replace(from, to)).is_err());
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
            assert!(
                RobotFile::parse(&format!("{MINIMAL}{extra}")).is_err(),
                "{extra}"
            );
        }
    }
}
