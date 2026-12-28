//! The examples gallery runs (`docs/launch/breadth-test.md`).
//!
//! Each application of the breadth test lives in `examples/` and is run
//! here the way a visitor would run it: the project is copied to an empty
//! directory, its migration is planned and applied, it is served, and it
//! is used over HTTP. A change to the language that breaks one of the
//! applications a visitor is pointed at fails here.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_MODEL"];

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").join("examples")
}

fn copy_into(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_into(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
}

/// A copy of `examples/<name>` with its tables created.
fn project(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_into(&examples().join(name), dir.path());
    for step in [&["check"][..], &["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path()).args(step).output().unwrap();
        assert!(
            ran.status.success(),
            "{name}: corvid {} failed:\n{}{}",
            step.join(" "),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    dir
}

fn post_form(port: u16, path: &str, body: &str) -> (u16, String) {
    let (status, _, page) = serve_support::request_as(port, "POST", path, "application/x-www-form-urlencoded", body, &[]).expect("the request completes");
    (status, page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string()))
}

fn get(port: u16, path: &str) -> String {
    let (status, _, page) = serve_support::request(port, "GET", path, "", &[]).expect("the request completes");
    assert_eq!(status, 200, "GET {path}");
    page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string())
}

#[test]
fn the_expense_tracker_numbers_its_rows_and_adds_money_exactly() {
    let dir = project("expense_tracker");
    let mut command = corvid(dir.path());
    command.args(["serve", "--for-tests", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let empty = get(port, "/");
    let first = post_form(port, "/expenses", "what=Lunch&amount=12.50&category=Food");
    let second = post_form(port, "/expenses", "what=Train&amount=48.00&category=Travel");
    let not_a_number = post_form(port, "/expenses", "what=Paper&amount=abc&category=Office");
    let no_name = post_form(port, "/expenses", "what=&amount=3&category=Food");
    let too_fine = post_form(port, "/expenses", "what=Tip&amount=1.005&category=Food");
    let page = get(port, "/");
    let _ = child.kill();
    let _ = child.wait();

    assert!(empty.contains("Total: 0"), "{empty}");
    // The table numbers each row.
    assert!(first.0 == 200 && first.1.contains("Added expense 1"), "{first:?}");
    assert!(second.0 == 200 && second.1.contains("Added expense 2"), "{second:?}");
    // An amount that is not a number is the program's own message, and an
    // empty name is refused by the field's rule, with the field named.
    assert!(not_a_number.0 == 400 && not_a_number.1.contains("amount"), "{not_a_number:?}");
    assert_eq!(no_name.0, 400, "{no_name:?}");
    assert!(no_name.1.contains("what") && no_name.1.contains("1 to 80 characters"), "{no_name:?}");
    // An amount the page could not show in dollars is refused where it
    // arrives, so the page that lists expenses stays up.
    assert!(too_fine.0 == 400 && too_fine.1.contains("at most 2 decimal places"), "{too_fine:?}");
    // Cents stay exact, and each category has its own total.
    assert!(page.contains("Total: 60.50"), "{page}");
    assert!(page.contains("<td>Food</td><td>$12.50</td>") && page.contains("<td>Travel</td><td>$48.00</td>") && page.contains("<td>Office</td><td>$0.00</td>"), "{page}");
    assert!(page.contains("<td>1</td><td>Lunch</td><td>12.50</td><td>Food</td>"), "{page}");
}

#[test]
fn the_reading_list_summarises_a_recorded_book_and_keeps_one_it_cannot() {
    let dir = project("reading_summaries");
    let mut command = corvid(dir.path());
    command.args(["serve", "--for-tests", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let recorded = post_form(port, "/books", "title=Dune&author=Frank+Herbert");
    let unseen = post_form(port, "/books", "title=Middlemarch&author=George+Eliot");
    let finished = post_form(port, "/finish", "id=2");
    let missing = post_form(port, "/finish", "id=9");
    let page = get(port, "/");
    let found = get(port, "/search?term=Dune");
    let _ = child.kill();
    let _ = child.wait();

    assert!(recorded.0 == 200 && recorded.1.contains("Added Dune"), "{recorded:?}");
    assert!(unseen.0 == 200 && unseen.1.contains("Added Middlemarch"), "a book no answer is recorded for is still kept: {unseen:?}");
    assert!(finished.1.contains("Finished Middlemarch"), "{finished:?}");
    assert!(missing.1.contains("There is no book 9"), "{missing:?}");
    // The model's answer is a typed record: its sentence and its verdict
    // are two fields, each shown in its own column.
    assert!(page.contains("<td>A young noble is thrown into a desert planet's war over the spice that runs an empire.</td><td>worth reading</td><td>to read</td>"), "{page}");
    assert!(page.contains("<td>Middlemarch</td><td>George Eliot</td><td></td><td>not summarised yet</td><td>finished</td>"), "{page}");
    assert!(page.contains("1 still to read"), "{page}");
    assert!(found.contains("<td>Dune</td>") && !found.contains("Middlemarch"), "{found}");
}

#[test]
fn the_booking_page_refuses_a_clash_however_the_time_is_written() {
    let dir = project("room_bookings");
    let mut command = corvid(dir.path());
    command.args(["serve", "--for-tests", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let book = |starts: &str, who: &str| post_form(port, "/book", &format!("room=Blue+room&starts={}&who={who}", starts.replace('+', "%2B").replace(':', "%3A")));
    let first = book("2030-03-30T09:00:00+02:00", "Ana");
    // The same moment, written in UTC.
    let clash = book("2030-03-30T07:00:00Z", "Ben");
    let later = book("2030-03-30T10:00:00+02:00", "Ben");
    let past = book("2020-01-01T10:00:00Z", "Old");
    let nonsense = book("tomorrow at nine", "Cy");
    let page = get(port, "/");
    let _ = child.kill();
    let _ = child.wait();

    // The day before the clocks change in Berlin, so 07:00 UTC is 08:00 there.
    assert!(first.1.contains("Booked Blue room for 2030-03-30 08:00 in Berlin"), "{first:?}");
    assert!(clash.1.contains("Blue room is already booked then by Ana"), "{clash:?}");
    assert!(later.1.contains("Booked Blue room for 2030-03-30 09:00 in Berlin"), "{later:?}");
    // The form's field is an `Instant`: text that is not one never reaches the route.
    assert!(nonsense.0 == 400 && nonsense.1.contains("starts"), "{nonsense:?}");
    assert!(past.0 == 200, "{past:?}");
    // What is coming up, in order, without the booking in the past.
    let ana = page.find("<td>Ana</td>").expect("Ana's booking is listed");
    let ben = page.find("<td>Ben</td>").expect("Ben's booking is listed");
    assert!(ana < ben, "{page}");
    assert!(!page.contains("<td>Old</td>"), "{page}");
}

#[test]
fn the_notes_answer_with_the_note_they_came_from() {
    let dir = project("notes_with_answers");
    // A stand-in for a live model that answers by quoting the note.
    let mut command = corvid(dir.path());
    command
        .args(["serve", "--for-tests", "--listen", "127.0.0.1:0"])
        .env("CORVID_ANSWERS", "live")
        .env("CORVID_MODEL", "stand-in-model")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": "The dentist appointment is on Tuesday at 3pm."}"#)
        .stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let kept = post_form(port, "/notes", "text=The+dentist+appointment+is+on+Tuesday+at+3pm.");
    let other = post_form(port, "/notes", "text=The+car+insurance+renews+in+March.");
    let ask = |about: &str| serve_support::request(port, "GET", &format!("/ask?about={about}&question=When+is+my+appointment%3F"), "", &[]).expect("the request completes");
    let (status, _, answered) = ask("dentist");
    let (_, _, nothing) = ask("holiday");
    let _ = child.kill();
    let _ = child.wait();

    assert!(kept.1.contains("Kept note 1") && other.1.contains("Kept note 2"), "{kept:?} {other:?}");
    assert_eq!(status, 200, "{answered}");
    assert_eq!(answered["ok"]["value"], "The dentist appointment is on Tuesday at 3pm.", "{answered}");
    // The answer names the note it came from, and only that one.
    let sources: Vec<&str> = answered["ok"]["sources"].as_array().expect("sources").iter().filter_map(|source| source["name"].as_str()).collect();
    assert!(sources.contains(&"Note[1]") && !sources.contains(&"Note[2]"), "{sources:?}");
    assert_eq!(nothing["err"], "No note mentions holiday", "{nothing}");
}

#[test]
fn the_text_api_computes_its_statistics_through_a_python_library() {
    let dir = project("text_statistics");
    let mut command = corvid(dir.path());
    command.args(["serve", "--for-tests", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let empty = serve_support::request(port, "GET", "/stats", "", &[]).expect("answers").2;
    let posted: Vec<_> = ["one two three", "a b c d e", "hello"]
        .iter()
        .map(|body| serve_support::request(port, "POST", "/texts", &serde_json::json!({ "body": body }).to_string(), &[]).expect("answers"))
        .collect();
    let refused = serve_support::request(port, "POST", "/texts", r#"{"body":""}"#, &[]).expect("answers");
    let stats = serve_support::request(port, "GET", "/stats", "", &[]).expect("answers").2;
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(empty, serde_json::json!({"texts": 0, "mean_words": 0.0, "median_words": 0.0}));
    // Each text is numbered by the table and stored with its word count.
    assert_eq!(posted[1].2["id"], 2, "{:?}", posted[1]);
    assert_eq!(posted[1].2["words"], 5, "{:?}", posted[1]);
    assert_eq!(refused.0, 400, "an empty body breaks the field's rule: {refused:?}");
    // 3, 5 and 1 words: Python's `statistics.mean` and `statistics.median`.
    assert_eq!(stats, serde_json::json!({"texts": 3, "mean_words": 3.0, "median_words": 3.0}));
}

/// With no key, the notes example answers the one question it has a
/// recorded answer for, with the note it came from. A prompt that reads a
/// grounded table could not be answered from a recording until the model
/// was shown the rows without the moment each was read (the breadth
/// test's finding 20).
#[test]
fn the_notes_answer_from_a_recorded_answer_with_no_key() {
    let dir = project("notes_with_answers");
    let mut command = corvid(dir.path());
    command.args(["serve", "--for-tests", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let kept = post_form(port, "/notes", "text=The+dentist+appointment+is+on+Tuesday+at+3pm.");
    let ask = || serve_support::request(port, "GET", "/ask?about=dentist&question=When+is+my+appointment%3F", "", &[]).expect("the request completes").2;
    // Asked twice: the rows are read at two different moments.
    let (first, second) = (ask(), ask());
    let _ = child.kill();
    let _ = child.wait();

    assert!(kept.1.contains("Kept note 1"), "{kept:?}");
    for answered in [&first, &second] {
        assert_eq!(answered["ok"]["value"], "The dentist appointment is on Tuesday at 3pm.", "{answered}");
        assert!(answered["ok"]["sources"].as_array().is_some_and(|sources| sources.iter().any(|source| source["name"] == "Note[1]")), "{answered}");
    }
}
