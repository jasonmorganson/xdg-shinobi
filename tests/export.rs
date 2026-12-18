use std::process::Command;

#[test]
fn file_matches_stdout() {
    let dir = tempfile::tempdir().unwrap();
    for format in ["shell", "mise", "json"] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xdg-shinobi"));
        cmd.current_dir(dir.path()).args([
            "--export-env",
            "--format",
            format,
            "--exclude",
            "NPM_CONFIG_CACHE",
            "--exclude",
            "TERMINFO",
        ]);
        let printed = cmd.output().unwrap();
        assert!(printed.status.success() && !printed.stdout.is_empty());
        let saved = cmd.args(["--output", "defaults"]).output().unwrap();
        assert!(saved.status.success() && saved.stdout.is_empty());
        assert_eq!(
            std::fs::read(dir.path().join("defaults")).unwrap(),
            printed.stdout
        );
    }
}

#[test]
fn resolved_json_uses_environment_and_respects_exclusions() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xdg-shinobi"));
    cmd.env_clear()
        .env("HOME", "/home/test")
        .env("XDG_CONFIG_HOME", "/custom root/")
        .args([
            "--export-env",
            "--resolve",
            "--format",
            "json",
            "--exclude",
            "GOPATH",
        ]);
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    let vars: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(vars["ACKRC"], "/custom root/ack/ackrc");
    assert_eq!(
        vars["PYTHON_HISTORY"],
        "/home/test/.local/state/python_history"
    );
    assert!(vars.get("GOPATH").is_none());
    assert!(
        vars.as_object()
            .unwrap()
            .values()
            .all(|v| v.as_str().unwrap().starts_with('/'))
    );
    assert!(
        !cmd.env("XDG_CONFIG_HOME", "relative")
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn resolve_requires_json() {
    for format in ["mise", "shell"] {
        let out = Command::new(env!("CARGO_BIN_EXE_xdg-shinobi"))
            .args(["--export-env", "--resolve", "--format", format])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn launchd_rejects_invalid_requests_before_publication() {
    for extra in [
        "--export-env",
        "--resolve",
        "--skip-unsupported",
        "--format=json",
        "--output=unused",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_xdg-shinobi"))
            .env("XDG_CACHE_HOME", "relative")
            .args(["--apply-launchd", extra])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
    let out = Command::new(env!("CARGO_BIN_EXE_xdg-shinobi"))
        .env("XDG_CACHE_HOME", "relative")
        .args(["--apply-launchd", "--exclude", "GOPATH"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains(if cfg!(target_os = "macos") {
            "XDG_CACHE_HOME must be absolute"
        } else {
            "--apply-launchd requires macOS"
        }),
        "{error}"
    );
}
