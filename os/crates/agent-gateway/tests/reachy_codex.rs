//! Real spoken-turn adapter and CLI with a disconnected loopback model.
//! See robots/reachy-mini/codex/README.md for the separate on-device check.
use lamp_agent_gateway::{AgentSession, Outcome, Turn, TurnKind, codex, process};
use std::{path::Path, time::Duration};

#[test]
#[ignore = "downloads the pinned runtime and runs a Debian arm64 container"]
fn reachy_codex_turn() {
    let work = tempfile::tempdir().unwrap();
    let mut config = process::Config::lamp(codex::NAME);
    config.program = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../robots/reachy-mini/codex/container.sh");
    config.work_dir = work.path().to_owned();
    let mut session = codex::session(config);
    let run = session
        .send(&Turn {
            task_id: "reachy-check".into(),
            message: "Reachy check 5617".into(),
            kind: TurnKind::Spoken,
            folder: None,
        })
        .unwrap();
    let result = session.wait(&run, Duration::from_secs(600)).unwrap();
    match result {
        Outcome::Answered { text, .. } => assert_eq!(text.trim(), "REACHY_OK_9284"),
        other => panic!("no round trip: {other:?}"),
    }
    assert!(session.running().is_empty());
    // A completed event may arrive before the CLI exits. The production
    // adapter removes its turn folder only after waiting for the child.
    let folder = work.path().join(&run.0);
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while folder.try_exists().unwrap() {
        assert!(std::time::Instant::now() < until, "CLI did not exit");
        std::thread::sleep(Duration::from_millis(100));
    }
}
