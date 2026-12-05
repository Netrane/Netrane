use std::process::Command;

#[test]
fn capability_report_is_truthful() {
    let result = Command::new(env!("CARGO_BIN_EXE_netrane"))
        .arg("capabilities")
        .output()
        .unwrap();
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("capability-report: available"));
    assert!(stdout.contains("telegram: not-implemented"));
}

#[test]
fn unknown_command_fails() {
    let result = Command::new(env!("CARGO_BIN_EXE_netrane"))
        .arg("unknown")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
}

#[test]
fn native_is_requested_but_not_available() {
    let result = Command::new(env!("CARGO_BIN_EXE_netrane"))
        .args(["settings", "native"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("requested-backend: native"));
    assert!(stdout.contains("backend-decision: unavailable"));
}

#[test]
fn driverless_mode_is_explicit() {
    let result = Command::new(env!("CARGO_BIN_EXE_netrane"))
        .args(["settings", "auto", "--driverless"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("backend-decision: disabled"));
}

#[test]
fn invalid_backend_is_rejected() {
    let result = Command::new(env!("CARGO_BIN_EXE_netrane"))
        .args(["settings", "invalid"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
}
