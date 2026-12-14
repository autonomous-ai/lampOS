use std::process::Command;

#[test]
fn the_installed_player_exits_successfully_without_listening() {
    let output = Command::new(env!("CARGO_BIN_EXE_lamp-play"))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stderr, b"lamp-play: off, nothing listening\n");
}
