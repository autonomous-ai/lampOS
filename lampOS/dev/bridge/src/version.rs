//! What this bridge is, for `lm doctor` and the developer agents (RD-12):
//! its version, the commit it was built from, and the lamp library built into
//! it, as its distribution's `pyproject.toml` names it. The same fields go in
//! `serverInfo`'s `metadata` (an extra a Foxglove client passes by) and come
//! as JSON on `GET /version`, each a string:
//!
//! - `bridge_version`: the crate's version (the lampOS workspace's);
//! - `bridge_commit`: the commit it was built from, `LAMP_BRIDGE_COMMIT` when
//!   the build gives it, else git's `HEAD` (10 hex digits), else `unknown`
//!   (`build.rs`);
//! - `library` and `library_version`: the built-in library's distribution
//!   and its version, both only when the library is built in.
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
    let mut fields = Map::new();
    fields.insert("bridge_version".into(), VERSION.into());
    fields.insert("bridge_commit".into(), COMMIT.into());
    if !apps.library.is_empty()
        && let Some((name, version)) = apps.pyproject.as_deref().and_then(crate::pip::distribution)
    {
        fields.insert("library".into(), name.into());
        fields.insert("library_version".into(), version.into());
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_name_the_bridge_and_the_library_built_in() {
        let mut apps = AppsConfig {
            library: vec![("lamp/__init__.py".into(), Vec::new())],
            pyproject: Some(b"[project]\nname = \"lampos-kit\"\nversion = \"0.2.0\"\n".to_vec()),
            ..AppsConfig::default()
        };
        let fields = fields(&apps);
        assert_eq!(fields["bridge_version"], env!("CARGO_PKG_VERSION"));
        assert!(!COMMIT.is_empty() && fields["bridge_commit"] == COMMIT);
        assert_eq!(fields["library"], "lampos-kit");
        assert_eq!(fields["library_version"], "0.2.0");
        assert!(
            fields.values().all(Value::is_string),
            "Foxglove's metadata is strings"
        );
        // No library built in, none named.
        apps.library.clear();
        let fields = super::fields(&apps);
        assert!(!fields.contains_key("library") && !fields.contains_key("library_version"));
        assert_eq!(fields.len(), 2);
    }
}
