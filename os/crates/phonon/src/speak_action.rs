//! The goal is private. The action's public feedback carries only references
//! to frames on a separate bus inside the existing private socket directory.
use pai_bus::{
    Bus, Declaration, Kind, Publisher,
    action::{Outcome, Server},
    service::Writer,
};
use pai_msgs::phonon::{FRAME_MOST, parse_request, to_i16};
use pai_phonon::engine::Speaker;
use serde_json::{Value, json};
use std::{
    io,
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const AUDIO: &str = "phonon/audio";

fn audio_bus(folder: &Path) -> io::Result<Bus> {
    let meta = folder.symlink_metadata()?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "private Phonon directory required",
        ));
    }
    // A new subscriber must get the first frame even just after a previous goal.
    Ok(Bus::new(folder.join("audio-bus"))?.rescan_every(Duration::ZERO))
}

pub(super) fn start(
    root: String,
    folder: &Path,
    speaker: Arc<dyn Speaker>,
    turn: Arc<Mutex<()>>,
) -> io::Result<()> {
    let bus = Bus::new(root)?;
    let mut audio = audio_bus(folder)?.publisher_declared(
        AUDIO,
        &Declaration::new("lamp_msgs/PhononAudio", 1, Kind::Event),
        "phonon",
    )?;
    let mut server = Server::bind_private(
        &bus,
        "phonon/speak",
        "lamp_msgs/PhononSpeak",
        "phonon",
        &[Writer::new("lamp-voice.service", "root")],
    )?;
    std::thread::Builder::new()
        .name("phonon-speak".into())
        .spawn(move || {
            if let Err(error) = serve(&mut server, &mut audio, speaker.as_ref(), &turn) {
                eprintln!("lamp-phonon: action stopped: {error}");
            }
        })?;
    Ok(())
}

fn frame(audio: &mut Publisher, pcm: &[f32]) -> io::Result<Value> {
    let bytes: Vec<u8> = to_i16(pcm).into_iter().flat_map(i16::to_le_bytes).collect();
    let sent = audio.publish_bytes(pai_bus::monotonic_us(), "pcm_s16le_24000_mono", &bytes)?;
    if sent.delivered == 0 || sent.dropped != 0 {
        return Err(io::Error::other("audio delivery failed"));
    }
    Ok(json!({"topic":AUDIO, "boot":audio.boot(), "seq":audio.totals().published}))
}

fn serve(
    server: &mut Server,
    audio: &mut Publisher,
    speaker: &dyn Speaker,
    turn: &Mutex<()>,
) -> io::Result<()> {
    loop {
        let Some(goal) = server.recv_goal(Duration::from_millis(50))? else {
            // Drain requests for an already completed goal.
            if let Err(error) = server.recv_cancel(Duration::ZERO) {
                eprintln!("lamp-phonon: idle cancellation failed: {}", error.kind());
            }
            continue;
        };
        perform(server, audio, speaker, turn, goal)?;
    }
}

// A refusal is saved for replay even when its private caller has left.
// A lost reply belongs to this goal, not the server loop.
fn refuse(server: &mut Server, goal: pai_bus::action::Goal, reason: &str) {
    if let Err(error) = server.refuse(goal, reason) {
        eprintln!("lamp-phonon: refusal delivery failed: {}", error.kind());
    }
}

