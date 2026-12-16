//! Private service for the same one-line protocol as lamp-skills asked.
use lamp_bus::{
    Bus,
    service::{Server, Writer},
};
use lamp_skills::package::{ASKED_MOST, Asker};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    time::Duration,
};

const NAME: &str = "skills/manage";
const TYPE: &str = "lamp_msgs/SkillsManage";
const CONTROL: &str = "lamp-control.service";
const CLOUD: &str = "lamp-cloud.service";
const VOICE: &str = "lamp-voice.service";
const BRIDGE: &str = "lamp-bridge.service";

fn writers() -> [Writer; 4] {
    [
        Writer::new(CLOUD, "lampos"),
        Writer::new(VOICE, "root"),
        Writer::new(CONTROL, "lampos"),
        Writer::new(BRIDGE, "lampos"),
    ]
}

type Answer<'a> = dyn Fn(Asker, &mut dyn Read, &mut dyn Write) -> io::Result<bool> + 'a;

pub(super) fn serve(
    answer: impl Fn(Asker, &mut dyn Read, &mut dyn Write) -> io::Result<bool>,
) -> io::Result<()> {
    let bus = Bus::from_environment()?;
    let mut server = Server::bind_private(&bus, NAME, TYPE, "skills", &writers())?;
    loop {
        if let Some(request) = server.recv(Duration::from_secs(30))? {
            let result = handle(request.caller.unit.as_deref(), &request.body, &answer);
            // A disconnected caller must not stop the service or lose its replay cache.
            if let Err(error) = server.reply(request, result) {
                eprintln!("skills: reply lost: {}", error.kind());
            }
        }
    }
}

fn handle(unit: Option<&str>, body: &Value, answer: &Answer<'_>) -> Result<Value, String> {
    let asker = match unit {
        Some(CLOUD) => Asker::App,
        Some(CONTROL) => Asker::Control,
        Some(VOICE) => Asker::Voice,
        Some(BRIDGE) => Asker::Bridge,
        _ => return Err("not allowed".into()),
    };
    let line = body.to_string();
    if line.len() as u64 > ASKED_MOST {
        return Err("request too large".into());
    }
    let mut output = Vec::new();
    // Both a domain refusal and a successful request have a JSON answer.
    answer(asker, &mut line.as_bytes(), &mut output).map_err(|_| "helper failed")?;
    serde_json::from_slice(&output).map_err(|_| "invalid helper reply".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn verified_unit_alone_sets_the_role_and_refusals_keep_their_shape() {
        for (unit, role) in [
            (CLOUD, Asker::App),
            (VOICE, Asker::Voice),
            (BRIDGE, Asker::Bridge),
            (CONTROL, Asker::Control),
        ] {
            let asked = json!({"asker":"Any"});
            let reply = handle(Some(unit), &asked, &|asker, input, output| {
                assert_eq!(asker, role);
                assert_eq!(serde_json::from_reader::<_, Value>(input)?, asked);
                writeln!(output, "{}", json!({"refused":"no"}))?;
                Ok(false)
            })
            .unwrap();
            assert_eq!(reply, json!({"refused":"no"}));
        }
    }

    #[test]
    fn no_dispatch_for_unknown_unit_or_oversize_request() {
        let never = |_: Asker, _: &mut dyn Read, _: &mut dyn Write| unreachable!();
        assert!(handle(None, &json!({}), &never).is_err());
        assert!(handle(Some("lamp-other.service"), &json!({}), &never).is_err());
        assert!(
            handle(
                Some(CLOUD),
                &json!({"install":"a".repeat(ASKED_MOST as usize)}),
                &never
            )
            .is_err()
        );
    }
}
