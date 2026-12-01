use super::*;
use lamp_msgs::{ActionDone, ActionOutcome, ActionReason, ActionServer};

struct Sound(u8, Option<UnixStream>);
impl Mixer for Sound {
    fn get(&mut self) -> io::Result<u8> {
        Ok(self.0)
    }
    fn set(&mut self, level: u8) -> io::Result<()> {
        self.0 = level;
        drop(self.1.take());
        Ok(())
    }
}
struct NoLight;
impl Light for NoLight {
    fn there(&mut self) -> bool {
        false
    }
    fn shown(&mut self) -> Option<lamp_msgs::Light> {
        None
    }
    fn ask(&mut self, _: &lamp_msgs::Light) -> bool {
        false
    }
}

#[test]
fn socket_call_answers_once_then_reports_without_private_input() {
    let root = std::path::PathBuf::from(format!(
        "/tmp/aa-{}-{}",
        std::process::id(),
        lamp_ipc::monotonic_us()
    ));
    let bus = lamp_bus::Bus::new(&root).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "t", ActionDone::TYPE)
        .unwrap();
    let reports = lamp_ipc::actions_done::Reporter::new(&bus, ActionServer::Actions).unwrap();
    for (id, request, state, reason) in [
        (1, b"{\"op\":\"call\",\"name\":\"volume_up\",\"args\":{}}\n".as_slice(), ActionOutcome::Done, None),
        (2, b"{\"op\":\"call\",\"name\":\"private_appointment_words\",\"args\":{\"text\":\"private_person\"}}\n".as_slice(), ActionOutcome::Refused, Some(ActionReason::UnknownOperation)),
        (3, b"private_malformed_request\n".as_slice(), ActionOutcome::Refused, Some(ActionReason::BadRequest)),
    ] {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(request).unwrap();
        let mut executive = Executive { sound: Some(crate::sound::Volume::new(Sound(50, None), 100)), light: None::<NoLight>, short: false };
        answer(server, &mut executive, None, None, None, &Instant::now, &reports);
        let mut line = String::new();
        BufReader::new(client).read_line(&mut line).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["ok"], state == ActionOutcome::Done);
        let wire = input.recv(Duration::from_secs(2)).unwrap().unwrap();
        let event = ActionDone::from_message(&wire).unwrap();
        assert_eq!(event.request_id, id);
        assert_eq!(event.outcome, state);
        assert_eq!(event.reason, reason);
        assert!(!String::from_utf8_lossy(&wire.payload).contains("private"));
        assert!(input.recv(Duration::from_millis(25)).unwrap().is_none());
    }
    // Mutation can succeed before the final write fails. The receipt
    // must describe that failure, without claiming the action rolled back.
    // Close the caller during the mutation, after socket setup and parsing.
    let (mut client, server) = UnixStream::pair().unwrap();
    client
        .write_all(b"{\"op\":\"call\",\"name\":\"volume_up\",\"args\":{}}\n")
        .unwrap();
    let mut executive = Executive {
        sound: Some(crate::sound::Volume::new(Sound(50, Some(client)), 100)),
        light: None::<NoLight>,
        short: false,
    };
    answer(
        server,
        &mut executive,
        None,
        None,
        None,
        &Instant::now,
        &reports,
    );
    let wire = input.recv(Duration::from_secs(2)).unwrap().unwrap();
    let event = ActionDone::from_message(&wire).unwrap();
    assert_eq!(executive.sound.as_ref().unwrap().observed(), Some(70));
    assert_eq!(event.request_id, 4);
    assert_eq!(event.operation, "volume_up");
    assert_eq!(event.outcome, ActionOutcome::Failed);
    assert_eq!(event.reason, Some(ActionReason::Io));
    assert!(input.recv(Duration::from_millis(25)).unwrap().is_none());
    drop(input);
    drop(reports);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owner_effect_survives_reply_failure_beside_unchanged_legacy_receipt() {
    use lamp_msgs::{ActionCapability, ActionDoneV2, ActionEffectResult, VolumeDirection};
    let root = tempfile::Builder::new()
        .prefix("avr-")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = lamp_bus::Bus::new(root.path()).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "t", ActionDone::TYPE)
        .unwrap();
    let receipts = lamp_ipc::actions_done::Reporter::new(&bus, ActionServer::Actions).unwrap();
    let evidence = lamp_ipc::action_evidence::Reporter::new(
        &bus,
        ActionServer::Actions,
        &[ActionCapability::Volume],
    )
    .unwrap();
    let (mut client, server) = UnixStream::pair().unwrap();
    client
        .write_all(b"{\"op\":\"call\",\"name\":\"volume_up\",\"args\":{}}\n")
        .unwrap();
    let mut executive = Executive {
        sound: Some(crate::sound::Volume::new(Sound(50, Some(client)), 100).reporting(evidence)),
        light: None::<NoLight>,
        short: false,
    };
    answer(
        server,
        &mut executive,
        None,
        None,
        None,
        &Instant::now,
        &receipts,
    );
    let mut seen_receipt = false;
    let mut seen_effect = false;
    for _ in 0..2 {
        let wire = input.recv(Duration::from_secs(2)).unwrap().unwrap();
        match ActionDoneV2::from_message(&wire).unwrap() {
            ActionDoneV2::Receipt(receipt) => {
                assert!(!seen_receipt);
                seen_receipt = true;
                assert_eq!(receipt.request_id, 1);
                assert_eq!(receipt.operation, "volume_up");
                assert_eq!(receipt.outcome, ActionOutcome::Failed);
                assert_eq!(receipt.reason, Some(ActionReason::Io));
                assert!(
                    serde_json::from_slice::<Value>(&wire.payload)
                        .unwrap()
                        .get("v2")
                        .is_none()
                );
            }
            ActionDoneV2::Observation(observation) => {
                assert!(!seen_effect);
                seen_effect = true;
                assert_eq!(
                    observation.v2.effect.effect_result,
                    ActionEffectResult::Applied
                );
                assert_eq!(observation.v2.effect.volume_direction, VolumeDirection::Up);
            }
        }
    }
    assert!(seen_receipt && seen_effect);
    assert!(input.recv(Duration::from_millis(25)).unwrap().is_none());
}

