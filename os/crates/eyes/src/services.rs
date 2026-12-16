//! Bus peers of the camera permission and private identity sockets.
use crate::{bus_out, permit::Permit};
use lamp_bus::{Bus, Header, Now, service::Server};
use serde_json::{Value, json};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

pub fn start(permit: Arc<Permit>, who: bool) -> io::Result<Option<Server>> {
    if std::env::var(bus_out::ENVIRONMENT).as_deref() != Ok("on") {
        return Ok(None);
    }
    let bus = Bus::from_environment()?;
    let voice = lamp_msgs::CameraPermit::WRITERS;
    let identity = who
        .then(|| {
            Server::bind_private(
                &bus,
                "eyes/who",
                "lamp_msgs/EyesWho",
                bus_out::SOURCE,
                voice,
            )
        })
        .transpose()?;
    let mut server = Server::bind(
        &bus,
        "eyes/permit",
        "lamp_msgs/EyesPermit",
        bus_out::SOURCE,
        voice,
    )?;
    std::thread::Builder::new()
        .name("bus-permit".into())
        .spawn(move || {
            while let Ok(call) = server.recv(Duration::from_secs(1)) {
                let Some(call) = call else { continue };
                let result = permission(&permit, &call.body, &call.header, &bus.now());
                let _ = server.reply(call, result);
            }
        })?;
    Ok(identity)
}

fn permission(
    permit: &Permit,
    body: &Value,
    header: &Header,
    now: &Now<'_>,
) -> Result<Value, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Grant {
        #[serde(alias = "camera")]
        allowed: bool,
        close_receipt: Option<u64>,
    }
    let Grant {
        allowed,
        close_receipt,
    } = serde_json::from_value(body.clone()).map_err(|_| "bad_request")?;
    if allowed && close_receipt.is_some() {
        return Err("bad_request".into());
    }
    if !permit.apply(
        lamp_msgs::CameraPermit {
            allowed,
            close_receipt,
        },
        header,
        now,
        Instant::now(),
    ) {
        return Err("stale".into());
    }
    Ok(json!({"accepted":true}))
}

pub fn identity(known: Option<&(String, f32, Instant)>, fresh: Duration) -> Value {
    match known.filter(|known| known.2.elapsed() < fresh) {
        Some((name, likeness, _)) => json!({"who": name,"likeness":likeness}),
        None => json!({"who":null}),
    }
}

/// Only the camera loop owns recognition state. Never wait for a caller here.
pub fn poll(
    server: &mut Server,
    permit: &Permit,
    known: Option<&(String, f32, Instant)>,
    fresh: Duration,
) {
    respond(server, permit, known, fresh, Duration::ZERO);
}

fn respond(
    server: &mut Server,
    permit: &Permit,
    known: Option<&(String, f32, Instant)>,
    fresh: Duration,
    wait: Duration,
) {
    if let Ok(Some(call)) = server.recv(wait) {
        let answer = if call.body == json!({"who":true}) {
            Ok(identity(known.filter(|_| permit.holds()), fresh))
        } else {
            Err("bad_request".into())
        };
        let _ = server.reply(call, answer);
        server.clear_replies();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_bus::service::{Caller, Client};
    use lamp_msgs::CameraPermit;
    const WAIT: Duration = Duration::from_secs(2);
    fn voice() -> Caller {
        Caller {
            uid: 0,
            pid: 1,
            unit: Some("lamp-voice.service".into()),
        }
    }

    #[test]
    fn a_queued_grant_cannot_undo_a_newer_topic_close() {
        let permit = Permit::default();
        let now = Now {
            unix_ms: 5000,
            monotonic_us: 5_000_000,
            boot_id: Some("boot"),
        };
        let mut header = Header {
            topic: CameraPermit::TOPIC.into(),
            kind: lamp_bus::Kind::Latest,
            enc: lamp_bus::JSON.into(),
            type_name: Some(CameraPermit::TYPE.into()),
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: 4_999_999,
            at_unix_ms: 4999,
            expires_ms: Some(2000),
            clock: Some("boot".into()),
        };
        permit.apply(
            CameraPermit {
                allowed: false,
                close_receipt: None,
            },
            &header,
            &now,
            Instant::now(),
        );
        header.at_us -= 100;
        assert!(permission(&permit, &json!({"camera":true}), &header, &now).is_err());
        assert!(!permit.holds());
        header.at_us = now.monotonic_us;
        assert!(permission(&permit, &json!({"camera":true,"uid":0}), &header, &now).is_err());
        assert!(
            permission(
                &permit,
                &json!({"allowed":true,"close_receipt":7}),
                &header,
                &now
            )
            .is_err()
        );
        assert!(permission(&permit, &json!({"allowed":true}), &header, &now).is_ok());
        assert!(permit.holds());
    }

    #[test]
    fn only_a_live_permission_returns_the_private_match_even_on_retry() {
        let path = format!("/tmp/eye-svc-{}", std::process::id());
        let bus = Bus::new(&path).unwrap().boot_id(Some("this-boot"));
        let mut who = Server::bind_private_for_test(
            &bus,
            "eyes/who",
            "lamp_msgs/EyesWho",
            "eyes",
            CameraPermit::WRITERS,
            voice(),
        )
        .unwrap();
        let mut client =
            Client::new_private(&bus, "eyes/who", "lamp_msgs/EyesWho", "voice").unwrap();
        let mut server = Server::bind_for_test(
            &bus,
            "eyes/permit",
            "lamp_msgs/EyesPermit",
            "eyes",
            CameraPermit::WRITERS,
            voice(),
        )
        .unwrap();
        let mut grants = Client::new(&bus, "eyes/permit", "lamp_msgs/EyesPermit", "voice").unwrap();
        let p = Permit::default();
        let known = ("Ada".to_string(), 0.75, Instant::now());
        let started = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for open in [true, false] {
                    let call = server.recv(WAIT).unwrap().unwrap();
                    let result = permission(&p, &call.body, &call.header, &bus.now());
                    server.reply(call, result).unwrap();
                    assert_eq!(p.holds(), open);
                    respond(&mut who, &p, Some(&known), Duration::from_secs(3), WAIT);
                }
            });
            grants.call("open", &json!({"camera":true}), WAIT).unwrap();
            assert_eq!(
                client.call("match", &json!({"who":true}), WAIT).unwrap(),
                json!({"who":"Ada","likeness":0.75})
            );
            let first = started.elapsed();
            let repeated = Instant::now();
            grants
                .call("close", &json!({"allowed":false,"close_receipt":7}), WAIT)
                .unwrap();
            assert_eq!(
                client.call("match", &json!({"who":true}), WAIT).unwrap(),
                json!({"who":null})
            );
            eprintln!(
                "permit and private lookup: first {first:?}, repeat {:?}",
                repeated.elapsed()
            );
        });
        assert_eq!(p.receipts_asked(), vec![7]);
        drop((who, client, server, grants));
        std::fs::remove_dir_all(path).unwrap();
    }
}
