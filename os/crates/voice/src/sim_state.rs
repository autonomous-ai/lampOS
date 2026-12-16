//! Where a `sim-paths` build keeps what a lamp keeps in its own `/var/lib/lampOS/voice` (the speech cache, the day's
//! tally): a simulated lamp on a developer's computer may not write there (a Mac: "Permission denied"). A product build
//! never reads the variable.

use std::path::{Path, PathBuf};

/// The simulated lamp's folder for the voice's state, absolute.
pub const ENVIRONMENT: &str = "LAMP_SIM_STATE_DIR";

/// The product's state folder, whose place [`ENVIRONMENT`] takes.
const PRODUCT: &str = "/var/lib/lampOS/voice";

/// `product`, a folder under [`PRODUCT`], or the same folder of the simulated lamp's state in a `sim-paths` build.
pub fn folder(product: &str) -> PathBuf {
    under(root().as_deref(), product)
}

fn under(root: Option<&Path>, product: &str) -> PathBuf {
    match (root, Path::new(product).strip_prefix(PRODUCT)) {
        (Some(root), Ok(rest)) if root.is_absolute() => root.join(rest),
        _ => PathBuf::from(product),
    }
}

#[cfg(feature = "sim-paths")]
fn root() -> Option<PathBuf> {
    std::env::var_os(ENVIRONMENT).map(PathBuf::from)
}

#[cfg(not(feature = "sim-paths"))]
fn root() -> Option<PathBuf> {
    None
}

/// What a worker's cleared environment gets: [`ENVIRONMENT`] as it is, in a `sim-paths` build only.
pub fn passed_on() -> Vec<(&'static str, PathBuf)> {
    root().map(|root| (ENVIRONMENT, root)).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_absolute_root_takes_a_state_folders_place() {
        let tally = "/var/lib/lampOS/voice/day-tally";
        assert_eq!(
            under(Some(Path::new("/sim/voice-state")), tally),
            Path::new("/sim/voice-state/day-tally")
        );
        for root in [None, Some(Path::new("voice-state"))] {
            assert_eq!(under(root, tally), Path::new(tally));
        }
        assert_eq!(
            under(Some(Path::new("/sim")), "/etc/x"),
            Path::new("/etc/x")
        );
    }
}
