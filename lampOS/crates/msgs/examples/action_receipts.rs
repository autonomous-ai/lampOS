//! Read-only, bounded audit for #9145. No command is sent, and no payload,
//! error text, caller label or argument supplied by a publisher is printed.
use lamp_bus::{Bus, Message, Subscriber};
use lamp_msgs::{ActionDone, ActionOutcome, ActionServer};
use serde_json::json;
use std::{
    io,
    time::{Duration, Instant},
};

const SERVERS: [ActionServer; 6] = [
    ActionServer::Actions,
    ActionServer::BodyMood,
    ActionServer::BodyGaze,
    ActionServer::Tasks,
    ActionServer::Say,
    ActionServer::Control,
];

#[derive(Default)]
struct Audit {
    valid: u64,
    invalid: u64,
    gaps: u64,
    malformed_wire: u64,
    wrong_type: u64,
    expired: u64,
    repeated: u64,
    servers: [[u64; 3]; 6],
}

impl Audit {
    fn transport(&mut self, input: &Subscriber) {
        // Typed subscription rejects some traffic before returning a Message.
        // Keep those counters too; filtering is not evidence of clean traffic.
        self.malformed_wire = input.malformed();
        self.wrong_type = input.wrong_type();
        self.expired = input.expired();
        self.repeated = input.repeated();
    }

    fn observe(&mut self, message: &Message) {
        self.gaps = self.gaps.saturating_add(message.gap);
        let checked = ActionDone::from_message(message).ok().filter(|receipt| {
            // Unlike the forward-compatible runtime reader, a qualification
            // audit rejects every extra field, including synthetic canaries.
            message.json().ok() == serde_json::to_value(receipt).ok()
        });
        let Some(receipt) = checked else {
            self.invalid = self.invalid.saturating_add(1);
            return;
        };
        self.valid = self.valid.saturating_add(1);
        let server = SERVERS
            .iter()
            .position(|s| *s == receipt.server)
            .expect("finite server");
        let outcome = match receipt.outcome {
            ActionOutcome::Done => 0,
            ActionOutcome::Refused => 1,
            ActionOutcome::Failed => 2,
        };
        self.servers[server][outcome] = self.servers[server][outcome].saturating_add(1);
    }

    fn summary(&self, elapsed: Duration) -> serde_json::Value {
        let servers: Vec<_> = SERVERS.iter().zip(self.servers).map(|(server, n)| {
            json!({"server": server.source(), "done": n[0], "refused": n[1], "failed": n[2]})
        }).collect();
        json!({"elapsed_s": elapsed.as_secs_f64(), "valid": self.valid,
            "invalid": self.invalid, "bus_gaps": self.gaps, "servers": servers,
            "malformed_wire": self.malformed_wire, "wrong_type": self.wrong_type,
            "expired": self.expired, "repeated": self.repeated})
    }

    fn passed(&self) -> bool {
        self.invalid == 0
            && self.gaps == 0
            && self.malformed_wire == 0
            && self.wrong_type == 0
            && self.expired == 0
            && self.repeated == 0
            && self.servers.iter().all(|n| n.iter().sum::<u64>() > 0)
    }
}

