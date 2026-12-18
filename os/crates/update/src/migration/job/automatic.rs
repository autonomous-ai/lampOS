//! Only applying serve enters here. The installed product and the confirmed
//! updater have separate sequences. Never pick the hop using the latter.
use super::{Route, confirmed_bridge, guard, ready, runtime, switch, verify_running};
use crate::{
    cdn_feed,
    fetch::Channel,
    legacy_21233::Inputs,
    manifest, own,
    records::{self, Build, Records},
    regular_file, rollout,
    round::Config,
    world::Systemd,
};
use std::path::Path;

const INTENT: &str = "legacy-21233-intent.json";
/// The owner's Update now for one release (audit R4): kept by [`advance`]
/// when a vouched Update now started it, so the job it starts, another
/// process, honors that ask for that release only, and for at most
/// [`ASK_LASTS_MS`].
const ASKED: &str = "migration-asked.json";
/// Long enough for the job's own waits after one tap, short enough that a
/// later attempt needs a new one.
pub const ASK_LASTS_MS: u64 = 3 * 60 * 60 * 1000;
const BASE: &str = "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261";

fn intermediate(product: &Build) -> Result<bool, String> {
    match (product.sequence, product.commit.as_str()) {
        (1..21233, sha) if sha.len() == 40 && manifest::is_lower_hex(sha) => Ok(true),
        (21233, BASE) | (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d") => Ok(false),
        _ => Err("unsupported product receipt for automatic migration".into()),
    }
}

fn route(url: &str, seq: u64) -> Result<Route, String> {
    if matches!(url, cdn_feed::CDN | cdn_feed::GITHUB_STABLE) {
        return Ok(Route::Stable);
    }
    for repo in ["lampOS", "physical-ai"] {
        if url
            == format!(
                "https://github.com/autonomous-ai/{repo}/releases/download/lampos-lamp-voice-{seq}/"
            )
        {
            return Ok(Route::Gate);
        }
    }
    Err("unapproved automatic migration feed".into())
}

fn intent(records: &Records) -> Result<Option<Build>, String> {
    match regular_file::read(&records.folder().join(INTENT), 512) {
        Ok(bytes) => {
            let old: Build =
                serde_json::from_slice(&bytes).map_err(|_| "invalid step-up intent")?;
            if !intermediate(&old)? {
                return Err("invalid step-up source".into());
            }
            Ok(Some(old))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("unsafe step-up intent".into()),
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Asked {
    release: String,
    at_unix_ms: u64,
}

/// Whether the owner's Update now asked for `release` (the signed envelope's
/// SHA-256) within [`ASK_LASTS_MS`] of `now`.
fn asked(records: &Records, release: &str, now: u64) -> bool {
    regular_file::read(&records.folder().join(ASKED), 512)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Asked>(&bytes).ok())
        .is_some_and(|ask| {
            ask.release == release
                && ask.at_unix_ms <= now.saturating_add(1_000)
                && now.saturating_sub(ask.at_unix_ms) <= ASK_LASTS_MS
        })
}

fn remember_ask(records: &Records, release: &str) -> Result<(), String> {
    let ask = Asked {
        release: release.into(),
        at_unix_ms: records::unix_ms(),
    };
    let bytes = serde_json::to_vec(&ask).map_err(|_| "cannot encode Update now")?;
    records::write_whole(&records.folder().join(ASKED), &bytes, 0o600)
        .map_err(|_| "cannot save Update now".into())
}

// A kept switch, a pending updater, or a reversal after the fence stops
// automatic migration for good. A reversal before the fence waits, then
// tries again (`switch::retry_allowed`).
fn blocked(
    records: &Records,
    now: std::time::SystemTime,
    body_live: &mut dyn FnMut() -> bool,
) -> bool {
    let present = |name: &str| !super::absent(&records.folder().join(name));
    present("migration-kept.json")
        || present("self.json")
        || present("migration-reversed.json") && !switch::retry_allowed(records, now, body_live)
}

// Do not let an automatic step-up bypass the owner’s update setting. A
// pending legacy rollback has to complete regardless of that setting. With
// Auto update off, the owner's Update now for this `release` (the signed
// envelope's SHA-256) is the owner's setting too (audit R4).
pub(super) fn policy(config: &Config, release: Option<&str>) -> Result<(), String> {
    let now = records::unix_ms();
    if !crate::auto::on(&config.root)
        && !crate::first_update::before_walk(config, now)
        && !release
            .is_some_and(|release| asked(&Records::new(config.on(&config.records)), release, now))
    {
        return Err(crate::auto::OFF_WAITS.into());
    }
    if !crate::walk::spent(&config.on(&config.records)) && crate::walk::holds(config) {
        return Err(crate::walk::UNDER_WAY.into());
    }
    Ok(())
}

/// Called outside round's records lock. A rollback never needs a live feed.
/// `now`: the owner's Update now, vouched for, started this try. With Auto
/// update off and no such ask, the build that waits for one is put in
/// `waits`, for `update/status`, and it ends [`crate::auto::OFF_WAITS`].
pub fn advance(
    config: &Config,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
    now: bool,
    waits: &mut Option<Build>,
) -> Result<(), String> {
    advance_once(config, channel, manager, true, now, waits)
}
fn advance_once(
    config: &Config,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
    allow_install: bool,
    now: bool,
    waits: &mut Option<Build>,
) -> Result<(), String> {
    if config.root != Path::new("/")
        || !config.apply
        || !config.self_switch
        || config.channel != "lamp-voice"
        || config.on(&config.records) != Path::new(crate::install::RECORDS)
        || guard::pending(config)
    {
        return Err("automatic migration unavailable".into());
    }
    let records = Records::new(config.on(&config.records));
    let lock = records.lock().map_err(|_| "updater busy")?;
    super::admission::settled(&config.root)?;
    if blocked(&records, std::time::SystemTime::now(), &mut || {
        switch::body_running(manager).unwrap_or(false)
    }) {
        return Err("pending updater or previous migration".into());
    }
    let prior = intent(&records)?;
    if let Some(j) = records
        .journal()
        .map_err(|_| "unreadable product journal")?
    {
        let old = prior.ok_or("journal without step-up intent")?;
        let state = records.legacy_state()?;
        if j.build.sequence != 21233
            || j.build.commit != BASE
            || !(state.installed.as_ref() == Some(&old)
                || (state.installed.as_ref() == Some(&j.build)
                    && state.previous.as_ref() == Some(&old)))
        {
            return Err("unrelated product journal".into());
        }
        let inputs = Inputs::load(&config.key, &lock)?;
        drop(lock);
        inputs.apply(config)?;
        return Err("check recovery before continuing".into());
    }
    // Auto update off: read on to the build that waits, nothing written.
    let off = match policy(config, None) {
        Err(why) if why == crate::auto::OFF_WAITS => true,
        other => other.map(|()| false)?,
    };
    let state = ready(&config.root, &records)?;
    let product = state.installed.as_ref().ok_or("missing product")?;
    let hop = intermediate(product)?;
    if prior.as_ref().is_some_and(|old| {
        old != product && !(product.sequence == 21233 && state.previous.as_ref() == Some(old))
    }) {
        return Err("step-up source changed".into());
    }
    let floor = own::confirmed_sequence(records.folder())?;
    let path = route(&config.channel_url, floor)?;
    if path == Route::Gate && !hop && prior.is_none() {
        return Err("clean gate baseline requires the reviewed manual job".into());
    }
    if state.refusal(21233).is_some() && (hop || prior.is_some()) {
        return Err("21233 previously refused".into());
    }
    let mut bytes = vec![];
    channel
        .fetch(
            &format!("{}{}", config.channel_url, manifest::ENVELOPE),
            manifest::MOST_ENVELOPE_BYTES,
            &mut bytes,
        )
        .map_err(|_| "cannot read automatic migration feed")?;
    let (build, _) = manifest::open(&bytes, &config.key).map_err(|_| "invalid rename envelope")?;
    if !rollout::renamed(&build) || build.channel != config.channel || build.sequence <= 21525 {
        return Err("not a rename candidate".into());
    }
    let pin = manifest::sha256_hex(&bytes);
    if now {
        remember_ask(&records, &pin)?;
        // The rest of the policy (the setup walk) before anything else.
        policy(config, Some(&pin))?;
    } else if off {
        *waits = Some(Build {
            sequence: build.sequence,
            commit: build.commit.clone(),
        });
        return Err(crate::auto::OFF_WAITS.into());
    }
    confirmed_bridge(&records, &state, build.sequence)?;
    verify_running(config, &build)?;
    own::recovery_ready(&config.root, manager)?;
    let authorize = |channel: &mut dyn Channel| {
        rollout::authorize_for(config, records.folder(), channel, &bytes, path.switch())
    };
    authorize(channel)?;
    if hop {
        if !allow_install {
            return Err("21233 switch did not settle".into());
        }
        let inputs = match Inputs::load(&config.key, &lock) {
            Ok(pair) => pair,
            Err(_) => {
                let pair = Inputs::fetch(&config.key, channel)?;
                pair.save(&lock)?;
                pair
            }
        };
        if super::release(config, &pin, channel)? != bytes {
            return Err("rename changed".into());
        }
        policy(config, Some(&pin))?;
        authorize(channel)?;
        let source = serde_json::to_vec(product).map_err(|_| "cannot encode step-up source")?;
        records::write_whole(&records.folder().join(INTENT), &source, 0o600)
            .map_err(|_| "cannot save step-up intent")?;
        drop(lock);
        inputs.apply(config)?;
        // Never reuse pre-install authorization or assume a successful exit
        // means the product switched. Re-enter once on the settled receipt.
        let next = records.legacy_state()?;
        if !next
            .installed
            .as_ref()
            .is_some_and(|b| b.sequence == 21233 && b.commit == BASE)
        {
            return Err("21233 receipt missing after switch".into());
        }
        return advance_once(config, channel, manager, false, now, waits);
    }
    runtime::admit(&config.root, manager)?;
    let baseline = crate::migration::host::capture(&config.root, &state)?;
    crate::migration::host::health::capture(&baseline, &baseline.originals(&config.root)?)?;
    authorize(channel)?;
    policy(config, Some(&pin))?;
    let command = match path {
        Route::Stable => "stable-migration-job",
        Route::Gate => "migrate",
    };
    drop(lock);
    manager.systemd_run(&[
        "systemd-run",
        "--no-block",
        "--collect",
        "--unit=lamp-product-migration.service",
        "--",
        "/opt/lampOS/update/current/lamp-update",
        command,
        "--channel-url",
        &config.channel_url,
        "--release-sha256",
        &pin,
    ])
}

pub fn continue_stable(
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    if !matches!(
        config.channel_url.as_str(),
        cdn_feed::CDN | cdn_feed::GITHUB_STABLE
    ) {
        return Err("stable migration requires stable feed".into());
    }
    policy(config, Some(pin))?;
    switch::forward(Route::Stable, config, pin, channel, manager)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// One failed try before the fence (here, no quiet moment within the
    /// wait) must not stop the lamp's migration for good: it waits, then
    /// tries again. A reversal after the fence, a kept switch or a pending
    /// updater still blocks.
    #[test]
    fn a_reversal_before_the_fence_waits_then_retries() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let records = Records::new(dir.clone());
        let now = std::time::SystemTime::now();
        // Each record below is written after `now`, by up to the test's own
        // run time on a busy runner: an hour covers that.
        let later = now + switch::RETRY_AFTER + std::time::Duration::from_secs(3600);
        assert!(!blocked(&records, now, &mut || true));
        let reversed = dir.join("migration-reversed.json");
        for (phase, retries) in [
            ("Programs", true),
            ("Parking", true),
            ("Stopping", false),
            ("Graph", false),
            ("Settings", false),
            ("Switch", false),
        ] {
            fs::write(&reversed, format!(r#"{{"phase":"{phase}","release":"r"}}"#)).unwrap();
            assert!(blocked(&records, now, &mut || true), "{phase}");
            assert_eq!(blocked(&records, later, &mut || true), !retries, "{phase}");
        }
        fs::write(&reversed, b"older").unwrap();
        assert!(blocked(&records, later, &mut || true));
        fs::write(&reversed, r#"{"phase":"Programs"}"#).unwrap();
        for name in ["migration-kept.json", "self.json"] {
            fs::write(dir.join(name), b"{}").unwrap();
            assert!(blocked(&records, later, &mut || true), "{name}");
            fs::remove_file(dir.join(name)).unwrap();
        }
        assert!(!blocked(&records, later, &mut || true));
        // A clock behind the record's time waits.
        assert!(blocked(
            &records,
            now - std::time::Duration::from_secs(60),
            &mut || true
        ));
    }

    fn config(root: &Path) -> Config {
        Config {
            root: root.to_owned(),
            units: "/etc/systemd/system/".into(),
            records: "/var/lib/lampos-update/".into(),
            channel: "lamp-voice".into(),
            channel_url: cdn_feed::CDN.into(),
            key: [0; 32],
            lamp: "lamp-06c1".into(),
            apply: true,
            quiet_wait: std::time::Duration::ZERO,
            watch: std::time::Duration::ZERO,
            keep_free: 0,
            self_switch: true,
            running: None,
            updater: manifest::UPDATER,
            models: false,
            models_file: false,
            settings: false,
            product_settings: false,
            image: false,
            first_update: false,
            auto_update: true,
            writer_from: None,
        }
    }

    #[test]
    fn with_auto_update_off_only_the_owners_update_now_for_that_release_migrates() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let config = config(&root);
        let records = Records::new(config.on(&config.records));
        std::fs::create_dir_all(records.folder()).unwrap();
        let release = "a".repeat(64);
        let other = "b".repeat(64);
        // Auto update on: the setting allows it, with or without an ask.
        assert_eq!(policy(&config, None), Ok(()));
        let off = root.join(crate::auto::OFF.trim_start_matches('/'));
        std::fs::create_dir_all(off.parent().unwrap()).unwrap();
        std::fs::write(&off, "off\n").unwrap();
        // Off: refused, for any release, until the owner asks.
        for pin in [None, Some(release.as_str())] {
            assert_eq!(policy(&config, pin), Err(crate::auto::OFF_WAITS.into()));
        }
        remember_ask(&records, &release).unwrap();
        let kept = std::fs::symlink_metadata(records.folder().join(ASKED)).unwrap();
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&kept.permissions()) & 0o777,
            0o600
        );
        // The job (another process) honors the ask for that release only.
        assert_eq!(policy(&config, Some(&release)), Ok(()));
        assert_eq!(
            policy(&config, Some(&other)),
            Err(crate::auto::OFF_WAITS.into())
        );
        // Before the envelope is read, nothing names the release: refused.
        assert_eq!(policy(&config, None), Err(crate::auto::OFF_WAITS.into()));
        // An ask lasts ASK_LASTS_MS from the tap, and is never dated ahead.
        let at = records::unix_ms();
        assert!(asked(&records, &release, at + ASK_LASTS_MS - 60_000));
        assert!(!asked(&records, &release, at + ASK_LASTS_MS + 60_000));
        assert!(!asked(&records, &release, at.saturating_sub(5_000)));
        // Only a plain file counts.
        let path = records.folder().join(ASKED);
        let elsewhere = root.join("elsewhere.json");
        std::fs::rename(&path, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert_eq!(
            policy(&config, Some(&release)),
            Err(crate::auto::OFF_WAITS.into())
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, b"not an ask").unwrap();
        assert_eq!(
            policy(&config, Some(&release)),
            Err(crate::auto::OFF_WAITS.into())
        );
        // The owner turns Auto update on again: no ask needed.
        std::fs::remove_file(&off).unwrap();
        assert_eq!(policy(&config, Some(&other)), Ok(()));
    }
    #[test]
    fn product_not_updater_determines_the_intermediate() {
        for sequence in [9980, 16293, 17946, 19938, 20508, 20876, 21232] {
            assert_eq!(
                intermediate(&Build {
                    sequence,
                    commit: "a".repeat(40)
                }),
                Ok(true)
            );
        }
        for (sequence, sha) in [
            (21233, BASE),
            (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d"),
        ] {
            assert_eq!(
                intermediate(&Build {
                    sequence,
                    commit: sha.into()
                }),
                Ok(false)
            );
        }
        for sequence in [0, 21233, 21234, 21434, 21800] {
            assert!(
                intermediate(&Build {
                    sequence,
                    commit: "a".repeat(40)
                })
                .is_err()
            );
        }
        assert!(
            intermediate(&Build {
                sequence: 17946,
                commit: String::new()
            })
            .is_err()
        );
    }
    #[test]
    fn pinned_gate_cannot_be_substituted_for_stable() {
        for url in [cdn_feed::CDN, cdn_feed::GITHUB_STABLE] {
            assert_eq!(route(url, 21800), Ok(Route::Stable));
        }
        let url = "https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice-21800/";
        assert_eq!(route(url, 21800), Ok(Route::Gate));
        assert!(route(url, 21801).is_err());
        for other in [
            "file:///tmp/",
            "https://example.org/",
            &format!("{url}../"),
            &url.replace("https:", "http:"),
        ] {
            assert!(route(other, 21800).is_err());
        }
    }
    #[test]
    fn intent_requires_a_regular_file_with_an_older_source() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Records::new(tmp.path().into());
        assert_eq!(intent(&r), Ok(None));
        let path = tmp.path().join(INTENT);
        let old = Build {
            sequence: 17946,
            commit: "a".repeat(40),
        };
        records::write_whole(&path, &serde_json::to_vec(&old).unwrap(), 0o600).unwrap();
        assert_eq!(intent(&r), Ok(Some(old)));
        for value in [
            b"bad".to_vec(),
            serde_json::to_vec(&Build {
                sequence: 21233,
                commit: BASE.into(),
            })
            .unwrap(),
        ] {
            records::write_whole(&path, &value, 0o600).unwrap();
            assert!(intent(&r).is_err());
        }
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("elsewhere", &path).unwrap();
        assert!(intent(&r).is_err());
    }
}
