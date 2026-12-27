//! A question with no recorded answer stops the run with the question
//! and a line to paste, shaped by the prompt's return type; pasting it
//! makes the run succeed (market readiness, item 16). The message used
//! to name the prompt only, and the JSON form of a sum type could be
//! learned only from compiler tests.

use std::process::Command;

const SOURCE: &str = "type Priority:\n    | Urgent\n    | Low(reason: String)\n\ntype Triage:\n    priority: Priority\n    summary: String\n    tags: List<String>\n    score: Option<Int>\n\nprompt triage(ticket: String) -> Triage:\n    \"\"\"Triage this ticket: {ticket}\"\"\"\n\nagent main() -> String:\n    found = triage(\"the site is down\")\n    return match found.priority:\n        Urgent -> \"urgent:\" + found.summary\n        Low(reason) -> \"low:\" + reason\n";

#[test]
fn the_line_a_missing_answer_shows_answers_the_question_when_pasted() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let created = Command::new(cli).current_dir(tmp.path()).args(["new", "desk"]).output().unwrap();
    assert!(created.status.success(), "{created:?}");
    let project = tmp.path().join("desk");
    std::fs::write(project.join("src/main.cor"), SOURCE).unwrap();
    let run = || {
        let out = Command::new(cli).current_dir(&project).args(["run", "--target", "interp"]).env_remove("CORVID_MODEL").output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };

    let (ok, _, stderr) = run();
    assert!(!ok, "no answer is recorded for this question yet");
    // A prompt puts quotes round the text it is given.
    let asked = "Triage this ticket: \"the site is down\"";
    assert!(stderr.contains(&format!("It asked:\n    {asked}\n")), "{stderr}");
    assert!(stderr.contains("triage.jsonl") && stderr.contains("--live --record"), "{stderr}");

    // The line to paste: valid JSON, with the return type's shape.
    let line = stderr.lines().map(str::trim).find(|line| line.starts_with("{\"asked\"")).unwrap_or_else(|| panic!("a line to paste in:\n{stderr}"));
    let entry: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
    assert_eq!(entry["asked"], asked);
    assert_eq!(entry["answer"]["score"], 0, "an optional number is shown filled in: {line}");
    assert_eq!(entry["answer"]["summary"], "", "{line}");
    assert_eq!(entry["answer"]["tags"], serde_json::json!([]), "{line}");
    assert_eq!(entry["answer"]["priority"]["variant"], "Urgent", "{line}");

    // Pasted as it is, the run succeeds on the first variant.
    let answers = project.join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    std::fs::write(answers.join("triage.jsonl"), format!("{line}\n")).unwrap();
    let (ok, stdout, stderr) = run();
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "urgent:");

    // Edited by hand to the other variant, with its field.
    let mut edited = entry.clone();
    edited["answer"]["priority"] = serde_json::json!({ "variant": "Low", "fields": ["a typo on the pricing page"] });
    std::fs::write(answers.join("triage.jsonl"), format!("{edited}\n")).unwrap();
    let (ok, stdout, stderr) = run();
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "low:a typo on the pricing page");
}

const KINDS: &str = "public choice Genre:\n    Fiction\n    Poetry\n";

const IMPORTED: &str = "import \"./kinds\" use Genre\n\nprompt classify(title: String) -> Genre:\n    \"\"\"Is this Fiction or Poetry: {title}\"\"\"\n\nagent main() -> String:\n    return match classify(\"Odes\"):\n        Fiction -> \"fiction\"\n        Poetry -> \"poetry\"\n";

/// A choice declared in another file gets the line a choice of this file
/// gets (market readiness, item 665: the line held `"answer":{}`, named
/// no options, and pasted as told was refused with "expected one of
/// Fiction, Poetry, found no value"). Every other imported shape is held
/// in `corvid-driver/tests/an_imported_return_type_is_asked_for_as_declared.rs`.
#[test]
fn the_line_for_an_imported_choice_names_its_options_and_answers_when_pasted() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let created = Command::new(cli).current_dir(tmp.path()).args(["new", "shelf"]).output().unwrap();
    assert!(created.status.success(), "{created:?}");
    let project = tmp.path().join("shelf");
    std::fs::write(project.join("src/kinds.cor"), KINDS).unwrap();
    std::fs::write(project.join("src/main.cor"), IMPORTED).unwrap();
    let run = || {
        let out = Command::new(cli).current_dir(&project).args(["run", "--target", "interp"]).env_remove("CORVID_MODEL").output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };

    let (ok, _, stderr) = run();
    assert!(!ok, "no answer is recorded for this question yet");
    let line = stderr.lines().map(str::trim).find(|line| line.starts_with("{\"asked\"")).unwrap_or_else(|| panic!("a line to paste in:\n{stderr}"));
    assert_eq!(line, r#"{"asked":"Is this Fiction or Poetry: \"Odes\"","answer":"Fiction"}"#, "{stderr}");
    assert!(stderr.contains("The answer shown is a placeholder, the first of Fiction, Poetry:"), "{stderr}");

    // Pasted as it is, it answers the question.
    let answers = project.join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    std::fs::write(answers.join("classify.jsonl"), format!("{line}\n")).unwrap();
    let (ok, stdout, stderr) = run();
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "fiction");
}

const COURSES: &str ="choice Course:\n    Starter\n    Main\n    Dessert\n\nprompt place(dish: String) -> Course:\n    \"\"\"Which course is this dish: {dish}\"\"\"\n\nagent main() -> String:\n    return match place(\"soup\"):\n        Starter -> \"starter\"\n        Main -> \"main\"\n        Dessert -> \"dessert\"\n";

/// A choice whose options carry no data is suggested as an option's name,
/// the form the documentation writes (market readiness, item 215: the line
/// showed `{"fields":[],"tag":"variant","type":"Course","variant":"Starter"}`).
/// The object an earlier release suggested is still read.
#[test]
fn the_line_for_a_choice_is_its_name_and_the_earlier_object_is_still_read() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let created = Command::new(cli).current_dir(tmp.path()).args(["new", "menu"]).output().unwrap();
    assert!(created.status.success(), "{created:?}");
    let project = tmp.path().join("menu");
    std::fs::write(project.join("src/main.cor"), COURSES).unwrap();
    let run = || {
        let out = Command::new(cli).current_dir(&project).args(["run", "--target", "interp"]).env_remove("CORVID_MODEL").output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };

    let (ok, _, stderr) = run();
    assert!(!ok, "no answer is recorded for this question yet");
    let line = stderr.lines().map(str::trim).find(|line| line.starts_with("{\"asked\"")).unwrap_or_else(|| panic!("a line to paste in:\n{stderr}"));
    assert_eq!(line, r#"{"asked":"Which course is this dish: \"soup\"","answer":"Starter"}"#, "{stderr}");
    assert!(stderr.contains("the first of Starter, Main, Dessert"), "{stderr}");

    // Pasted as it is, the name is read.
    let answers = project.join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    std::fs::write(answers.join("place.jsonl"), format!("{line}\n")).unwrap();
    let (ok, stdout, stderr) = run();
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "starter");

    // The object an earlier release suggested answers as it did.
    let earlier = r#"{"asked":"Which course is this dish: \"soup\"","answer":{"fields":[],"tag":"variant","type":"Course","variant":"Dessert"}}"#;
    std::fs::write(answers.join("place.jsonl"), format!("{earlier}\n")).unwrap();
    let (ok, stdout, stderr) = run();
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "dessert");
}
