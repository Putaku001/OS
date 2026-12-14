use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn launch() -> Command {
    let mut mock = Command::new(env!("CARGO_BIN_EXE_stellar-mock"));
    mock.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    mock
}

#[test]
fn orphan_launch_is_rejected() {
    assert!(!launch().status().unwrap().success());
}

#[test]
fn a_live_process_without_a_handshake_cannot_start_the_simulator() {
    let status = launch()
        .arg(std::process::id().to_string())
        .arg("0")
        .status()
        .unwrap();
    assert!(!status.success());
}
