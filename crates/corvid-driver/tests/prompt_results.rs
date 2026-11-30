//! A prompt's result is what a model's answer is read into, as public JSON,
//! so it must be a type JSON can be read into, by the rule `T.from_json`
//! follows. A type with no such form (`RegexMatch`, `TextChunk`, `Segment`)
//! is refused when the program is checked (`E0255`), instead of failing when
//! the answer arrives.

use corvid_driver::compile_to_ir;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

fn prompt_returning(ty: &str) -> String {
    format!("type Note:\n    text: String\n\nprompt answer(q: String) -> {ty}:\n    \"Answer {{q}}\"\n\nagent main() -> Int:\n    return 1\n")
}

#[test]
fn a_result_no_answer_can_be_read_into_is_refused() {
    for ty in ["RegexMatch", "List<TextChunk>", "Option<Segment>", "Stream<TextChunk>", "List<Grounded<RegexMatch>>"] {
        let found = errors(&prompt_returning(ty));
        assert!(
            found.iter().any(|e| e.starts_with("[E0255]") && e.contains("which a model's answer cannot be read into")),
            "{ty}: {found:#?}"
        );
    }
}

#[test]
fn a_result_an_answer_can_be_read_into_is_allowed() {
    for ty in [
        "String",
        "Int",
        "Note",
        "List<Note>",
        "Stream<Note>",
        "Partial<Note>",
        "Grounded<String>",
        "Option<Note>",
        "Result<Note, String>",
        "List<Grounded<String>>",
    ] {
        let found = errors(&prompt_returning(ty));
        assert!(!found.iter().any(|e| e.starts_with("[E0255]")), "{ty}: {found:#?}");
    }
}
