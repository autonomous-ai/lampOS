//! Even a line naming reports needs admission.
use super::*;

#[tokio::test]
async fn a_held_line_naming_reports_never_reaches_chat_or_tools() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Stop sending reports.".to_owned())].into()),
        ..Script::default()
    });
    let (engine, calls, _) = scripted(script.clone());
    let mut engine = engine.heeding(Arc::new(|_, _, _, _, _| Some("a busy room")));
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert!(script.asked.lock().unwrap().is_empty());
    assert!(calls.lock().unwrap().is_empty());
}
