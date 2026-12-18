//! Each answer's wait told on the bus (`voice/turn_time`, #6256 F8): the
//! same milliseconds the trace's `answer_first_audio` records as
//! `after_decision_ms`, for `pai-cloud`'s opt-in report counters. A number
//! only. Publication requires an explicit bus.
use pai_msgs::VoiceTurnTime;

pub struct TurnTimeOut(Option<pai_bus::Publisher>);

impl TurnTimeOut {
    /// The voice starts without a publisher.
    pub fn from_environment() -> Self {
        Self(None)
    }

    /// On `bus`; off when the topic can't be declared.
    pub fn on(bus: &pai_bus::Bus) -> Self {
        Self(
            bus.publisher_declared(
                VoiceTurnTime::TOPIC,
                &VoiceTurnTime::declaration(),
                crate::bus_out::SOURCE,
            )
            .ok(),
        )
    }

    /// An answer's first audio came `after_ms` after the end of speech was
    /// decided.
    pub fn told(&mut self, after_ms: u64) {
        if let Some(out) = self.0.as_mut() {
            crate::bus_out::loud(
                out.publish_json(pai_ipc::monotonic_us(), &VoiceTurnTime { after_ms }),
                out.topic(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_answers_wait_reaches_a_reader_and_off_says_nothing() {
        let root = std::env::temp_dir().join(format!("lvtt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = pai_bus::Bus::new(&root).unwrap();
        let mut taking = bus
            .subscribe_typed(VoiceTurnTime::TOPIC, "cloud", VoiceTurnTime::TYPE)
            .unwrap();
        TurnTimeOut::on(&bus).told(1_240);
        let message = taking.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(
            message.parse::<VoiceTurnTime>().unwrap(),
            VoiceTurnTime { after_ms: 1_240 }
        );
        TurnTimeOut(None).told(900);
        assert!(taking.recv(Duration::from_millis(50)).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
