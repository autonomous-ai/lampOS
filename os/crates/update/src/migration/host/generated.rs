//! Only the generated unit bytes emitted by 21233 and 21434 qualify.
//! Recover their options from the installed text, never today's defaults.
use crate::{
    hermes_gateway, hermes_install::Shown, manifest, openclaw_install, regular_file, tap_install,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path, sync::LazyLock};

const NAMES: [&str; 3] = [
    "lamp-hermes-gateway.service",
    "lamp-openclaw-gateway.service",
    "lamp-skill-start-dir.service",
];
// SHA256 of unit_text(tasks=false/true), unit_text_for(one_path=false,
// one_path=true without/with tasks) and START_UNIT_TEXT at 0fc31b4f00
// and 64f4a6417b. Both releases emit the same six byte strings.
const PINS: [&str; 6] = [
    "800502350fc2c94e8f01cfe7f43f99449671208eb831733e87cafafee17ee4b1",
    "f0087e96cb2a105db453a044818ec3afae43d00638bec5ad1ab9988f588af3ac",
    "a2c11fd7c030000fe96bc0305c36575dcc2fae347f10ce02d31175b7e615b53f",
    "e645dca3ac189828ac1bdbacf07e9a9c73136905986fac3cf12dcff2afd11925",
    "98ede4240aa84f95bfa042a7b560c6a3de792cefacf570cdc296570518cce726",
    "7c6c7cf69e878e62c08cf800a3ce4a36920dbba61bc43ce3f6eb8ad903efb226",
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub(super) enum Variant {
    Hermes(bool),
    OpenClaw,
    OnePath(bool),
    Start,
}

type Triple = (&'static str, &'static str, &'static str);
impl Variant {
    pub(super) fn unit(self) -> Triple {
        static TEXT: LazyLock<[String; 5]> = LazyLock::new(|| {
            let mode = |tasks, one_path| Shown {
                skills: true,
                tasks,
                one_path,
            };
            [
                hermes_gateway::unit_text(mode(false, false)),
                hermes_gateway::unit_text(mode(true, true)),
                openclaw_install::unit_text_for(mode(false, false)),
                openclaw_install::unit_text_for(mode(false, true)),
                openclaw_install::unit_text_for(mode(true, true)),
            ]
        });
        match self {
            Self::Hermes(tasks) => (NAMES[0], hermes_gateway::UNIT, &TEXT[usize::from(tasks)]),
            Self::OpenClaw => (NAMES[1], openclaw_install::UNIT, &TEXT[2]),
            Self::OnePath(tasks) => (
                NAMES[1],
                openclaw_install::UNIT,
                &TEXT[3 + usize::from(tasks)],
            ),
            Self::Start => (
                NAMES[2],
                tap_install::START_UNIT,
                tap_install::START_UNIT_TEXT,
            ),
        }
    }
}

pub(super) fn inspect(
    root: &Path,
    approved: &mut BTreeMap<String, String>,
    enabled: &mut Vec<String>,
) -> Result<Vec<Variant>, String> {
    let dir = root.join("etc/systemd/system");
    let mut variants = Vec::new();
    for name in NAMES {
        let text = match regular_file::read(&dir.join(name), manifest::MOST_UNIT_BYTES) {
            Ok(data) => Some(data),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            _ => return Err(format!("unsafe generated unit {name}")),
        };
        let link = format!("multi-user.target.wants/{name}");
        match fs::read_link(dir.join(&link)) {
            Ok(to)
                if text.is_some()
                    && (to == Path::new("..").join(name)
                        || to == Path::new("/etc/systemd/system").join(name)) =>
            {
                enabled.push(link)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(format!("unexpected activation of {name}")),
        }
        let Some(bytes) = text else { continue };
        let sha = manifest::sha256_hex(&bytes);
        let variant = match PINS.iter().position(|p| *p == sha) {
            Some(i @ 0..=1) => Variant::Hermes(i == 1),
            Some(2) => Variant::OpenClaw,
            Some(i @ 3..=4) => Variant::OnePath(i == 4),
            Some(5) => Variant::Start,
            _ => return Err(format!("unrecognized generated unit {name}")),
        };
        if variant.unit().0 != name {
            return Err("misplaced gateway unit".into());
        }
        approved.insert(
            name.into(),
            String::from_utf8(bytes).map_err(|_| "invalid gateway")?,
        );
        variants.push(variant);
    }
    enabled.sort();
    Ok(variants)
}

/// Whether a gateway must have its live entry points. Only an enabled one:
/// older images leave a disabled `lamp-hermes-gateway.service` behind with
/// none (20540 and 20876 stepped to 21233, #9961). It is carried as is and
/// never started, as stock 21233 carries its disabled OpenClaw unit.
pub(super) fn needs_entry_points(variant: Variant, enabled: &[String]) -> bool {
    variant != Variant::Start
        && enabled
            .iter()
            .any(|link| link.strip_prefix("multi-user.target.wants/") == Some(variant.unit().0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_mode_survives_replay() {
        for value in [false, true] {
            let (_, _, h) = Variant::Hermes(value).unit();
            let (_, _, o) = Variant::OnePath(value).unit();
            for unit in [h, o] {
                assert_eq!(unit.contains("PartOf=pai-control.service"), value)
            }
        }
    }
    #[test]
    fn orphan_link_or_edited_gateway_is_not_an_absent_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("etc/systemd/system");
        fs::create_dir_all(dir.join("multi-user.target.wants")).unwrap();
        let inspect_now = || inspect(tmp.path(), &mut BTreeMap::new(), &mut Vec::new());
        assert!(inspect_now().unwrap().is_empty());
        std::os::unix::fs::symlink(
            format!("../{}", NAMES[0]),
            dir.join("multi-user.target.wants").join(NAMES[0]),
        )
        .unwrap();
        assert!(inspect_now().is_err());
        fs::write(dir.join(NAMES[0]), "edited").unwrap();
        assert!(inspect_now().is_err());
    }
}
