//! Prompt placeholder typos PT-1: a brace in a prompt's template that is a
//! near miss of one of its parameters is `E0262`, naming the parameter
//! meant, in the single template and in every role block. Every other
//! brace stays text, as the template rule says, so a JSON example compiles.

fn errors(source: &str) -> Vec<(String, String, usize)> {
    match corvid_driver::compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| (d.code.to_string(), d.message, d.span.start)).collect(),
    }
}

#[test]
fn a_typo_in_a_placeholder_is_refused_naming_the_parameter() {
    let source = "prompt summarize(article: String) -> String:\n    \"Summarize this article in three sentences: {artcle}\"\n";
    let found = errors(source);
    let (code, message, start) = found.iter().find(|(code, ..)| code == "E0262").unwrap_or_else(|| panic!("{found:#?}"));
    assert_eq!(code, "E0262");
    assert_eq!(message, "prompt `summarize` has no parameter `artcle`; did you mean `article`?");
    assert_eq!(*start, source.find('"').unwrap(), "it points at the template");
}

#[test]
fn a_typo_in_a_role_block_is_refused_too() {
    let source = "prompt reply(name: String, question: String) -> String:\n    system: \"You answer {Name} politely.\"\n    user: \"{questoin}\"\n";
    let found: Vec<String> = errors(source).into_iter().filter(|(code, ..)| code == "E0262").map(|(_, message, _)| message).collect();
    assert_eq!(
        found,
        [
            "prompt `reply` has no parameter `Name`; did you mean `name`?",
            "prompt `reply` has no parameter `questoin`; did you mean `question`?",
        ]
    );
}

#[test]
fn json_and_words_far_from_every_parameter_stay_text() {
    let source = "prompt classify(ticket: String) -> String:\n    \"Reply as {\\\"label\\\": \\\"...\\\"}. Fill in {placeholder}. Ticket: {ticket}\"\n";
    assert!(errors(source).is_empty(), "{:#?}", errors(source));
}
