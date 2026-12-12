//! Whether lamp-peek runs in monitor mode (`peek/monitor`, #9211): the voice
//! and lamp-tasks hand a turn's words to lamp-peek's own socket only while it
//! does, and lamp-tasks reads its tasks' steps only then. Only the mode goes
//! on the bus: the words never do (`lamp_ipc::monitor`). It was a file,
//! `monitor` in lamp-peek's runtime folder, until it moved onto the bus
//! (#10152, "everything talks over topics").
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// lamp-peek's mode. Past its lifespan, or none at all, is no monitor mode:
/// lamp-peek stopped, or an older one that never says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeekMonitor {
    pub on: bool,
}

impl PeekMonitor {
    pub const TYPE: &str = "lamp_msgs/PeekMonitor";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "peek/monitor";

    /// The newest replaces the last. At lamp-peek's start and every five
    /// seconds while it runs, and it means nothing after fifteen.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(5))
            .lasting(Duration::from_secs(15))
    }

    /// Whether `message`, `peek/monitor`'s latest, says monitor mode is on: an
    /// unexpired message that says so; anything else, no.
    pub fn on_in(message: Option<&lamp_bus::Message>) -> bool {
        message
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<Self>().ok())
            .is_some_and(|mode| mode.on)
    }
}

/// lamp-peek's mode topic.
pub fn peek_monitor_topics() -> Vec<(&'static str, Declaration)> {
    vec![(PeekMonitor::TOPIC, PeekMonitor::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_reads_and_is_declared_and_found() {
        assert_eq!(
            serde_json::from_str::<PeekMonitor>(r#"{"on":true}"#).unwrap(),
            PeekMonitor { on: true }
        );
        assert!(crate::declaration_of(PeekMonitor::TOPIC).is_some());
        assert!(!PeekMonitor::on_in(None));
    }
}
