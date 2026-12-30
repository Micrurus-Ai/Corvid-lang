//! An action whose input holds a file: `corvid serve` listed it and then
//! refused every request to it, and a build failed on it (market readiness
//! item 786). It is warned about where the input is written. The program
//! itself can still call it, from a route that took the file.

use super::check;

const RECORD: &str = "type Scan:\n    @upload(max_bytes: 32, mime: \"text/csv\")\n    sheet: Upload<Csv>\n    note: String\n\n";

/// What is said of `program`: that it has no error, and its warnings.
fn warned(program: &str) -> Vec<(String, String, Option<String>)> {
    let checked = check(program);
    assert!(checked.errors.is_empty(), "{:?}", checked.errors.iter().map(|e| e.kind.message()).collect::<Vec<_>>());
    checked.warnings.iter().map(|w| (w.kind.code().to_string(), w.kind.message(), w.kind.hint())).collect()
}

#[test]
fn an_action_that_takes_a_file_is_warned_about_where_the_file_is() {
    let said = warned(&format!("traces: none\n\n{RECORD}action scan(new: Scan) -> Int requires anyone:\n    return new.sheet.size()\n"));
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "W0705");
    assert_eq!(
        said[0].1,
        "`scan` cannot be sent a file from outside the program: its input `new` takes one in field `Scan.sheet`, and an action does not take a file on either server yet"
    );
    assert!(said[0].2.as_deref().is_some_and(|hint| hint.contains("`body Upload<Format>`")), "{said:?}");

    let said = warned("traces: none\n\naction scan(sheet: Upload<Csv>) -> Int requires anyone:\n    return sheet.size()\n");
    assert!(said.iter().any(|(code, message, _)| code == "W0705" && message.contains("its input `sheet` takes one, and")), "{said:?}");
}

#[test]
fn a_route_may_call_it_with_the_file_it_took() {
    let said = warned(&format!(
        "traces: none\n\n{RECORD}action scan(new: Scan) -> Int requires anyone:\n    return new.sheet.size()\n\nserver desk:\n    timeout: 30s\n\n    @upload(max_mb: 1)\n    route POST \"/scan\" body Upload<Csv> -> json Int:\n        return scan(Scan(body, \"from the page\"))\n"
    ));
    assert_eq!(said.iter().map(|(code, ..)| code.as_str()).collect::<Vec<_>>(), ["W0705"], "{said:?}");
}

#[test]
fn an_action_with_no_file_and_an_agent_with_one_are_not_warned_about() {
    let said = warned(&format!(
        "traces: none\n\n{RECORD}action note(text: String) -> String requires anyone:\n    return text\n\nagent size_of(new: Scan) -> Int:\n    return new.sheet.size()\n"
    ));
    assert!(said.iter().all(|(code, ..)| code != "W0705"), "{said:?}");
}

/// The checker does not know a file's format, and never says so to a person.
#[test]
fn an_upload_is_named_without_an_unknown_format() {
    let checked = check("traces: none\n\nagent wrong(sheet: Upload<Csv>) -> Int:\n    return sheet\n");
    let said = checked.errors.iter().map(|e| e.kind.message()).collect::<Vec<_>>().join("\n");
    assert!(said.contains("`Upload`") && !said.contains("unknown"), "{said}");
}

/// A file that may be left out still cannot be sent, and the warning does
/// not claim that the action cannot be called at all.
#[test]
fn an_optional_file_is_warned_about_without_calling_the_action_unreachable() {
    let said = warned("traces: none\n\naction note(text: String, sheet: Option<Upload<Csv>>) -> String requires anyone:\n    return text\n");
    let about: Vec<&String> = said.iter().filter(|(code, ..)| code == "W0705").map(|(_, message, _)| message).collect();
    assert_eq!(about, ["`note` cannot be sent a file from outside the program: its input `sheet` takes one, and an action does not take a file on either server yet"]);
}
