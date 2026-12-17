use std::process::Command;

#[test]
fn launch_check_requires_the_repository_and_propagates_the_check_result() {
    let dir = tempfile::tempdir().unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(dir.path())
            .arg("launch-check")
            .output()
            .unwrap()
    };
    let missing = run();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Corvid repository"));
    let scripts = dir.path().join("scripts");
    std::fs::create_dir(&scripts).unwrap();
    for code in [1, 0] {
        std::fs::write(
            scripts.join("launch_check.py"),
            format!(
            "import sys\nassert sys.argv[1] == '--examples'\nprint('checked')\nsys.exit({code})\n"
        ),
        )
        .unwrap();
        let out = run();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "checked");
    }
}
