//! Installed settings during the one-release prefix transition.
//! Only a caller using a migrated key opts in. Protected updater keys,
//! ordinary process variables and old callers keep their original lookup.
//! The installer must reject conflicting assignments before activating units.

use std::env::VarError;
use std::ffi::{OsStr, OsString};

/// Like std::env::var_os, with one fallback for an absent PAI setting.
pub fn var_os(key: impl AsRef<OsStr>) -> Option<OsString> {
    lookup(key.as_ref(), |name| std::env::var_os(name))
}

/// Select by presence before decoding. An empty or non-UTF-8 value is
/// authoritative, including when the old setting would enable a feature.
pub fn var(key: impl AsRef<OsStr>) -> Result<String, VarError> {
    var_os(key)
        .ok_or(VarError::NotPresent)?
        .into_string()
        .map_err(VarError::NotUnicode)
}

fn lookup(key: &OsStr, mut read: impl FnMut(&OsStr) -> Option<OsString>) -> Option<OsString> {
    read(key).or_else(|| {
        let suffix = key.to_str()?.strip_prefix("PAI_")?;
        if suffix.is_empty() {
            return None;
        }
        read(OsStr::new(&format!("LAMP_{suffix}")))
    })
}

/// Installed images keep the old journal helper across a product switch.
/// Select the marker destination by the writer, even before the first log.
pub fn kept_journal(root: &std::path::Path) -> std::path::PathBuf {
    if root.join("usr/local/libexec/lamp-journal-keep").is_file() {
        root.join("var/lib/lamp-journal")
    } else {
        root.join("var/lib/pai-journal")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_migrated_key_tries_the_old_spelling() {
        for (name, expected) in [
            ("PAI_EXAMPLE", vec!["PAI_EXAMPLE", "LAMP_EXAMPLE"]),
            ("LAMP_EXAMPLE", vec!["LAMP_EXAMPLE"]),
            ("LAMP_UPDATE_SELF", vec!["LAMP_UPDATE_SELF"]),
            ("STATE_DIRECTORY", vec!["STATE_DIRECTORY"]),
            ("PREFIX_PAI_EXAMPLE", vec!["PREFIX_PAI_EXAMPLE"]),
            ("PAI_", vec!["PAI_"]),
        ] {
            let mut seen = Vec::new();
            assert_eq!(
                lookup(name.as_ref(), |key| {
                    seen.push(key.to_owned());
                    None
                }),
                None
            );
            assert_eq!(seen, expected);
        }
    }

    // Exercise the public API without mutating the environment of a
    // multithreaded test process. The child has only synthetic values.
    #[test]
    fn installed_settings() {
        if std::env::var_os("PAI_ENV_TEST_CHILD").is_some() {
            assert_eq!(var("PAI_MISSING"), Err(VarError::NotPresent));
            assert_eq!(var("PAI_OLD_ONLY").as_deref(), Ok("old"));
            assert_eq!(var("PAI_NEW_ONLY").as_deref(), Ok("new"));
            assert_eq!(var("PAI_EQUAL").as_deref(), Ok("same"));
            assert_eq!(var("PAI_CONFLICT").as_deref(), Ok("off"));
            assert_eq!(var("PAI_EMPTY").as_deref(), Ok(""));
            assert_eq!(var("LAMP_UPDATE_SELF").as_deref(), Ok("old"));
            assert_eq!(var("STATE_DIRECTORY").as_deref(), Ok("exact"));
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStringExt;
                let binary = OsString::from_vec(vec![0xff]);
                assert_eq!(var_os("PAI_BINARY"), Some(binary.clone()));
                assert_eq!(var_os("PAI_BINARY_OLD"), Some(binary.clone()));
                assert_eq!(var("PAI_BINARY"), Err(VarError::NotUnicode(binary)));
            }
            return;
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "tests::installed_settings"])
            .env_clear()
            .env("PAI_ENV_TEST_CHILD", "1")
            .env("LAMP_OLD_ONLY", "old")
            .env("PAI_NEW_ONLY", "new")
            .env("LAMP_EQUAL", "same")
            .env("PAI_EQUAL", "same")
            .env("LAMP_CONFLICT", "on")
            .env("PAI_CONFLICT", "off")
            .env("LAMP_EMPTY", "on")
            .env("PAI_EMPTY", "")
            .env("PAI_UPDATE_SELF", "new")
            .env("LAMP_UPDATE_SELF", "old")
            .env("STATE_DIRECTORY", "exact");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let binary = OsString::from_vec(vec![0xff]);
            child
                .env("LAMP_BINARY", "on")
                .env("PAI_BINARY", &binary)
                .env("LAMP_BINARY_OLD", &binary);
        }
        assert!(child.status().unwrap().success());
    }
}
