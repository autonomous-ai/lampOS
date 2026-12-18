//! Collect independent host failures even when a complete Baseline cannot
//! be constructed. Never use a partial inventory as authority for a switch.
use super::*;
use std::collections::BTreeSet;

pub(in crate::migration) fn check_files(
    root: &Path,
    state: Option<&State>,
    errors: &mut Vec<String>,
    planned: &mut BTreeSet<String>,
) -> Option<Baseline> {
    // These build-only slots do not depend on a valid legacy profile,
    // activation graph or store. Leave retired names to Graph, which knows
    // when a Save authorizes a later File at the same path.
    match catalog::rows() {
        Ok(rows) => {
            for &(_, name, _) in &rows {
                let path = format!("{}{name}", crate::install::UNITS);
                if !rows.iter().any(|(old, _, _)| *old == name)
                    && !crate::migration::job::absent(&root.join(path.trim_start_matches('/')))
                {
                    errors.push(format!("occupied migration destination {path}"));
                }
                planned.insert(path);
            }
        }
        Err(why) => errors.push(why),
    }
    if let Some(state) = state
        && let Err(why) = reviewed(state)
    {
        errors.push(why);
    }
    match capture_files(root) {
        Ok(baseline) => {
            installations(
                planned,
                errors,
                Some(&baseline.settings),
                Some(&baseline.helpers),
                baseline.sdk.as_ref(),
            );
            return Some(baseline);
        }
        Err(why) => errors.push(why),
    }
    // Only expand a failed capture. The successful path shares every
    // validation with migration and does not read large inputs twice.
    let mut units = catalog::inspect_originals(root, errors).unwrap_or_else(|why| {
        errors.push(why);
        Units::new()
    });
    let mut links = catalog::enabled(root).unwrap_or_else(|why| {
        errors.push(why);
        Vec::new()
    });
    if !links
        .iter()
        .any(|l| l == "multi-user.target.wants/lampos.target")
    {
        errors.push("expected an enabled, set-up legacy product".into());
    }
    let generated = generated::inspect(root, &mut units, &mut links);
    // Even a failed settings capture can leave enough evidence to check
    // generated units and enablement links. Never return this partial graph.
    if let Ok(variants) = &generated {
        let extra = variants.iter().map(|v| v.unit()).collect::<Vec<_>>();
        match catalog::graph(root, 1, &links, &extra) {
            Ok(graph) => {
                errors.extend(graph.conflicts());
                planned.extend(graph.installed_files());
            }
            Err(why) => errors.push(why),
        }
    }
    let helpers = helpers::Helpers::inspect(root, errors);
    if let (Ok(variants), Ok(helpers)) = (&generated, &helpers) {
        for variant in variants {
            if generated::needs_entry_points(*variant, &links)
                && !helpers.gateway_ready(variant.unit().0)
            {
                super::super::scope::skip(
                    variant.unit().0,
                    "enabled without its agent's entry points",
                );
            }
        }
    }
    errors.extend(settings::check_pair(root).err());
    let hook = helpers.as_ref().is_ok_and(helpers::Helpers::installs_hook);
    let settings = settings::Settings::capture(root, hook);
    if settings.is_err() {
        let result = settings::Settings::inspect_destinations(root, planned, errors);
        errors.extend(result.err());
    }
    let sdk = sdk::Plan::capture(root);
    installations(
        planned,
        errors,
        settings.as_ref().ok().map(|(s, _)| s),
        helpers.as_ref().ok(),
        sdk.as_ref().ok(),
    );
    errors.extend(
        [
            generated.err(),
            helpers.err(),
            settings.err(),
            sdk.err(),
            late::Late::capture(root).err(),
            sysstat(root).err(),
        ]
        .into_iter()
        .flatten(),
    );
    None
}

// Report independent build outputs even when another input prevents a
// complete baseline. Conditional files need their own validated section.
fn installations(
    paths: &mut BTreeSet<String>,
    errors: &mut Vec<String>,
    settings: Option<&settings::Settings>,
    helpers: Option<&helpers::Helpers>,
    sdk: Option<&sdk::Plan>,
) {
    if let Some(settings) = settings {
        match settings.files() {
            Ok(files) => paths.extend(files.into_keys()),
            Err(why) => errors.push(why),
        }
        match settings.generated() {
            Ok(files) => paths.extend(files.into_iter().map(|(name, _)| name.to_owned())),
            Err(why) => errors.push(why),
        }
    }
    if let Some(helpers) = helpers {
        paths.extend(helpers.destinations());
    }
    if matches!(sdk, Some(sdk::Plan::Create { .. })) {
        paths.extend(
            crate::sdk_tree::FILES
                .iter()
                .map(|(name, _)| format!("{}/{name}", crate::sdk_tree::PRODUCT)),
        );
    }
}
