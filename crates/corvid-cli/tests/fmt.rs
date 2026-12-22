use std::{fs, process::Command};

#[test]
fn format_a_project_then_check_run_and_test_it() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(tmp.path().join("app"))
            .args(args)
            .output()
            .unwrap()
    };
    let created = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(tmp.path())
        .args(["new", "app"])
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    let root = tmp.path().join("app");
    let main = root.join("src/main.cor");
    let math = root.join("src/math.cor");
    let unit = root.join("tests/unit.cor");
    fs::create_dir(unit.parent().unwrap()).unwrap();
    let source = "import \"./math\" use double\nagent main()->String:\n  if double( 4 )==8:\n    return \"x:  -  y\"  # keep this\n  return \"failed\"";
    fs::write(&main, source).unwrap();
    fs::write(&math, "public fn double(n:Int)->Int:\r\n  return n*2\r\n").unwrap();
    fs::write(&unit, "test broken(:").unwrap();
    let invalid = cli(&["fmt"]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("unit.cor:1:"));
    assert_eq!(fs::read_to_string(&main).unwrap(), source);
    fs::write(
        &unit,
        "import \"../src/math\" use double\ntest math_works:\n  assert double(4)==8",
    )
    .unwrap();
    let drift = cli(&["fmt", "--check"]);
    assert_eq!(drift.status.code(), Some(1));
    assert_eq!(fs::read_to_string(&main).unwrap(), source);
    assert!(cli(&["fmt"]).status.success());
    assert_eq!(
        fs::read_to_string(&math).unwrap(),
        "public calc double(n: Int) -> Int:\r\n    return n * 2\r\n"
    );
    assert!(fs::read_to_string(&main)
        .unwrap()
        .contains("    if double(4) == 8:\n        return \"x:  -  y\"  # keep this\n"));
    for args in [
        &["fmt", "--check"][..],
        &["check"],
        &["test", "tests/unit.cor"],
    ] {
        let out = cli(args);
        assert!(out.status.success(), "{args:?} {out:?}");
    }
    let run = cli(&["run"]);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "x:  -  y");
}

/// A record's braces are spaced inside, in a literal, an update and a
/// pattern, as the book writes them; a map's are not, and empty braces
/// stay closed (market readiness, item 23). The formatter wrote
/// `Incident {a: 1, ..row}` where every document wrote
/// `Incident { a: 1, ..row }`.
#[test]
fn record_braces_are_spaced_inside_and_map_braces_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.cor");
    let source = "type Incident:\n    title: String\n    level: Int\n\nagent main() -> String:\n    row = Incident {title: \"a\", level: 1}\n    next = Incident {   level: 2, ..row   }\n    counts = { \"a\": 1, \"b\": 2 }\n    empty: Map<String, Int> = { }\n    return match next:\n        Incident {level: 2, title} -> title\n        Incident {..} -> counts.length().to_string() + empty.length().to_string()\n";
    fs::write(&path, source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["fmt", "main.cor"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let formatted = fs::read_to_string(&path).unwrap();
    for line in [
        "    row = Incident { title: \"a\", level: 1 }\n",
        "    next = Incident { level: 2, ..row }\n",
        "    counts = {\"a\": 1, \"b\": 2}\n",
        "    empty: Map<String, Int> = {}\n",
        "        Incident { level: 2, title } -> title\n",
        "        Incident { .. } -> counts.length().to_string() + empty.length().to_string()\n",
    ] {
        assert!(formatted.contains(line), "expected {line:?} in:\n{formatted}");
    }
    // Formatting again changes nothing, and the program still runs.
    let check = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["fmt", "--check", "main.cor"]).output().unwrap();
    assert!(check.status.success(), "{check:?}");
    let run = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["run", "main.cor", "--target", "interp"]).output().unwrap();
    assert!(run.status.success(), "{run:?}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "a");
}

/// `mock ai.lookup(...)` stays as written: the formatter spaces the
/// signature and leaves the dot joining the module and its member, as in
/// a call, and the file still runs its tests.
#[test]
fn a_mock_through_a_module_stays_as_written() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("ai.cor"), "public tool lookup(id: String) -> String\n\npublic agent describe(id: String) -> String:\n    return lookup(id)\n").unwrap();
    let path = tmp.path().join("main.cor");
    fs::write(&path, "import \"./ai\" as ai\n\nmock ai.lookup(id:String)->String:\n    return \"doc \"+id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n").unwrap();
    let corvid = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(args).output().unwrap();
    let out = corvid(&["fmt", "main.cor"]);
    assert!(out.status.success(), "{out:?}");
    let formatted = fs::read_to_string(&path).unwrap();
    assert!(formatted.contains("mock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n"), "{formatted}");
    let check = corvid(&["fmt", "--check", "main.cor"]);
    assert!(check.status.success(), "{check:?}");
    let test = corvid(&["test", "main.cor"]);
    assert!(test.status.success(), "{test:?}");
}

/// A test's `caller:` lines and `assert refused` stay as written: the
/// formatter keeps the block's indentation, the list brackets and the
/// words (readiness item 197), and the formatted file still passes.
#[test]
fn a_tests_caller_lines_stay_as_written() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.cor");
    let source = "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        editor: \"board.edit\"\n\naction owner(by: Caller) -> String requires permission(\"board.edit\"):\n    return by.display_name\n\ntest editor_takes_credit:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: [\"board.edit\"]\n        roles: [\"editor\"]\n        tenant: \"acme\"\n    approvals: approve all\n    assert owner() == \"Ana\"\n\ntest visitor_must_sign_in:\n    caller: signed_out\n    assert refused owner() because signed_out\n";
    fs::write(&path, source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["fmt", "main.cor"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), source, "already formatted, so unchanged");
    let tested = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["test", "main.cor"]).output().unwrap();
    assert!(tested.status.success(), "{tested:?}");
}

/// A page route's `return status 422 <page>` is spaced like any return:
/// one space between `return`, `status`, the number and the page
/// (readiness item 98), and the formatted file still checks.
#[test]
fn a_refusal_page_is_spaced_like_any_return() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.cor");
    let formatted = "traces: none\n\ntype Booking:\n    seats: Int\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        if body.seats > 4:\n            return status 422 \"<h1>Choose at most four seats</h1>\"\n        return \"<h1>Seats available</h1>\"\n";
    fs::write(&path, formatted.replace("return status 422 \"", "return  status   422  \"")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["fmt", "main.cor"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), formatted);
    let checked = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(["check", "main.cor"]).output().unwrap();
    assert!(checked.status.success(), "{checked:?}");
}

/// `page language: "fr"` on a server (readiness item 240) is written with
/// one space after its colon and none before it, a formatted file is left
/// as it is, and it still checks with no warning about its pages.
#[test]
fn a_page_language_line_is_spaced_like_any_server_line() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.cor");
    let formatted = "traces: none\n\nserver bibliotheque:\n    page language: \"fr\"\n    route GET \"/\" -> html:\n        return \"<h1>Bienvenue</h1>\"\n";
    fs::write(&path, formatted.replace("page language: \"fr\"", "page   language :\"fr\"")).unwrap();
    let corvid = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(tmp.path()).args(args).output().unwrap();
    let out = corvid(&["fmt", "main.cor"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), formatted);
    assert_eq!(corvid(&["fmt", "--check", "main.cor"]).status.code(), Some(0), "a formatted file is left as it is");
    let checked = corvid(&["check", "main.cor"]);
    assert!(checked.status.success(), "{checked:?}");
    assert!(!String::from_utf8_lossy(&checked.stderr).contains("W0702"), "{checked:?}");
}
