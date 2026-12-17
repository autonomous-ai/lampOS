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

fn blocked(records: &Records) -> bool {
    [
        "migration-kept.json",
        "migration-reversed.json",
        "self.json",
    ]
    .iter()
    .any(|name| !super::absent(&records.folder().join(name)))
}

// Do not let an automatic step-up bypass the owner’s update setting. A
// pending legacy rollback has to complete regardless of that setting.
pub(super) fn policy(config: &Config) -> Result<(), String> {
    if !crate::auto::on(&config.root)
        && !crate::first_update::before_walk(config, records::unix_ms())
    {
        return Err(crate::auto::OFF_WAITS.into());
    }
    if !crate::walk::spent(&config.on(&config.records)) && crate::walk::holds(config) {
        return Err(crate::walk::UNDER_WAY.into());
    }
    Ok(())
}

/// Called outside round's records lock. A rollback never needs a live feed.
pub fn advance(
    config: &Config,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    advance_once(config, channel, manager, true)
}
fn advance_once(
    config: &Config,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
    allow_install: bool,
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
    if blocked(&records) {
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
    policy(config)?;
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
    confirmed_bridge(&records, &state, build.sequence)?;
    verify_running(config, &build)?;
    own::recovery_ready(&config.root, manager)?;
    let authorize = |channel: &mut dyn Channel| {
        rollout::authorize_for(config, records.folder(), channel, &bytes, path.check())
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
        if super::release(config, &manifest::sha256_hex(&bytes), channel)? != bytes {
            return Err("rename changed".into());
        }
        policy(config)?;
        rollout::authorize_for(config, records.folder(), channel, &bytes, path.switch())?;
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
        return advance_once(config, channel, manager, false);
    }
    runtime::admit(&config.root, manager)?;
    let baseline = crate::migration::host::capture(&config.root, &state)?;
    crate::migration::host::health::capture(&baseline, &baseline.originals(&config.root)?)?;
    authorize(channel)?;
    policy(config)?;
    let pin = manifest::sha256_hex(&bytes);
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
    policy(config)?;
    switch::forward(Route::Stable, config, pin, channel, manager)
}

#[cfg(test)]
mod tests {
    use super::*;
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