fn perform(
    server: &mut Server,
    audio: &mut Publisher,
    speaker: &dyn Speaker,
    turn: &Mutex<()>,
    goal: pai_bus::action::Goal,
) -> io::Result<()> {
    let Ok((text, voice)) = parse_request(&goal.body.to_string()) else {
        refuse(server, goal, "invalid speech request");
        return Ok(());
    };
    let Ok(guard) = turn.try_lock() else {
        refuse(server, goal, "busy");
        return Ok(());
    };
    let id = server.accept(goal)?;
    let mut cancelled = false;
    let mut failed = false;
    let said = speaker.speak(&text, voice.name, &mut |pcm| {
        for samples in pcm.chunks(FRAME_MOST as usize) {
            match server.recv_cancel(Duration::ZERO) {
                Ok(Some(cancel)) if cancel.goal_id == id => {
                    cancelled = true;
                    return false;
                }
                Err(_) => {
                    failed = true;
                    return false;
                }
                _ => {}
            }
            if frame(audio, samples)
                .and_then(|reference| server.feedback(&id, &reference))
                .is_err()
            {
                failed = true;
                return false;
            }
        }
        true
    });
    // The speaker has returned, so acknowledging a stop is now safe.
    drop(guard);
    let outcome = if cancelled {
        Outcome::Cancelled
    } else if failed || said.is_err() {
        Outcome::Failed
    } else {
        Outcome::Succeeded
    };
    // finish retires this goal before replying to cancel waiters. A caller
    // that timed out while the speaker stopped may have closed its socket.
    if let Err(error) = server.finish(&id, outcome, &json!({})) {
        eprintln!("lamp-phonon: completion delivery failed: {}", error.kind());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_needs_a_private_parent_and_feedback_names_the_actual_frame() {
        let folder = tempfile::Builder::new()
            .prefix("ph")
            .tempdir_in("/tmp")
            .unwrap();
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o750)).unwrap();
        assert!(audio_bus(folder.path()).is_err());
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let bus = audio_bus(folder.path()).unwrap();
        let mut publisher = bus
            .publisher_declared(
                AUDIO,
                &Declaration::new("lamp_msgs/PhononAudio", 1, Kind::Event),
                "phonon",
            )
            .unwrap();
        assert!(frame(&mut publisher, &[0.0]).is_err());
        let mut sub = bus.subscribe(AUDIO, "voice").unwrap();
        let pcm = [0.25, -0.25];
        let reference = frame(&mut publisher, &pcm).unwrap();
        let packet = sub.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(
            packet.payload,
            to_i16(&pcm)
                .into_iter()
                .flat_map(i16::to_le_bytes)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            reference,
            json!({"topic":AUDIO,"boot":packet.header.boot,"seq":packet.header.seq})
        );
    }

    #[test]
    fn private_speech_cancels_after_the_speaker_stops() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Fake(AtomicBool);
        impl Speaker for Fake {
            fn speak(
                &self,
                text: &str,
                _: &str,
                out: &mut dyn FnMut(&[f32]) -> bool,
            ) -> Result<(), String> {
                assert_eq!(text, "private sentence");
                for _ in 0..200 {
                    if !out(&[0.0]) {
                        self.0.store(true, Ordering::Release);
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err("no stop".into())
            }
        }
        let (_temp, _sub, mut publisher, mut server, mut client) = fixture();
        let speaker = Fake(AtomicBool::new(false));
        let timeout = Duration::from_secs(3);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let goal = server.recv_goal(timeout).unwrap().unwrap();
                perform(&mut server, &mut publisher, &speaker, &Mutex::new(()), goal).unwrap();
            });
            let id = client
                .goal(
                    "say-1",
                    &json!({"say":"private sentence","voice":pai_msgs::phonon::VOICES[0].name}),
                    timeout,
                )
                .unwrap()
                .unwrap();
            let feedback = client.feedback(timeout).unwrap().unwrap();
            assert_eq!(feedback.goal_id, id);
            assert_eq!(feedback.body["topic"], AUDIO);
            assert_eq!(feedback.body.as_object().unwrap().len(), 3);
            client.cancel("cancel-1", &id, timeout).unwrap();
            assert!(speaker.0.load(Ordering::Acquire));
            let result = client.result(timeout).unwrap().unwrap();
            assert_eq!(result.goal_id, id);
            assert_eq!(result.outcome, Outcome::Cancelled);
        });
    }

    fn fixture() -> (
        tempfile::TempDir,
        pai_bus::Subscriber,
        Publisher,
        Server,
        pai_bus::action::Client,
    ) {
        use pai_bus::{action::Client, service::Caller};
        let temp = tempfile::Builder::new()
            .prefix("pa")
            .tempdir_in("/tmp")
            .unwrap();
        std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let bus = Bus::new(temp.path().join("b")).unwrap();
        let audio = audio_bus(temp.path()).unwrap();
        let _sub = audio.subscribe(AUDIO, "voice").unwrap();
        let publisher = audio
            .publisher_declared(
                AUDIO,
                &Declaration::new("lamp_msgs/PhononAudio", 1, Kind::Event),
                "phonon",
            )
            .unwrap();
        let unit = "lamp-voice.service";
        let server = Server::bind_private_for_test(
            &bus,
            "phonon/speak",
            "lamp_msgs/PhononSpeak",
            "phonon",
            &[Writer::new(unit, "root")],
            Caller {
                uid: 0,
                pid: 1,
                unit: Some(unit.into()),
            },
        )
        .unwrap();
        let client =
            Client::new_private(&bus, "phonon/speak", "lamp_msgs/PhononSpeak", "voice").unwrap();
        (temp, _sub, publisher, server, client)
    }

    #[test]
    fn dropped_cancel_client_does_not_stop_the_next_goal() {
        use std::sync::mpsc;
        let timeout = Duration::from_secs(3);
        let (release, wait) = mpsc::channel();
        struct Fake(Mutex<mpsc::Receiver<()>>);
        impl Speaker for Fake {
            fn speak(
                &self,
                text: &str,
                _: &str,
                out: &mut dyn FnMut(&[f32]) -> bool,
            ) -> Result<(), String> {
                if text == "next" {
                    assert!(out(&[0.0]));
                    return Ok(());
                }
                for _ in 0..200 {
                    if !out(&[0.0]) {
                        // Hold the speaker until the stop caller has disconnected.
                        self.0
                            .lock()
                            .unwrap()
                            .recv_timeout(Duration::from_secs(3))
                            .unwrap();
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                panic!("no cancellation received");
            }
        }
        let (temp, _sub, mut publisher, mut server, mut first) = fixture();
        let bus = Bus::new(temp.path().join("b")).unwrap();
        let mut next = pai_bus::action::Client::new_private(
            &bus,
            "phonon/speak",
            "lamp_msgs/PhononSpeak",
            "voice",
        )
        .unwrap();
        let body = |text: &str| json!({"say":text,"voice":pai_msgs::phonon::VOICES[0].name});
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let speaker = Fake(Mutex::new(wait));
                let turn = Mutex::new(());
                for _ in 0..2 {
                    let goal = server.recv_goal(timeout).unwrap().unwrap();
                    perform(&mut server, &mut publisher, &speaker, &turn, goal).unwrap();
                }
            });
            let id = first
                .goal("first", &body("wait"), timeout)
                .unwrap()
                .unwrap();
            first.feedback(timeout).unwrap().unwrap();
            let lost = first.cancel("stop", &id, Duration::from_millis(250));
            drop(first);
            release.send(()).unwrap();
            assert_eq!(lost.unwrap_err().kind(), io::ErrorKind::TimedOut);
            let stopped = next.result(timeout).unwrap().unwrap();
            assert_eq!(stopped.goal_id, id);
            assert_eq!(stopped.outcome, Outcome::Cancelled);
            let id = next.goal("next", &body("next"), timeout).unwrap().unwrap();
            let done = next.result(timeout).unwrap().unwrap();
            assert_eq!(done.goal_id, id);
            assert_eq!(done.outcome, Outcome::Succeeded);
        });
    }

    #[test]
    fn lost_busy_refusal_does_not_stop_the_next_goal() {
        struct Fake;
        impl Speaker for Fake {
            fn speak(
                &self,
                _: &str,
                _: &str,
                out: &mut dyn FnMut(&[f32]) -> bool,
            ) -> Result<(), String> {
                assert!(out(&[0.0]));
                Ok(())
            }
        }
        let (temp, _sub, mut publisher, mut server, mut first) = fixture();
        let bus = Bus::new(temp.path().join("b")).unwrap();
        let turn = Mutex::new(());
        let guard = turn.lock().unwrap();
        let timeout = Duration::from_secs(3);
        let body = json!({"say":"hello","voice":pai_msgs::phonon::VOICES[0].name});
        let request = body.clone();
        let lost =
            std::thread::spawn(move || first.goal("busy", &request, Duration::from_millis(250)));
        let goal = server.recv_goal(timeout).unwrap().unwrap();
        assert_eq!(
            lost.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        perform(&mut server, &mut publisher, &Fake, &turn, goal).unwrap();
        drop(guard);
        let mut next = pai_bus::action::Client::new_private(
            &bus,
            "phonon/speak",
            "lamp_msgs/PhononSpeak",
            "voice",
        )
        .unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let goal = server.recv_goal(timeout).unwrap().unwrap();
                perform(&mut server, &mut publisher, &Fake, &turn, goal).unwrap();
            });
            let id = next.goal("next", &body, timeout).unwrap().unwrap();
            let result = next.result(timeout).unwrap().unwrap();
            assert_eq!(result.goal_id, id);
            assert_eq!(result.outcome, Outcome::Succeeded);
        });
    }
}
