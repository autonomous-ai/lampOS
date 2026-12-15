//! Schema 1 of robots/<id>/body.toml. Presence comes from parts, never a setting.
use serde::Deserialize;
use std::{fs, io, path::Path};

pub const BODY_PATH: &str = "/etc/lampOS/body.toml";
pub const SOUL_PATH: &str = "/etc/lampOS/SOUL.md";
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
pub struct BodyFile {
    pub schema: u8,
    pub id: String,
    pub name: String,
    pub parts: Vec<Part>,
    pub soul: String,
    pub voice: Option<Voice>,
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
    pub usb: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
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

fn plain(value: &str) -> bool {
    !value.trim().is_empty() && !value.contains(char::is_control)
}

fn spi_device(path: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    path.strip_prefix("/dev/spidev")
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(bus, device)| digits(bus) && digits(device))
}

impl BodyFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: Self = toml::from_str(text).map_err(|e| e.to_string())?;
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
        Self::optional(Path::new(BODY_PATH))
    }

    fn optional(path: &Path) -> io::Result<Option<Self>> {
        match Self::read_at(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn read_robot(dir: &Path) -> Result<Self, String> {
        let file = Self::read(&dir.join("body.toml"))?;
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
        self.parts.contains(&part)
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
        if !plain(&self.soul)
            || self.soul.contains(['/', '\\'])
            || matches!(self.soul.as_str(), "." | "..")
        {
            return Err("soul must be a sibling filename".into());
        }
        for (part, present) in [
            (Part::Voice, self.voice.is_some()),
            (Part::Ears, self.ears.is_some()),
            (Part::Eyes, self.eyes.is_some()),
            (Part::Body, self.body.is_some()),
            (Part::Light, self.light.is_some()),
            (Part::Air, self.air.is_some()),
            (Part::Expression, self.expression.is_some()),
            (Part::Controls, self.controls.is_some()),
        ] {
            let count = self.parts.iter().filter(|&&p| p == part).count();
            if count != usize::from(present) {
                return Err(format!(
                    "{} must occur once in both parts and tables or in neither",
                    part.as_str()
                ));
            }
        }
        for value in [
            self.voice.as_ref().and_then(|s| s.microphone.as_deref()),
            self.voice.as_ref().and_then(|s| s.speaker.as_deref()),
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
    const SMALL: &str = r#"
schema = 1
id = "intern-v2"
name = "Intern"
parts = ["light"]
soul = "SOUL-v2.md"
[light]
pixels = 16
spi = "/dev/spidev10.2"
"#;

    #[test]
    fn product_lamp_declares_every_part() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/bodies/lamp");
        let lamp = BodyFile::read_robot(&dir).unwrap();
        assert_eq!(lamp.parts, Part::ALL);
        for part in Part::ALL {
            assert!(lamp.has(part));
            assert_eq!(part.as_str(), format!("{part:?}").to_lowercase());
        }
        assert_eq!(lamp.light.unwrap().pixels, Some(32));
        assert!(BodyFile::optional(&dir.join("absent")).unwrap().is_none());
        assert!(BodyFile::optional(&dir).is_err());
    }

    #[test]
    fn sparse_robot_and_defaults() {
        let robot = BodyFile::parse(SMALL).unwrap();
        assert!(robot.check_folder(Path::new("robots/intern-v2")).is_ok());
        assert!(robot.check_folder(Path::new("robots/lamp")).is_err());
        assert!(!robot.has(Part::Body));
        assert_eq!(robot.light.unwrap().pixels, Some(16));
        assert!(
            BodyFile::parse(SMALL.split("pixels").next().unwrap())
                .unwrap()
                .light
                .unwrap()
                .pixels
                .is_none()
        );
        assert!(BodyFile::parse(&SMALL.replace("16", "159")).is_ok());
    }

    #[test]
    fn reject_schema_drift_and_invalid_settings() {
        for (from, to) in [
            ("schema = 1", "schema = 2"),
            ("schema = 1", "extra = true\nschema = 1"),
            ("intern-v2", "../a"),
            ("Intern", " "),
            ("SOUL-v2.md", "../SOUL.md"),
            ("SOUL-v2.md", "/etc/passwd"),
            ("SOUL-v2.md", ".."),
            ("\"light\"", "\"ring\""),
            ("\"light\"", "\"light\",\"light\""),
            ("\"light\"", ""),
            ("[light]", "[body]"),
            ("pixels", "enabled"),
            ("16", "true"),
            ("16", "0"),
            ("16", "160"),
            ("spidev10.2", "spidev0.a"),
            ("spidev10.2", "spidev.0"),
            ("spidev10.2", "spidev1.2/.."),
        ] {
            assert!(
                BodyFile::parse(&SMALL.replace(from, to)).is_err(),
                "{from} -> {to}"
            );
        }
        assert!(BodyFile::parse(SMALL.split("[light]").next().unwrap()).is_err());
        for extra in ["[voice]", "pixels=2", "enabled=true"] {
            assert!(BodyFile::parse(&format!("{SMALL}{extra}")).is_err());
        }
    }
}
