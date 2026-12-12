//! Whether a lost network will open setup's hotspot (`setup/recovery`,
//! `docs/setup.md`, "When the saved network is gone"). `lamp-setup recover`
//! says it while it runs; lamp-cloud reads it for `system.info`'s
//! `recovery` (#3020), so the app names the hotspot only to a lamp that will
//! open one, and setup's own Wi-Fi change reads it to wait for the
//! hotspot's line (#5550). It was a file, `on` in recover's runtime folder,
//! until it moved onto the bus (#10152, "everything talks over topics").
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// What `lamp-setup recover` does with a lost network. A reader that finds it
/// past its lifespan, or none at all, reads no hotspot: recovery stopped,
/// off, or an older setup that never says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRecovery {
    /// A lost network opens setup's hotspot (recovery on, not kept on
    /// trying the saved network, `LAMP_WIFI_KEEP_TRYING`).
    pub hotspot_on_loss: bool,
}

impl SetupRecovery {
    pub const TYPE: &str = "lamp_msgs/SetupRecovery";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "setup/recovery";

    /// The newest replaces the last. At its start and every five seconds
    /// while it runs, and it means nothing after fifteen: a recover that
    /// stopped is soon read as none, as its file went with its unit.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(5))
            .lasting(Duration::from_secs(15))
    }

    /// Whether `message`, `setup/recovery`'s latest, says a lost network opens
    /// the hotspot: an unexpired message that says so; anything else, no.
    pub fn hotspot_in(message: Option<&lamp_bus::Message>) -> bool {
        message
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<Self>().ok())
            .is_some_and(|state| state.hotspot_on_loss)
    }
}

/// Setup's recovery topic.
pub fn setup_recovery_topics() -> Vec<(&'static str, Declaration)> {
    vec![(SetupRecovery::TOPIC, SetupRecovery::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_reads_and_is_declared_and_found() {
        assert_eq!(
            serde_json::from_str::<SetupRecovery>(r#"{"hotspot_on_loss":true}"#).unwrap(),
            SetupRecovery {
                hotspot_on_loss: true
            }
        );
        assert!(crate::declaration_of(SetupRecovery::TOPIC).is_some());
        assert!(!SetupRecovery::hotspot_in(None));
    }
}
