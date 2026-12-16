//! What this bridge is, for `pai doctor` and the developer agents (RD-12):
//! its version, the commit it was built from, and the lamp library built into
//! it, as its `pyproject.toml` names it. The same fields go in
//! `serverInfo`'s `metadata` (an extra a Foxglove client passes by) and come
//! as JSON on `GET /version`, each a string:
//!
//! - `bridge_version`: the crate's version (the PhysicalAI workspace's);
//! - `bridge_commit`: the commit it was built from, `LAMP_BRIDGE_COMMIT` when
//!   the build gives it, else git's `HEAD` (10 hex digits), else `unknown`
//!   (`build.rs`);
//! - `library` and `library_version`: the built-in library's distribution
//!   and its version, as `sdk/python/pyproject.toml` names them at build
//!   time, both only when the library is built in. `pai doctor` names the
//!   library's release line that matches the lamp from them.
use crate::apps::AppsConfig;
use serde_json::{Map, Value};

mod built {
    include!(concat!(env!("OUT_DIR"), "/version.rs"));
}

/// The bridge's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The commit the bridge was built from, or `unknown`.
pub const COMMIT: &str = built::COMMIT;

/// The fields, for the library `apps` runs deployed programs with.
pub fn fields(apps: &AppsConfig) -> Map<String, Value> {
    // A profile ID is a hardware kind, not the device's network name.
    // Read the installed profile once, never its instructions into the reply.
    static KIND: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let kind = KIND.get_or_init(|| {
        pai_robot_file::RobotFile::installed()
            .ok()
            .flatten()
            .map(|robot| robot.id)
    });
    fields_for(apps, kind.as_deref())
}

fn fields_for(apps: &AppsConfig, kind: Option<&str>) -> Map<String, Value> {
    let mut fields = Map::new();
    if let Some(kind) = kind {
        fields.insert("robot_kind".into(), kind.into());
    }
    fields.insert("bridge_version".into(), VERSION.into());
    fields.insert("bridge_commit".into(), COMMIT.into());
    if !apps.library.is_empty()
        && let Some((name, version)) = apps.pyproject.as_deref().and_then(distribution)
    {
        fields.insert("library".into(), name.into());
        fields.insert("library_version".into(), version.into());
    }
    fields
}

/// The distribution `pyproject` names and its version, `[project]`'s `name`
/// and `version`: `("physical-ai-sdk", "0.1.32")`. Each is one string, in double
/// or single quotes, a comment after it allowed; what else the file says is
/// passed over.
pub fn distribution(pyproject: &[u8]) -> Option<(String, String)> {
    let text = std::str::from_utf8(pyproject).ok()?;
    let (mut table, mut name, mut version) = ("", None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            table = line
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or_default()
                .trim();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if table != "project" {
            continue;
        }
        let value = value.trim();
        let value = value.chars().next().and_then(|quote| {
            let (text, _) = value.strip_prefix(['"', '\''])?.split_once(quote)?;
            Some(text.to_owned())
        });
        match key.trim().trim_matches('"') {
            "name" => name = value,
            "version" => version = value,
            _ => {}
        }
    }
    Some((
        name.filter(|name| !name.is_empty())?,
        version.filter(|version| !version.is_empty())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_name_the_bridge_and_the_library_built_in() {
        let mut apps = AppsConfig {
            library: vec![("pai/__init__.py".into(), Vec::new())],
            pyproject: Some(
                b"[project]\nname = \"physical-ai-sdk\"\nversion = \"0.2.0\"\n".to_vec(),
            ),
            ..AppsConfig::default()
        };
        let fields = fields(&apps);
        assert_eq!(fields["bridge_version"], env!("CARGO_PKG_VERSION"));
        assert!(!COMMIT.is_empty() && fields["bridge_commit"] == COMMIT);
        assert_eq!(fields["library"], "physical-ai-sdk");
        assert_eq!(fields["library_version"], "0.2.0");
        assert!(
            fields.values().all(Value::is_string),
            "Foxglove's metadata is strings"
        );
        // No library built in, none named.
        apps.library.clear();
        let fields = super::fields_for(&apps, None);
        assert!(!fields.contains_key("library") && !fields.contains_key("library_version"));
        assert_eq!(fields.len(), 2);
        let named = super::fields_for(&apps, Some("reachy-mini"));
        assert_eq!(named["robot_kind"], "reachy-mini");
        assert_eq!(named.len(), 3);
    }

    #[test]
    fn the_distribution_is_the_projects_name_and_version_whatever_else_the_file_says() {
        let pyproject = b"[build-system]\nrequires = [\"setuptools>=77\"]\nname = \"not this\"\n\n\
                          [project]\n# a comment = with an equals sign\nname = \"physical-ai-sdk\"\n\
                          version = '0.1.32'  # the next n, here and in _version.py\n\n\
                          [project.optional-dependencies]\nversion = \"not this either\"\n";
        assert_eq!(
            distribution(pyproject),
            Some(("physical-ai-sdk".into(), "0.1.32".into()))
        );
        assert_eq!(
            distribution(b"[project]\nname = \"physical-ai-sdk\"\n"),
            None
        );
        assert_eq!(distribution(b"[project]\nversion = \"0.1.0\"\n"), None);
        // The library's own, where this build has it.
        if let Some(pyproject) = AppsConfig::default().pyproject {
            assert!(
                distribution(&pyproject).is_some(),
                "sdk/python/pyproject.toml names its distribution and version"
            );
        }
    }
}