#[test]
fn owner_effect_survives_apps_additional_level_read_failure() {
    use lamp_msgs::{ActionCapability, ActionDoneV2, ActionEffectResult, VolumeDirection};
    struct ThirdReadFails {
        raw: u8,
        reads: u8,
    }
    impl Mixer for ThirdReadFails {
        fn get(&mut self) -> io::Result<u8> {
            self.reads += 1;
            if self.reads == 3 {
                Err(io::Error::other("app read failed"))
            } else {
                Ok(self.raw)
            }
        }
        fn set(&mut self, raw: u8) -> io::Result<()> {
            self.raw = raw;
            Ok(())
        }
    }
    let root = tempfile::Builder::new()
        .prefix("ava-")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = lamp_bus::Bus::new(root.path()).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "t", ActionDone::TYPE)
        .unwrap();
    let reporter = lamp_ipc::action_evidence::Reporter::new(
        &bus,
        ActionServer::Actions,
        &[ActionCapability::Volume],
    )
    .unwrap();
    let mut executive = Executive {
        sound: Some(
            crate::sound::Volume::new(ThirdReadFails { raw: 50, reads: 0 }, 100)
                .reporting(reporter),
        ),
        light: None::<NoLight>,
        short: false,
    };
    let response = executive
        .app_call("volume_step", &serde_json::json!({"step":"up"}))
        .unwrap();
    assert_eq!(response["ok"], false);
    assert_eq!(executive.sound.as_ref().unwrap().observed(), None);
    let wire = input.recv(Duration::from_secs(2)).unwrap().unwrap();
    let ActionDoneV2::Observation(observation) = ActionDoneV2::from_message(&wire).unwrap() else {
        panic!("owner effect")
    };
    assert_eq!(
        observation.v2.effect.effect_result,
        ActionEffectResult::Applied
    );
    assert_eq!(observation.v2.effect.volume_direction, VolumeDirection::Up);
    assert!(input.recv(Duration::from_millis(25)).unwrap().is_none());
}