fn run() -> io::Result<bool> {
    let mut args = std::env::args().skip(1);
    let mut root = None;
    let mut seconds = 3600;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => {
                root = Some(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            }
            "--seconds" => seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
    }
    if seconds == 0 || seconds > 3600 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let bus = match root {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let mut input = bus.subscribe_typed(ActionDone::TOPIC, "action_check", ActionDone::TYPE)?;
    let started = Instant::now();
    let deadline = started + Duration::from_secs(seconds);
    let mut audit = Audit::default();
    while Instant::now() < deadline {
        if let Some(message) = input.recv_with_deadline(Duration::from_millis(100), deadline)? {
            audit.observe(&message);
        }
    }
    audit.transport(&input);
    println!("{}", audit.summary(started.elapsed()));
    // An empty hour or incomplete socket coverage is not a pass.
    Ok(audit.passed())
}

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(_) => {
            eprintln!(
                "action_receipts: audit unavailable; use [--root ABSOLUTE_PATH] [--seconds 1..3600]"
            );
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_incomplete_coverage_fail_and_all_server_outcomes_are_counted() {
        let mut audit = Audit::default();
        assert!(!audit.passed());
        assert_eq!(audit.summary(Duration::ZERO)["valid"], 0);
        let operations = ["volume_to", "mood", "gaze", "status", "text", "hello"];
        for (index, (server, operation)) in SERVERS.into_iter().zip(operations).enumerate() {
            assert!(!audit.passed());
            for outcome in [
                ActionOutcome::Done,
                ActionOutcome::Refused,
                ActionOutcome::Failed,
            ] {
                let receipt = ActionDone {
                    server,
                    caller: lamp_msgs::ActionCaller::Voice,
                    operation: operation.into(),
                    outcome,
                    reason: (outcome != ActionOutcome::Done)
                        .then_some(lamp_msgs::ActionReason::Unavailable),
                    elapsed_us: 1,
                    request_id: 1,
                };
                let mut message = message();
                message.header.source = server.source().into();
                message.payload = serde_json::to_vec(&receipt).unwrap();
                audit.observe(&message);
            }
            assert_eq!(audit.servers[index], [1, 1, 1]);
        }
        assert_eq!((audit.valid, audit.invalid, audit.gaps), (18, 0, 0));
        assert!(audit.passed());
        for counter in [
            "invalid",
            "gaps",
            "malformed",
            "wrong_type",
            "expired",
            "repeated",
        ] {
            let mut failed = Audit {
                servers: [[1, 0, 0]; 6],
                ..Audit::default()
            };
            match counter {
                "invalid" => failed.invalid = 1,
                "gaps" => failed.gaps = 1,
                "malformed" => failed.malformed_wire = 1,
                "wrong_type" => failed.wrong_type = 1,
                "expired" => failed.expired = 1,
                "repeated" => failed.repeated = 1,
                _ => unreachable!(),
            }
            assert!(!failed.passed(), "{counter}");
        }
    }

    fn message() -> Message {
        Message {
            header: serde_json::from_value(json!({"topic":"actions/done","kind":"event",
                "enc":"json","type":"lamp_msgs/ActionDone","source":"actions",
                "boot":"0123456789abcdef","seq":1,"at_us":2,"at_unix_ms":3})).unwrap(),
            payload: br#"{"server":"actions","caller":"voice","operation":"volume_to","outcome":"done","elapsed_us":410,"request_id":1}"#.to_vec(),
            gap: 0, publisher_restarted: false, expired: false,
        }
    }

    #[test]
    fn audit_rejects_content_even_in_unknown_fields_and_never_prints_it() {
        let mut audit = Audit::default();
        audit.observe(&message());
        assert_eq!(audit.valid, 1);
        for field in ["private_extra", "operation", "caller", "reason"] {
            let mut message = message();
            let mut payload = message.json().unwrap();
            payload[field] = "private_canary".into();
            message.payload = serde_json::to_vec(&payload).unwrap();
            audit.observe(&message);
        }
        assert_eq!(audit.invalid, 4);
        assert!(
            !audit
                .summary(Duration::from_secs(1))
                .to_string()
                .contains("private_canary")
        );
    }

    #[test]
    fn invalid_source_oversize_and_delivery_gaps_remain_visible_without_content() {
        let mut audit = Audit::default();
        let mut message = message();
        message.header.source = "private_canary".into();
        message.gap = 3;
        audit.observe(&message);
        message.payload = vec![b'x'; ActionDone::MAX_BYTES + 1];
        audit.observe(&message);
        assert_eq!(audit.invalid, 2);
        assert_eq!(audit.gaps, 6);
        assert!(
            !audit
                .summary(Duration::ZERO)
                .to_string()
                .contains("private_canary")
        );
    }

    #[test]
    fn typed_subscription_cannot_hide_wrong_type_traffic_from_the_audit() {
        let root = std::path::PathBuf::from(format!("/tmp/ad-audit-{}", std::process::id()));
        let bus = Bus::new(&root).unwrap();
        let mut input = bus
            .subscribe_typed(ActionDone::TOPIC, "audit", ActionDone::TYPE)
            .unwrap();
        // The bus passes legacy untyped traffic to its reader. Exercise an
        // explicitly wrong declared type, which it discards and counts.
        let wrong = lamp_bus::Declaration::new("lamp_msgs/OtherType", 1, lamp_bus::Kind::Event);
        let mut publisher = bus
            .publisher_declared(ActionDone::TOPIC, &wrong, "bad")
            .unwrap();
        publisher
            .publish_json(0, &json!({"private": "private_canary"}))
            .unwrap();
        let deadline = Instant::now() + Duration::from_millis(100);
        assert!(
            input
                .recv_with_deadline(Duration::from_secs(5), deadline)
                .unwrap()
                .is_none()
        );
        let mut audit = Audit {
            servers: [[1, 0, 0]; 6],
            ..Audit::default()
        };
        assert!(audit.passed());
        audit.transport(&input);
        assert_eq!(audit.wrong_type, 1);
        assert!(!audit.passed());
        assert!(
            !audit
                .summary(Duration::ZERO)
                .to_string()
                .contains("private_canary")
        );
        drop(input);
        drop(publisher);
        std::fs::remove_dir_all(root).unwrap();
    }
}
