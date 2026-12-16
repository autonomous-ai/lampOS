//! Private setup changes. Keep the same answer-before-restart ordering as
//! the connection handler, including holding the update lock across it.
use super::{apply_change, serve_config};
use lamp_bus::{
    Bus,
    service::{Server, Writer},
};
use lamp_setup::{change, keys};
use serde_json::Value;
use std::{io, path::PathBuf, sync::mpsc, thread, time::Duration};

const NAME: &str = "setup/change";
const TYPE: &str = "lamp_msgs/SetupChange";
// Match lamp-setup-change.socket's MaxConnections.
const WORKERS: usize = 4;

fn writers() -> [Writer; 3] {
    [
        Writer::new(keys::ASKER_UNIT, change::PRIVACY_LIGHT_ASKER_USER),
        Writer::new(keys::VOICE_UNIT, "root"),
        Writer::new(keys::TURN_OFF_UNIT, "lampos"),
    ]
}

fn allowed_line(unit: Option<&str>, body: &Value) -> Result<String, String> {
    let line = body.to_string();
    if line.len() > change::LINE_MOST {
        return Err("request too large".into());
    }
    match unit {
        Some(keys::ASKER_UNIT) => Ok(line),
        Some(keys::VOICE_UNIT) if change::voice_asker_may(&line) => Ok(line),
        Some(keys::TURN_OFF_UNIT) if change::turn_off_asker_may(&line) => Ok(line),
        _ => Err("not allowed".into()),
    }
}

pub(super) fn serve(
    path: PathBuf,
    root: Option<String>,
    enabled: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let bus = match &root {
        Some(root) => Bus::new(root)?,
        None => Bus::from_environment()?,
    };
    let mut server = Server::bind_private(&bus, NAME, TYPE, "setup", &writers())?;
    let mut workers = Vec::<thread::JoinHandle<()>>::new();
    loop {
        let Some(request) = server.recv(Duration::from_secs(30))? else {
            continue;
        };
        workers.retain(|worker| !worker.is_finished());
        let line = match allowed_line(request.caller.unit.as_deref(), &request.body) {
            Ok(line) => line,
            Err(why) => {
                let _ = server.reply(request, Err(why));
                continue;
            }
        };
        if workers.len() >= WORKERS {
            let _ = server.reply(request, Err("busy".into()));
            continue;
        }
        let Ok(config) = serve_config(&path) else {
            let _ = server.reply(request, Err("configuration unavailable".into()));
            continue;
        };
        let root = root.clone();
        workers.push(dispatch(&mut server, request, move |send| {
            if apply_change(line, config, enabled, root, send).is_err() {
                eprintln!("lamp-setup: change-service: change failed");
            }
        })?);
    }
}

// Only wait for the answer here. The worker can spend minutes waiting for quiet.
fn dispatch(
    server: &mut Server,
    request: lamp_bus::service::Request,
    work: impl FnOnce(&dyn Fn(&Value) -> io::Result<()>) + Send + 'static,
) -> io::Result<thread::JoinHandle<()>> {
    let (answer, receive) = mpsc::sync_channel(0);
    let (saved, wait) = mpsc::channel();
    let worker = thread::Builder::new().spawn(move || {
        work(&|reply| {
            answer
                .send(reply.clone())
                .map_err(|_| io::ErrorKind::BrokenPipe)?;
            wait.recv().map_err(|_| io::ErrorKind::BrokenPipe.into())
        });
    })?;
    let result = receive.recv().map_err(|_| "change failed".to_owned());
    // A disconnected caller can replay the saved acceptance. Only InvalidInput
    // means the bus rejected the answer itself instead of saving it.
    if let Err(error) = server.reply(request, result) {
        eprintln!("setup/change: reply lost: {}", error.kind());
        if error.kind() == io::ErrorKind::InvalidInput {
            return Ok(worker);
        }
    }
    let _ = saved.send(());
    Ok(worker)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn voice_can_change_only_language_or_voice() {
        let voice = Some(keys::VOICE_UNIT);
        for body in [json!({"language":"fr"}), json!({"voice":"Adam"})] {
            assert!(allowed_line(voice, &body).is_ok());
        }
        for body in [
            json!({"language":"fr","voice":"Adam"}),
            json!({"shutdown":"lamp"}),
            json!({"privacy_light":"off"}),
            json!({"voice":true}),
        ] {
            assert!(allowed_line(voice, &body).is_err());
        }
    }

    #[test]
    fn only_exact_shutdown_for_skills() {
        let skills = Some(keys::TURN_OFF_UNIT);
        assert!(allowed_line(skills, &json!({"shutdown":"lamp"})).is_ok());
        for body in [
            json!({"shutdown":"lamp","name":"A"}),
            json!({"restart":"lamp"}),
            json!({"privacy_light":"off"}),
            json!({"name":"A"}),
        ] {
            assert!(allowed_line(skills, &body).is_err());
            assert!(allowed_line(None, &body).is_err());
            assert!(allowed_line(Some(keys::ASKER_UNIT), &body).is_ok());
        }
        assert!(
            allowed_line(
                Some(keys::ASKER_UNIT),
                &json!({"name":"a".repeat(change::LINE_MOST)})
            )
            .is_err()
        );
    }

    #[test]
    fn disabled_shutdown_answers_once_without_power_work() {
        let (config, _) = lamp_setup::serve::read(br#"{"listen":"127.0.0.1:5000","marker":"/test/done","name":"/test/name","country":"VN"}"#).unwrap();
        let mut answer = None;
        let line = allowed_line(Some(keys::TURN_OFF_UNIT), &json!({"shutdown":"lamp"})).unwrap();
        apply_change(line, config, false, None, |body| {
            answer = Some(body.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(answer, Some(json!({"refused":change::OFF})));
    }

    #[test]
    fn lost_restart_reply_replays_without_a_second_restart() {
        use lamp_bus::service::{Caller, Client};
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let bus = Bus::new(dir.path().join("b")).unwrap();
        let unit = keys::ASKER_UNIT;
        let mut server = Server::bind_private_for_test(
            &bus,
            NAME,
            TYPE,
            "setup",
            &[Writer::new(unit, "root")],
            Caller {
                uid: 0,
                pid: 1,
                unit: Some(unit.into()),
            },
        )
        .unwrap();
        let call = |timeout| {
            let mut client = Client::new_private(&bus, NAME, TYPE, "cloud").unwrap();
            thread::spawn(move || client.call("same", &json!({"restart":"lamp"}), timeout))
        };
        let timeout = Duration::from_secs(3);
        let first = call(Duration::from_millis(250));
        let request = server.recv(timeout).unwrap().unwrap();
        let line = allowed_line(request.caller.unit.as_deref(), &request.body).unwrap();
        assert_eq!(
            first.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        let records = lamp_update::records::Records::new(dir.path().join("records"));
        let (restart, executions) = mpsc::channel();
        let worker = dispatch(&mut server, request, move |send| {
            let (power, reply, lock) = change::power(&line, true, &records).unwrap();
            assert!(lock.is_some());
            send(&reply).unwrap();
            restart.send(power).unwrap();
        })
        .unwrap();
        worker.join().unwrap();
        let retry = call(timeout);
        assert!(server.recv(timeout).unwrap().is_none());
        assert_eq!(
            retry.join().unwrap().unwrap(),
            json!({"done":{"restarting":true}})
        );
        assert_eq!(
            executions.into_iter().collect::<Vec<_>>(),
            [change::Power::Restart]
        );
    }
}
