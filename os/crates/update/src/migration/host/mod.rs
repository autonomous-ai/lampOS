//! Host operations for the first switch. The job owns admission, the updater
//! lock, the durable baseline and writer fence. No test keys or guest paths.
mod body_v2;
mod generated;
pub mod health;
mod helpers;
pub(super) use helpers::boot as harness_boot;
pub(super) mod late;
mod parents;
mod precheck;
pub(super) use parents::Parents;
pub(super) use precheck::check_files;
pub mod programs;
pub(super) mod sdk;
mod settings;
pub(in crate::migration) mod texts;

use super::{catalog, graph::Graph};
use crate::{
    manifest::{self, Manifest},
    records::State,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    pub enabled: Vec<String>,
    pub rules: Vec<u8>,
    inventory: Inventory,
    // Replay must reconstruct the graph even after aliases replace the files.
    // Earlier receipts required a complete factory image.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) add_region_watch: bool,
    variants: Vec<generated::Variant>,
    settings: settings::Settings,
    helpers: helpers::Helpers,
    // A receipt from before SDK ownership was recorded cannot authorize removal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sdk: Option<sdk::Plan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original_launcher: Option<String>,
    // Harness's user units naming the old store, as found after the move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    harness_units: Option<std::collections::BTreeMap<String, String>>,
    // Older receipts have no proof that these paths were vacant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    late: Option<late::Late>,
    // Preserve the graph shape of receipts that predate these shared names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sysstat: Option<[bool; 2]>,
}

// Both supported releases ship the same rule. The file names stay fixed,
// but both the comment and the condition name the layout's opt-in marker.
pub(super) fn legacy_sysstat() -> String {
    crate::install::SYSSTAT_DROPIN
        .replace(crate::install::SYSSTAT_ON_PATH, "/etc/lampOS/sysstat-on")
}

fn sysstat(root: &Path) -> Result<[bool; 2], String> {
    let mut present = [false; 2];
    for (slot, path) in present.iter_mut().zip(crate::install::SYSSTAT_DROPINS) {
        let file = helpers::path(root, path, false)?;
        if let Some(bytes) = helpers::read(root, &file, 0o644, manifest::MOST_UNIT_BYTES)? {
            if bytes != legacy_sysstat().as_bytes() {
                return Err("unexpected legacy sysstat condition".into());
            }
            *slot = true;
        }
    }
    Ok(present)
}

type Units = BTreeMap<String, String>;
fn inspect(root: &Path) -> Result<(Units, Vec<String>, Vec<generated::Variant>), String> {
    if !fs::symlink_metadata(root.join("var/lib/lampos-setup/done")).is_ok_and(|m| m.is_file()) {
        return Err("expected a set-up legacy product".into());
    }
    unit_inventory(root)
}

// At graph staging the setup marker has already moved. Recheck the files
// and links independently of the location of the private stores.
fn unit_inventory(root: &Path) -> Result<(Units, Vec<String>, Vec<generated::Variant>), String> {
    let mut units = catalog::originals(root)?;
    let mut enabled = catalog::enabled(root)?;
    for link in &enabled {
        if let Some((_, name)) = link.split_once('/')
            && !units.contains_key(name)
        {
            return Err(format!("activation link without installed unit {name}"));
        }
    }
    let variants = generated::inspect(root, &mut units, &mut enabled)?;
    if !enabled
        .iter()
        .any(|p| p == "multi-user.target.wants/lampos.target")
    {
        return Err("expected an enabled, set-up legacy product".into());
    }
    Ok((units, enabled, variants))
}

