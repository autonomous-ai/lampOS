use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use pai_update::rollout::{ALL, ASSET, Audience, FIRST_WAVE, FORMAT, Grant, LEVEL};

fn release(lamp: &mut Lamp, binary: &str) -> Vec<u8> {
    let mut build = lamp.manifest(2, &[(binary, "voice 2"), ("lamp-update", "writer")], &[]);
    build.min_updater = Some(LEVEL);
    build.rollout_bps = Some(FIRST_WAVE);
    let envelope = manifest::seal(&serde_json::to_vec(&build).unwrap(), &lamp.key).unwrap();
    lamp.channel
        .files
        .insert(format!("{CHANNEL}{}", manifest::ENVELOPE), envelope.clone());
    envelope
}

fn grant(lamp: &Lamp, envelope: &[u8], revision: u64, share_bps: u16) -> Vec<u8> {
    let payload = serde_json::to_vec(&Grant {
        channel: lamp.config.channel.clone(),
        sequence: 2,
        github_envelope_sha256: sha256_hex(envelope),
        cdn_envelope_sha256: sha256_hex(b"second mirror"),
        audience: Audience::Stable,
        gate_ids: vec![],
        revision,
        not_before: 1,
        expires_at: u64::MAX,
        share_bps,
    })
    .unwrap();
    let signature = lamp
        .key
        .sign(&[FORMAT.as_bytes(), b"\0", &payload].concat());
    serde_json::to_vec(&serde_json::json!({
        "format": FORMAT,
        "key": manifest::fingerprint(&lamp.config.key),
        "authorization": STANDARD.encode(payload),
        "signature": STANDARD.encode(signature.as_ref()),
    }))
    .unwrap()
}

#[test]
fn a_signed_pause_after_download_blocks_the_switch() {
    let mut lamp = Lamp::new();
    let envelope = release(&mut lamp, "lamp-voice");
    let url = format!("{CHANNEL}{ASSET}");
    lamp.channel
        .files
        .insert(url.clone(), grant(&lamp, &envelope, 1, ALL));
    lamp.channel.pause_after_grant = Some(grant(&lamp, &envelope, 2, 0));
    let path = lamp.root.join("etc/systemd/system/lamp-voice.service");
    let before = fs::read(&path).unwrap();
    assert_eq!(
        lamp.round(),
        Outcome::Refused("waiting for this lamp's rollout wave".into()),
        "{:?}",
        lamp.said
    );
    assert_eq!(
        lamp.channel.fetched.iter().filter(|s| **s == url).count(),
        2
    );
    assert_eq!(lamp.phases.last(), Some(&"switching"));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_first_rename_cannot_fall_through_to_an_empty_update() {
    let mut lamp = Lamp::new();
    release(&mut lamp, "pai-voice");
    assert!(matches!(lamp.round(), Outcome::Refused(why) if why.contains("migration job")));
    assert!(lamp.targets.is_empty());
    assert!(
        lamp.channel
            .fetched
            .iter()
            .all(|s| s.ends_with(manifest::ENVELOPE))
    );
}

#[test]
fn an_interrupted_migration_blocks_an_ordinary_round_before_network_or_restart() {
    for path in [
        "etc/systemd/system/.lampos-rename-fence",
        "var/lib/lampos-update/rename-data.json",
    ] {
        let mut lamp = Lamp::new();
        build_two(&mut lamp);
        let marker = lamp.root.join(path);
        fs::create_dir_all(marker.parent().unwrap()).unwrap();
        fs::write(marker, "partial").unwrap();
        let calls = lamp.calls.borrow().clone();
        assert!(matches!(lamp.round(), Outcome::Refused(why) if why.contains("migration")));
        assert_eq!(*lamp.calls.borrow(), calls);
        assert!(lamp.channel.fetched.is_empty());
    }
}
