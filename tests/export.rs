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
