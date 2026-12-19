use super::*;
use std::{
    fs as disk,
    os::unix::fs::{PermissionsExt, symlink},
};

const FIRST: &str = r#"{ "instruction_file": "/opt/lampOS/voice/text", "credential_file": "/etc/lampOS/voice/credential", "model":"unchanged" }"#;
const SECOND: &str = r#"{"llm_credential_file":"/etc/lampOS/voice/credential","stt_credential_file":"/var/lib/lampOS/voice/stt","deepgram_credential_file":"/var/lib/lampos-cloud/key","tts_credential_file":"/run/lampos-voice/key","search_credential_file":"/etc/lampOS/voice/search"}"#;

fn fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join("etc/pai/voice");
    disk::create_dir_all(&dir).unwrap();
    for (name, data) in [("provider.json", FIRST), ("second.json", SECOND)] {
        let path = dir.join(name);
        disk::write(&path, data).unwrap();
        disk::set_permissions(&path, disk::Permissions::from_mode(0o600)).unwrap();
    }
    (tmp, root, dir)
}

#[test]
fn both_routes_replay_after_either_rename_and_keep_later_edits() {
    let (_tmp, root, dir) = fixture();
    check(&root, &root, true).unwrap();
    let first = dir.join("provider.json");
    let second = dir.join("second.json");
    let stamp = disk::metadata(&first).unwrap().modified().unwrap();
    apply(&root, &root, true).unwrap();
    let new = disk::read_to_string(&first).unwrap();
    assert_eq!(new, FIRST.replace("lampOS", "pai"));
    let meta = disk::metadata(&first).unwrap();
    assert_eq!(meta.mode() & 0o777, 0o600);
    assert_eq!(meta.modified().unwrap(), stamp);
    assert_eq!(
        disk::read_to_string(&second).unwrap(),
        SECOND.replace("lampOS", "pai").replace("lampos-", "pai-")
    );
    apply(&root, &root, true).unwrap();
    assert_eq!(disk::metadata(&first).unwrap().ino(), meta.ino());
    disk::write(&first, new.replace("unchanged", "later")).unwrap();
    check(&root, &root, false).unwrap();
    apply(&root, &root, false).unwrap();
    apply(&root, &root, false).unwrap();
    assert_eq!(
        disk::read_to_string(first).unwrap(),
        FIRST.replace("unchanged", "later")
    );
    assert_eq!(disk::read_to_string(second).unwrap(), SECOND);
}

#[test]
fn cut_before_second_publish_returns_both_files() {
    let (_tmp, root, dir) = fixture();
    for partial in ["short", SECOND] {
        disk::write(dir.join("provider.json"), FIRST.replace("lampOS", "pai")).unwrap();
        disk::write(root.join(TEMP), partial).unwrap();
        assert!(check(&root, &root, false).is_err());
        apply(&root, &root, false).unwrap();
        assert!(!root.join(TEMP).exists());
        assert_eq!(
            disk::read_to_string(dir.join("provider.json")).unwrap(),
            FIRST
        );
        assert_eq!(
            disk::read_to_string(dir.join("second.json")).unwrap(),
            SECOND
        );
    }
}

#[test]
fn actual_lamp_profile_round_trips_without_reformatting() {
    let (_tmp, root, _) = fixture();
    let path = root.join("etc/pai/robot.toml");
    let old = include_str!("../../../tests/fixtures/21233/robot.toml.fixture");
    disk::write(&path, old).unwrap();
    disk::set_permissions(&path, disk::Permissions::from_mode(0o644)).unwrap();
    check(&root, &root, true).unwrap();
    apply(&root, &root, true).unwrap();
    let new = disk::read_to_string(&path).unwrap();
    assert!(new.contains("/etc/pai/expression/expression.json"));
    assert!(new.contains("/etc/pai/controls/controls-pins.json"));
    assert_eq!(new, old.replace("/etc/lampOS/", "/etc/pai/"));
    apply(&root, &root, false).unwrap();
    assert_eq!(disk::read_to_string(path).unwrap(), old);
}

#[test]
fn only_absolute_path_fields_change() {
    let input = r#"{"credential_file":"\/etc\/lampOS\/voice\/key","instruction_file":null,"llm_extra":{"credential_file":"/etc/lampOS/demo","n":1.2500},"model":"/etc/lampOS/voice/key","search_credential_file":"/etc/lampOS-other/key"}"#;
    assert_eq!(
        translate(input, true).unwrap(),
        input.replace(r#"\/etc\/lampOS\/voice\/key"#, "/etc/pai/voice/key")
    );
    assert!(translate(r#"{"credential_file":"1","credential_file":"2"}"#, true).is_err());
}

#[test]
fn invalid_settings_never_disclose_values_or_follow_links() {
    let (_tmp, root, dir) = fixture();
    let path = dir.join("second.json");
    disk::write(&path, "private invalid bytes").unwrap();
    assert_eq!(check(&root, &root, true).unwrap_err(), BAD);
    assert_eq!(
        disk::read_to_string(dir.join("provider.json")).unwrap(),
        FIRST
    );
    disk::remove_file(&path).unwrap();
    check(&root, &root, true).unwrap();
    symlink(dir.join("provider.json"), &path).unwrap();
    assert!(check(&root, &root, true).is_err());
    disk::remove_file(&path).unwrap();
    disk::hard_link(dir.join("provider.json"), &path).unwrap();
    assert!(check(&root, &root, true).is_err());
}

#[test]
fn stock_voice_pair_reaches_the_new_store_without_opening_credentials() {
    let (_tmp, root, dir) = fixture();
    let pair = [
        (
            "provider.json",
            include_str!("../../../../../deploy/product/settings/voice-provider.json"),
        ),
        (
            "second.json",
            include_str!("../../../../../deploy/product/settings/second.json"),
        ),
    ];
    for (name, new) in pair {
        disk::write(dir.join(name), new.replace("/etc/pai/", "/etc/lampOS/")).unwrap();
    }
    check(&root, &root, true).unwrap();
    apply(&root, &root, true).unwrap();
    for (name, new) in pair {
        assert_eq!(disk::read_to_string(dir.join(name)).unwrap(), new);
    }
    assert!(!dir.join("credential").exists());
}
