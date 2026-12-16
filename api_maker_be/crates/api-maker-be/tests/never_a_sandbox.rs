//! The program of the server is the server, whatever its environment holds : `RUN_MODE=SANDBOX`, which once made it the
//! program of a container, makes nothing else of it. The containers run the launcher `am_agent`, and the agent library
//! of their language : neither is this program.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The program of the server, as cargo built it for this test.
const PROGRAM: &str = env!("CARGO_BIN_EXE_api_maker_be");

/// A port of this machine nothing listens on.
fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port").local_addr().expect("its address").port()
}

#[tokio::test]
async fn run_mode_sandbox_does_not_make_the_server_the_program_of_a_container() {
    let folder = std::env::temp_dir().join(format!("am-never-a-sandbox-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let port = free_port();
    let token = "the-token-of-this-test";
    // Nothing of the environment of the test : what an agent reads, and no settings of a server.
    let mut command = Command::new(PROGRAM);
    command.env_clear();
    for kept in ["PATH", "HOME", "TMPDIR"] {
        if let Some(value) = std::env::var_os(kept) {
            command.env(kept, value);
        }
    }
    let mut child = command
        .arg(format!("--appRoot={}", folder.display()))
        .current_dir(&folder)
        .env("RUN_MODE", "SANDBOX")
        .env("AM_SANDBOX_PORT", port.to_string())
        .env("AM_SANDBOX_TOKEN", token)
        .env("AM_SANDBOX_HOME", &folder)
        .env("AM_SANDBOX_WORK", &folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server starts");
    // An agent would listen on the port and wait two minutes for the backend ; the server reads its settings, finds
    // none, and ends.
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the state of the process") {
            break status;
        }
        if am_sandbox::agent::is_up(("127.0.0.1", port), Some(token)).await {
            let _ = child.kill();
            panic!("an agent answered on port {port} : RUN_MODE=SANDBOX made the server the program of a sandbox");
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the server neither ended without its settings nor answered");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let output = child.wait_with_output().expect("what it printed");
    let printed = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!status.success(), "{printed}");
    // The words of the check of the settings of a server.
    assert!(printed.contains("invalid settings") && printed.contains("passCommunication"), "{printed}");
    assert!(!am_sandbox::agent::is_up(("127.0.0.1", port), Some(token)).await);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn the_help_of_the_server_names_the_launcher_of_the_sandboxes_not_a_role_of_its_own() {
    let output = Command::new(PROGRAM).arg("--help").stdin(Stdio::null()).output().expect("the help");
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{help}");
    assert!(help.contains("am_agent") && help.contains("AM_SANDBOX_AGENT"), "{help}");
    assert!(!help.contains("RUN_MODE"), "{help}");
}
