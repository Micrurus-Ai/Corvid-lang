//! B10-4 — `corvid act` calls a declared action from the command line,
//! reading its input by the rules every other caller uses and printing
//! the result as public JSON.

use std::process::Command;

const BOARD: &str = r#"type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

type Moved:
    card: Int
    position: Int

action move_card(move: MoveCard) -> Moved requires anyone:
    return Moved(move.card, move.position)

action label(card: Int, labels: List<String>, note: Option<String>) -> String requires anyone:
    shown = match note:
        Some(text) -> text
        None -> "no note"
    return card.to_string() + ": " + labels.join(", ") + " (" + shown + ")"

action watch(from: Int) -> Stream<Int> requires anyone:
    yield from
    yield from + 1
"#;

const GUARDED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action archive(card: Int) -> Int requires permission("board.edit"):
    return card
"#;

fn act(source: &str, args: &[&str]) -> (i32, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("act")
        .arg("--file")
        .arg(&file)
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

#[test]
fn flags_read_like_form_fields_and_the_result_is_json() {
    let (code, out, err) = act(BOARD, &["move_card", "--card", "3", "--to", "Done", "--position", "7"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&out).unwrap(), serde_json::json!({"card": 3, "position": 7}));

    let (code, out, err) = act(BOARD, &["label", "--card=4", "--labels", "urgent", "--labels", "blocked"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "\"4: urgent, blocked (no note)\"", "a repeated flag fills a list; an optional may be left out");
}

#[test]
fn json_input_and_streams() {
    let (code, out, err) = act(BOARD, &["--json", r#"{"card": 1, "to": {"tag": "variant", "type": "Column", "variant": "Todo", "fields": []}, "position": 0}"#, "move_card"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("\"card\": 1"), "{out}");

    let (code, out, err) = act(BOARD, &["watch", "--from", "5"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.lines().collect::<Vec<_>>(), ["5", "6"], "a stream prints one JSON value per item");
}

#[test]
fn a_refused_input_names_the_field_and_nothing_runs() {
    let (code, _, err) = act(BOARD, &["move_card", "--card", "3", "--to", "Done", "--position", "900"]);
    assert_eq!(code, 1);
    assert!(err.contains("position"), "{err}");

    let (code, _, err) = act(BOARD, &["move_card", "--card", "3", "--to", "Done", "--position", "1", "--colour", "red"]);
    assert_eq!(code, 1);
    assert!(err.contains("takes no `--colour`"), "{err}");

    let (code, _, err) = act(BOARD, &["move_cards"]);
    assert_eq!(code, 1);
    assert!(err.contains("its actions are: move_card, label, watch"), "{err}");
}

const SHIFTS: &str = r#"type ShiftError:
    | NoSuchShift
    | Full(places: Int)

type Name:
    name: String where len_between(2, 60)

type NewSignup:
    shift: Int
    @json(key: "fullName")
    name: String shown as "Your name" where not_blank

action sign_up(new: NewSignup) -> Result<String, Refused> requires anyone:
    return Ok(Name.name.check(new.name.trim())?)

action join(shift: Int) -> Result<String, ShiftError> requires anyone:
    if shift == 1:
        return Err(NoSuchShift)
    return Ok("joined")
"#;

/// An action that returned its error did not do what was asked, so the
/// command fails and a script stops. It once exited 0.
#[test]
fn an_action_that_returns_its_error_exits_1() {
    let (code, out, err) = act(SHIFTS, &["join", "--shift", "2"]);
    assert_eq!((code, serde_json::from_str::<serde_json::Value>(&out).unwrap()), (0, serde_json::json!({"tag": "ok", "ok": "joined"})), "{err}");

    let (code, out, err) = act(SHIFTS, &["join", "--shift", "1"]);
    assert_eq!(code, 1, "{out} {err}");
    // A program still reads the error the action returned.
    assert_eq!(serde_json::from_str::<serde_json::Value>(&out).unwrap()["err"]["variant"], "NoSuchShift");
    assert!(err.contains("error: the action returned an error: No such shift."), "{err}");

    // A field the program refused is told as a refused flag is.
    let (code, out, err) = act(SHIFTS, &["sign_up", "--shift", "1", "--name", " a "]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert_eq!(err.lines().last(), Some("error: `--name`: Write text of 2 to 60 characters."), "{err}");
}

const TIPS: &str = r#"action tip(copies: Int where between(1, 9), note: String) -> String requires anyone:
    return note + " x" + copies.to_string()
"#;

/// A rule on an action's own parameter refuses a flag and a `--json`
/// value that break it, in the words a record's field is refused in.
/// Before, the parameter was read without its rule and the call's own
/// check stopped the run, said as the program failing.
#[test]
fn a_ruled_parameter_refuses_a_flag_and_json_in_words() {
    let (code, out, err) = act(TIPS, &["tip", "--copies", "9", "--note", "x"]);
    assert_eq!((code, out.as_str()), (0, "\"x x9\""), "{err}");

    let (code, out, err) = act(TIPS, &["tip", "--copies", "30", "--note", "x"]);
    assert_eq!(code, 1, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(err.trim(), "error: `--copies`: Write a number between 1 and 9.", "{err}");

    // Two values under one key: refused by the key, as a server refuses it.
    let (code, out, err) = act(TIPS, &["--json", r#"{"copies": 30, "copies": 3, "note": "x"}"#, "tip"]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert_eq!(err.trim(), "error: `copies`: Give one value here.", "{err}");

    let (code, out, err) = act(TIPS, &["--json", r#"{"copies": 30, "note": "x"}"#, "tip"]);
    assert_eq!(code, 1, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(err.trim(), "error: `copies`: Write a number between 1 and 9.", "{err}");
}

const WORKSHOP: &str = r#"calc is_workshop_date(day: String) -> Bool:
    return day == "2027-03-13"

type NewSignUp:
    name: String shown as "Your name" where len_between(1, 40) and not_blank
    date: String shown as "Which Saturday" where is_workshop_date else "Write the date as 2027-03-13."
    seats: Int where between(1, 6)

action sign_up(new: NewSignUp) -> String requires anyone:
    return new.name
"#;

/// Every refused value is one line, in one style whichever rule refused
/// it: the flag, then the sentence the server gives that refusal as its
/// `message` (docs/proposals/one-shape-for-a-refused-input.md, slice 3).
/// A rule of the program's own used to print the declaring type and the
/// calc (`` `NewSignUp.date`: ... (this value is "tomorrow", which
/// `is_workshop_date` refuses) ``) when it was the only refusal, and a
/// built-in rule printed the value with no colon.
#[test]
fn every_refused_value_is_one_line_in_one_style() {
    let lines = |err: &str| err.lines().map(str::to_string).collect::<Vec<_>>();
    let (code, out, err) = act(WORKSHOP, &["sign_up", "--name", "Bo", "--date", "tomorrow", "--seats", "0"]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert_eq!(lines(&err), ["error: `--date`: Write the date as 2027-03-13.", "error: `--seats`: Write a number between 1 and 6."], "{err}");

    // The rule of the program's own alone says the same line.
    let (code, _, err) = act(WORKSHOP, &["sign_up", "--name", "Bo", "--date", "tomorrow", "--seats", "2"]);
    assert_eq!((code, lines(&err)), (1, vec!["error: `--date`: Write the date as 2027-03-13.".to_string()]), "{err}");

    // A flag left out, text that is no number, and a flag left empty.
    let (_, _, err) = act(WORKSHOP, &["sign_up", "--name", "", "--date", "2027-03-13"]);
    assert_eq!(lines(&err), ["error: `--name`: Write text of 1 to 40 characters that is not blank.", "error: `--seats`: Fill this in."], "{err}");
    let (_, _, err) = act(WORKSHOP, &["sign_up", "--name", "Bo", "--date", "2027-03-13", "--seats", "two"]);
    assert_eq!(lines(&err), ["error: `--seats`: Write a whole number."], "{err}");

    // `--json` names each value by its path in what was sent.
    let (code, _, err) = act(WORKSHOP, &["--json", r#"{"name": "Bo", "date": "tomorrow", "seats": 0}"#, "sign_up"]);
    assert_eq!(code, 1, "{err}");
    assert_eq!(lines(&err), ["error: `date`: Write the date as 2027-03-13.", "error: `seats`: Write a number between 1 and 6."], "{err}");
    for hidden in ["NewSignUp", "is_workshop_date", "tomorrow"] {
        assert!(!err.contains(hidden), "the error shows `{hidden}`: {err}");
    }
}

const GARDEN: &str = r#"type Plant:
    name: String
    days_between: Int

action add_plant(plant: Plant) -> String requires anyone:
    return plant.name

action water(plant_name: String, days_between: Int) -> String requires anyone:
    return plant_name
"#;

/// A flag is the field's name, so it is `--days_between`; a tester wrote
/// `--days-between`, as most command lines spell a flag, and was told
/// only that the action takes none.
#[test]
fn a_flag_that_is_nearly_a_real_one_is_told_which() {
    // A field of the record the action takes.
    let (code, _, err) = act(GARDEN, &["add_plant", "--name", "fern", "--days-between", "7"]);
    assert_eq!(code, 1);
    assert!(err.contains("error: action `add_plant` takes no `--days-between`; did you mean `--days_between`?"), "{err}");

    // A parameter, and a slip of the fingers.
    let (code, _, err) = act(GARDEN, &["water", "--plant-name", "fern", "--days_between", "7"]);
    assert_eq!(code, 1);
    assert!(err.contains("error: action `water` takes no `--plant-name`; did you mean `--plant_name`?"), "{err}");
    let (code, _, err) = act(GARDEN, &["water", "--plant_nmae", "fern", "--days_between", "7"]);
    assert_eq!(code, 1);
    assert!(err.contains("takes no `--plant_nmae`; did you mean `--plant_name`?"), "{err}");

    // Nothing close is not guessed.
    let (code, _, err) = act(GARDEN, &["water", "--colour", "red"]);
    assert_eq!(code, 1);
    assert!(err.contains("error: action `water` takes no `--colour`\n") && !err.contains("did you mean"), "{err}");

    // The flag as it is declared still runs.
    let (code, out, err) = act(GARDEN, &["add_plant", "--name", "fern", "--days_between", "7"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("fern"), "{out}");
}

/// `corvid run`'s positional arguments read by the same request-text
/// rule, so a type beyond Int, Float, Bool and String is accepted.
#[test]
fn run_arguments_read_every_text_type() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, "agent main(price: Decimal, qty: Int) -> Decimal:\n    return price * qty\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "--target", "interpreter"])
        .arg(&file)
        .args(["2.50", "3"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(out.trim().starts_with("7.5"), "{out}");
}

#[test]
fn an_action_that_requires_a_signed_in_caller_is_refused_by_name() {
    let (code, out, err) = act(GUARDED, &["archive", "--card", "3"]);
    assert_eq!(code, 1);
    assert!(out.is_empty(), "the body does not run: {out}");
    assert!(err.contains("requires a signed-in caller") && err.contains("corvid act --server <url> --token-file <file>"), "{err}");
}
