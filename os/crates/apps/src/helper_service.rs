//! Bus sibling of the systemd connection handler. The library authenticates
//! the unit and uid. Only control may use the paired computer's verbs.
use super::{Layout, MOST_LINE, Running, SkillsFolder, manage, owner_uid};
use lamp_bus::{
    Bus,
    service::{Server, Writer},
};
use serde_json::{Value, json};
use std::{io, time::Duration};

const NAME: &str = "apps/manage";
const TYPE: &str = "lamp_msgs/AppsManage";
const CONTROL: &str = "lamp-control.service";
const CLOUD: &str = "lamp-cloud.service";
const VOICE: &str = "lamp-voice.service";

fn writers() -> [Writer; 3] {
    [
        Writer::new(CLOUD, "lampos"),
        Writer::new(VOICE, "root"),
        Writer::new(CONTROL, "lampos"),
    ]
}

pub(super) fn serve(layout: &Layout, skills: &mut SkillsFolder) -> io::Result<()> {
    let bus = Bus::from_environment()?;
    let mut server = Server::bind_private(&bus, NAME, TYPE, "apps_manage", &writers())?;
    loop {
        if let Some(request) = server.recv(Duration::from_secs(30))? {
            let result = handle(
                layout,
                skills,
                request.caller.unit.as_deref(),
                &request.body,
            );
            // A disconnected caller must not stop the service or lose its replay cache.
            if let Err(error) = server.reply(request, result) {
                eprintln!("apps: reply lost: {}", error.kind());
            }
        }
    }
}

fn handle(
    layout: &Layout,
    skills: &mut SkillsFolder,
    unit: Option<&str>,
    body: &Value,
) -> Result<Value, String> {
    let door = match unit {
        Some(CONTROL) => true,
        Some(CLOUD | VOICE) => false,
        _ => return Err("not allowed".into()),
    };
    let line = body.to_string();
    if line.len() as u64 > MOST_LINE {
        return Err("request too large".into());
    }
    let Ok(_alive) = Running::shared(&layout.state, Duration::from_secs(4)) else {
        return Ok(json!({"refused":lamp_apps::lock::BUSY}));
    };
    Ok(manage(layout, skills, owner_uid(), door, &line)
        .unwrap_or_else(|why| json!({"refused":why})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_not_a_paired_computer_verb() {
        let temp = tempfile::tempdir().unwrap();
        let layout = Layout::under(temp.path());
        let mut skills = SkillsFolder {
            skills: temp.path().join("skills"),
        };
        let mut ask = |unit, body: Value| handle(&layout, &mut skills, unit, &body);
        let list = json!({"list":{}});
        for unit in [CLOUD, VOICE] {
            assert_eq!(
                ask(Some(unit), list.clone()).unwrap(),
                json!({"ok":{"apps":[]}})
            );
        }
        assert!(ask(Some(CONTROL), list.clone()).unwrap()["refused"].is_string());
        assert!(ask(None, list).is_err());
        assert!(ask(Some(CLOUD), json!({"start":"x".repeat(MOST_LINE as usize)})).is_err());
    }

    #[test]
    fn private_list_round_trip_from_voice() {
        use lamp_bus::service::{Caller, Client};
        let temp = tempfile::Builder::new()
            .prefix("am")
            .tempdir_in("/tmp")
            .unwrap();
        let bus = Bus::new(temp.path().join("b")).unwrap();
        let caller = Caller {
            pid: std::process::id(),
            uid: 0,
            unit: Some(VOICE.into()),
        };
        let mut server =
            Server::bind_private_for_test(&bus, NAME, TYPE, "apps_manage", &writers(), caller)
                .unwrap();
        let mut client = Client::new_private(&bus, NAME, TYPE, "voice").unwrap();
        let timeout = Duration::from_secs(3);
        std::thread::scope(|scope| {
            let reply = scope.spawn(move || client.call("list-1", &json!({"list":{}}), timeout));
            let request = server.recv(timeout).unwrap().expect("private request");
            let layout = Layout::under(temp.path());
            let mut skills = SkillsFolder {
                skills: temp.path().join("skills"),
            };
            let result = handle(
                &layout,
                &mut skills,
                request.caller.unit.as_deref(),
                &request.body,
            );
            server.reply(request, result).unwrap();
            assert_eq!(reply.join().unwrap().unwrap(), json!({"ok":{"apps":[]}}));
        });
    }
}