pub(super) fn recheck(root: &Path, approved: &Units, links: &[String]) -> Result<(), String> {
    let (units, enabled, _) = unit_inventory(root)?;
    if units != *approved {
        return Err("installed unit changed".into());
    }
    if enabled != links {
        return Err("installed activation changed".into());
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Inventory {
    Files(Units),
    // Older receipts used one digest over the whole serialized table.
    Legacy(String),
}

fn hashes(units: &Units) -> Units {
    units
        .iter()
        .map(|(name, text)| (name.clone(), manifest::sha256_hex(text.as_bytes())))
        .collect()
}

impl Inventory {
    fn matches(&self, units: &Units) -> Result<bool, String> {
        Ok(match self {
            Self::Files(saved) => *saved == hashes(units),
            Self::Legacy(saved) => {
                *saved
                    == manifest::sha256_hex(
                        &serde_json::to_vec(units).map_err(|_| "cannot encode original units")?,
                    )
            }
        })
    }
}

/// Before staging anything. Persist this with the verified release and previous state.
pub fn capture(root: &Path, state: &State) -> Result<Baseline, String> {
    reviewed(state)?;
    capture_files(root)
}

fn reviewed(state: &State) -> Result<(), String> {
    let old = state.installed.as_ref().ok_or("no installed product")?;
    if !matches!(
        (old.sequence, old.commit.as_str()),
        (21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261")
            | (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d")
    ) {
        return Err("unreviewed migration baseline".into());
    }
    Ok(())
}

fn capture_files(root: &Path) -> Result<Baseline, String> {
    let (approved, enabled, variants) = inspect(root)?;
    let helpers = helpers::Helpers::capture(root)?;
    let (settings, rules) = settings::Settings::capture(root, helpers.installs_hook())?;
    // Such a gateway did not run on the old OS either. It is carried, and
    // the new OS's first round installs what its agent's switches ask for.
    for variant in &variants {
        if generated::needs_entry_points(*variant, &enabled)
            && !helpers.gateway_ready(variant.unit().0)
        {
            super::scope::skip(variant.unit().0, "enabled without its agent's entry points");
        }
    }
    Ok(Baseline {
        enabled,
        variants,
        rules,
        inventory: Inventory::Files(hashes(&approved)),
        add_region_watch: !approved.contains_key("lamp-region.path"),
        settings,
        helpers,
        sdk: Some(sdk::Plan::capture(root)?),
        original_launcher: None,
        harness_units: None,
        late: Some(late::Late::capture(root)?),
        sysstat: Some(sysstat(root)?),
    })
}

// Product Wants= edges can activate units without any enablement link.
// In particular the apps folder helper is static and remains active after exit.
const WANTED: [&str; 5] = [
    "lamp-apps-folders.service",
    "lamp-apps-manage.socket",
    "lamp-control.service",
    "lamp-controls.service",
    "lamp-waking.service",
];

impl Baseline {
    // Include target members: a wants link says nothing about the result
    // of its condition. A manually started gateway may have no link at all.
    fn enabled_units(&self) -> std::collections::BTreeSet<String> {
        self.enabled
            .iter()
            .filter_map(|link| {
                let (_, name) = link.split_once('/')?;
                (name != "lampos.target" && !name.ends_with(".slice")).then(|| name.to_owned())
            })
            .collect()
    }

    pub fn independent(&self) -> std::collections::BTreeSet<String> {
        self.enabled_units()
            .into_iter()
            .chain(WANTED.map(str::to_owned))
            .chain(
                include_str!("../original-units.txt")
                    .lines()
                    .filter_map(|line| line.split_ascii_whitespace().next())
                    .filter(|name| !self.add_region_watch || *name != "lamp-region.path")
                    // A unit the move adds has no activation to replay: its
                    // target starts it.
                    .filter(|name| !catalog::ADDED.contains(name))
                    .filter(|name| {
                        !name.contains('@')
                            && !name.ends_with(".slice")
                            && !matches!(
                                *name,
                                "lampos.target"
                                    | "lamp-selftest.service"
                                    | "lamp-records.service"
                                    | "lamp-region.service"
                            )
                    })
                    .map(str::to_owned),
            )
            .chain(self.variants.iter().map(|v| v.unit().0.to_owned()))
            .collect()
    }

    // Only for cancelling a fenced job before it could publish a unit.
    // No original was retired. Revalidate live files with the same names,
    // and generated profiles. Changed links must still fit the packaged plan.
    pub(super) fn refresh_unpublished(&mut self, root: &Path) -> Result<(), String> {
        let (units, enabled, variants) = inspect(root)?;
        let Inventory::Files(saved) = &self.inventory else {
            return Err("missing pre-publication inventory".into());
        };
        if !saved.keys().eq(units.keys()) || self.variants != variants {
            return Err("installed unit layout changed".into());
        }
        if self.enabled != enabled {
            let generated = variants.iter().map(|v| v.unit()).collect::<Vec<_>>();
            catalog::validate_activation(&enabled, &generated)?;
            // This only updates the verification snapshot. Job::running still
            // determines which services to restart on cancellation.
            self.enabled = enabled;
        }
        self.inventory = Inventory::Files(hashes(&units));
        Ok(())
    }

    pub fn originals(&self, root: &Path) -> Result<Units, String> {
        let (units, enabled, variants) = inspect(root)?;
        if let Some(present) = self.sysstat
            && sysstat(root)? != present
        {
            return Err("legacy sysstat conditions changed".into());
        }
        if self.add_region_watch == units.contains_key("lamp-region.path")
            || !self.inventory.matches(&units)?
            || self.enabled != enabled
            || self.variants != variants
        {
            return Err("installed unit inventory changed".into());
        }
        Ok(units)
    }

    pub(super) fn check_dropins(&self, graph: &Graph<'_>) -> Result<(), String> {
        graph
            .scan_dropins(|path| self.settings.parks(path))
            .map(drop)
    }

    pub fn graph(&self, root: &Path, sequence: u64) -> Result<Graph<'static>, String> {
        let generated = self.variants.iter().map(|v| v.unit()).collect::<Vec<_>>();
        let mut graph = catalog::graph(root, sequence, &self.enabled, &generated)?;
        if self.add_region_watch {
            graph = graph.adding_unit("lamp-region.path")?;
        }
        for old in catalog::ADDED {
            graph = graph.adding_unit(old)?;
        }
        graph.original_links = Some(self.enabled.clone());
        graph.sdk = self.sdk;
        if let Some(present) = self.sysstat {
            graph.track_sysstat(present);
        }
        if let Some(plan) = self.late {
            graph.track_late(plan);
        }
        Ok(graph)
    }

    pub(super) fn check_return_controls(&self, root: &Path) -> Result<(), String> {
        self.settings.check_profile(root)?;
        self.settings.controls_match(root, true)
    }

    pub(super) fn legacy_boot(&self, root: &Path, park: bool) -> Result<(), String> {
        settings::legacy_boot(root, &self.rules, park)
    }

    pub(super) fn publish_boot(&self, root: &Path) -> Result<(), String> {
        self.settings.publish_profile(root)?;
        settings::publish_boot(root)
    }

    pub(super) fn withdraw_profile(&self, root: &Path) -> Result<(), String> {
        self.settings.withdraw_profile(root)
    }

    pub(super) fn withdraw_boot(&self, root: &Path) -> Result<(), String> {
        settings::withdraw_boot(root)
    }

    /// Whether the switch sets the HAT v2 kit's reset stand-in aside, so the
    /// job stops it before [`Self::install`] and starts it again on return.
    pub fn stand_in_aside(&self) -> bool {
        self.settings.stand_in_aside()
    }

    /// After graph.prepare, while both generations are stopped.
    pub fn install(&self, root: &Path, build: &Manifest, next: &mut State) -> Result<(), String> {
        self.settings.install(root, build, next, &self.rules)?;
        self.helpers.install(root, build)
    }

    pub(super) fn save_launcher(&mut self, root: &Path) -> Result<(), String> {
        if self.helpers.harness {
            self.original_launcher = Some(helpers::harness::snapshot(root)?);
        }
        let units = harness_boot::units::snapshot(root)?;
        self.harness_units = (!units.is_empty()).then_some(units);
        Ok(())
    }

    // The store is already at its new name in both directions. Run only
    // after proving the move or before sealing the live reverse inventory.
    pub(super) fn launcher(&self, root: &Path, forward: bool) -> Result<(), String> {
        if self.helpers.harness {
            let original = self
                .original_launcher
                .as_deref()
                .ok_or("missing Harness launcher receipt")?;
            helpers::harness::launcher(root, original, forward)?;
        }
        // A return also looks at units Harness wrote after the switch.
        match &self.harness_units {
            Some(units) => harness_boot::units::switch(root, units, forward)?,
            None if !forward => harness_boot::units::switch(root, &Default::default(), false)?,
            None => (),
        }
        // Train 7.2: every old root inside a moved text file follows the
        // stores, each way, before anything starts on that side.
        // Never a refusal: what isn't rewritten is said, and the pointers
        // at the old names cover it.
        if forward {
            if let Err(why) = texts::switch(root, true) {
                eprintln!("lamp-update: old paths inside moved text files not renamed: {why}");
            }
        } else {
            texts::back(root);
        }
        // Names goal 3 (#9961): each old program folder leads to its new
        // home while moved, and is the old folder again on a return.
        if forward {
            for line in super::program_links::forward(root) {
                eprintln!("lamp-update: {line}");
            }
            Ok(())
        } else {
            super::program_links::back_before_old_starts(root)
        }
    }

    /// Also safe before the first install or after a cut between files.
    pub fn restore(&self, root: &Path, build: &Manifest) -> Result<(), String> {
        self.helpers.restore(root, build)?;
        if let Some(sdk) = self.sdk {
            sdk.restore(root)?;
        }
        self.settings.restore(root, &self.rules)
    }

    /// The way back keeps the old OS as it is on the disk and does not
    /// check it (the owner's rule, #9961): a restored unit, setting, SDK
    /// file or agent helper that differs from what was captured is one skip
    /// line, never a refusal. The person's stores keep their own checks
    /// (the transaction's return).
    pub fn verify_restored(&self, root: &Path) -> Result<(), String> {
        unchecked("units", self.originals(root).map(drop));
        self.verify_settings(root)
    }

    pub(super) fn verify_settings(&self, root: &Path) -> Result<(), String> {
        if let Some(plan) = self.late {
            unchecked("generated units", plan.verify(root));
        }
        unchecked("settings", self.settings.verify(root, &self.rules));
        if let Some(sdk) = self.sdk {
            unchecked("SDK files", sdk.verify_restored(root));
        }
        unchecked("agent helpers", self.helpers.verify_restored(root));
        Ok(())
    }
}

/// One skip line for an old-OS file the way back does not check.
pub(super) fn unchecked(what: &str, checked: Result<(), String>) {
    if checked.is_err() {
        crate::migration::scope::skip(
            &format!("restored {what}"),
            "differs from the capture; the way back is not checked",
        );
    }
}

#[cfg(test)]
pub(in crate::migration) mod tests;
