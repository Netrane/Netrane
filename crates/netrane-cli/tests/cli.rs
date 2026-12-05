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

#[test]
fn config_persists_backend_between_processes() {
    let dir = std::env::temp_dir().join(format!("netrane-cli-config-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.toml");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_netrane"))
            .args(args)
            .output()
            .unwrap()
    };
    let name = path.to_str().unwrap();
    assert!(run(&["config", "init", name]).status.success());
    assert!(
        run(&["config", "set-backend", name, "native"])
            .status
            .success()
    );
    assert!(
        run(&["config", "set-driverless", name, "true"])
            .status
            .success()
    );
    let result = run(&["config", "show", name]);
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("backend = \"native\""));
    assert!(stdout.contains("driver_disabled = true"));
    assert!(run(&["config", "validate", name]).status.success());
    assert!(!run(&["config", "init", name]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}
