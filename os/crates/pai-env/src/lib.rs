//! Installed settings during the one-release prefix transition.
//! Only a caller using a migrated key opts in. Protected updater keys,
//! ordinary process variables and old callers keep their original lookup.
//! Installation rejects conflicting assignments before activating units.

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

    #[test]
    fn old_only_and_equal_or_conflicting_assignments() {
        for value in [None, Some("on"), Some("off"), Some("")] {
            let actual = lookup("PAI_EXAMPLE".as_ref(), |key| {
                if key == "PAI_EXAMPLE" {
                    value.map(OsString::from)
                } else {
                    assert_eq!(key, "LAMP_EXAMPLE");
                    assert_eq!(value, None);
                    Some("on".into())
                }
            });
            assert_eq!(actual, Some(value.unwrap_or("on").into()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_non_unicode_value_never_retries_the_old_key() {
        use std::os::unix::ffi::OsStringExt;
        let binary = OsString::from_vec(vec![0xff]);
        let actual = lookup("PAI_EXAMPLE".as_ref(), |key| {
            assert_eq!(key, "PAI_EXAMPLE");
            Some(binary.clone())
        });
        assert_eq!(actual, Some(binary));
    }
}
