//! #10724 step 4: a brain's skill call (a peer that is not the voice) is
//! said on `brain/calls` once answered: who called by its unit, how it
//! went, the bytes and the time; never the tool's name, its arguments or
//! its answer.
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    process::{Child, Command},
    time::{Duration, Instant},
};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_brains_skill_call_is_said_on_brain_calls_without_its_words() {
    // Short: a socket's whole path has to fit in 103 bytes.
    let dir = tempfile::Builder::new()
        .prefix("bc")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let skills = root.join("skills");
    let wave = skills.join("wave");
    fs::create_dir_all(&wave).unwrap();
    fs::write(
        wave.join("SKILL.md"),
        "---\nname: wave\ndescription: A test.\n---\n",
    )
    .unwrap();
    fs::write(
        wave.join("skill.toml"),
        "tool = \"wave\"\n[[do]]\nsay = \"Say hello.\"\n[permissions]\nspeak = true\n",
    )
    .unwrap();
    let bus = lamp_bus::Bus::new(root.join("bus")).unwrap();
    let mut calls = bus
        .subscribe_typed(
            lamp_msgs::BrainCall::TOPIC,
            "check",
            lamp_msgs::BrainCall::TYPE,
        )
        .unwrap();
    let tools = root.join("tools");
    // No LAMP_SKILLS_ANY_ASKER: this test is another program, not the voice.
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    command.env_remove("LAMP_SKILLS_ANY_ASKER");
    command.env_remove("LAMP_LIGHT_REQUESTS");
    command.args([
        "--boot-id".as_ref(),
        "brain-calls-test".as_ref(),
        "--dir".as_ref(),
        skills.as_os_str(),
        "--bus-root".as_ref(),
        root.join("bus").as_os_str(),
        "--actions-socket".as_ref(),
        root.join("actions.sock").as_os_str(),
        "--mood-socket".as_ref(),
        root.join("mood.sock").as_os_str(),
        "--tools-dir".as_ref(),
        tools.as_os_str(),
    ]);
    let _running = Running(command.spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(20);
    while !tools.join("call.sock").exists() {
        assert!(Instant::now() < deadline, "no call socket");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut stream = UnixStream::connect(tools.join("call.sock")).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let asked = r#"{"op":"call","name":"wave","args":{"secret":"my words"}}"#;
    writeln!(stream, "{asked}").unwrap();
    let mut answer = String::new();
    BufReader::new(&stream).read_line(&mut answer).unwrap();
    let message = calls
        .recv(Duration::from_secs(5))
        .unwrap()
        .expect("a receipt on brain/calls");
    let text = String::from_utf8_lossy(&message.payload).into_owned();
    assert!(
        !text.contains("wave") && !text.contains("secret") && !text.contains("words"),
        "{text}"
    );
    let call: lamp_msgs::BrainCall = message.parse().unwrap();
    assert_eq!(call.kind, lamp_msgs::BrainCallKind::SkillCall);
    // Not a lamp unit's process: `other`.
    assert_eq!(call.caller, "other");
    assert_eq!(call.bytes_in, asked.len() as u64 + 1);
    assert_eq!(call.bytes_out, answer.trim_end().len() as u64);
    assert!(call.check().is_ok());
}
