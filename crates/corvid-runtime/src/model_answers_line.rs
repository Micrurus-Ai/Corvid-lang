//! The start-up line that says where a server's model answers come from.
//!
//! A tester started a server with no model configured and learnt it from
//! the first request that asked one. A program that asks a model is told
//! at start which model answers, that recorded answers do, or that none
//! is set and what to set. A program with no prompt is told nothing.

use std::path::Path;

use crate::llm::providers::provider_for_model;

/// The line for a server whose program has prompts (`asks_a_model`),
/// started with its recorded answers in `recorded` or with the default
/// model `default_model` (empty when none is set). `None` when the
/// program asks no model.
pub fn model_answers_line(asks_a_model: bool, recorded: Option<&Path>, default_model: &str) -> Option<String> {
    model_answers_line_with(asks_a_model, recorded, default_model, &|var| std::env::var(var).ok())
}

/// [`model_answers_line`] reading the provider's key through `env`.
fn model_answers_line_with(asks_a_model: bool, recorded: Option<&Path>, default_model: &str, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if !asks_a_model {
        return None;
    }
    // A served app giving canned answers is never silent about it.
    if let Some(dir) = recorded {
        // A folder left behind when a built server was copied: each question
        // is refused, and a `try ... else` quietly takes its other answer.
        let missing = if dir.is_dir() { "" } else { ", and there is no such folder, so no question has a recorded answer: copy the project's `answers/` there" };
        return Some(format!("  model calls answered from recorded answers ({}){missing}", dir.display()));
    }
    if default_model.is_empty() {
        return Some(
            "  no model is set: a prompt that names no model of its own fails when it is called (set CORVID_MODEL and the provider's key)".to_string(),
        );
    }
    Some(match provider_for_model(default_model) {
        Some(provider) if provider.key_required && provider.key_from(env).is_none() => format!(
            "  model calls go to {default_model}, but {} is not set: they fail until it is",
            provider.key_vars.join(" or ")
        ),
        _ => format!("  model calls go to {default_model}"),
    })
}

#[cfg(test)]
mod tests {
    use super::model_answers_line_with;
    use std::path::Path;

    fn no_key(_: &str) -> Option<String> {
        None
    }

    fn a_key(_: &str) -> Option<String> {
        Some("set".to_string())
    }

    #[test]
    fn a_program_that_asks_no_model_is_told_nothing() {
        assert_eq!(model_answers_line_with(false, None, "", &no_key), None);
        assert_eq!(model_answers_line_with(false, Some(Path::new("answers")), "claude-opus-5-5", &a_key), None);
    }

    #[test]
    fn recorded_answers_are_named_with_their_folder() {
        let dir = tempfile::tempdir().unwrap();
        let said = model_answers_line_with(true, Some(dir.path()), "", &no_key).expect("a line");
        assert_eq!(said, format!("  model calls answered from recorded answers ({})", dir.path().display()));
    }

    #[test]
    fn a_folder_of_recorded_answers_that_is_not_there_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("answers");
        let said = model_answers_line_with(true, Some(&gone), "", &no_key).expect("a line");
        assert!(said.contains(&gone.display().to_string()) && said.contains("there is no such folder, so no question has a recorded answer"), "{said}");
    }

    #[test]
    fn no_model_set_says_what_fails_and_what_to_set() {
        let said = model_answers_line_with(true, None, "", &no_key).expect("a line");
        assert!(said.contains("no model is set") && said.contains("CORVID_MODEL"), "{said}");
    }

    #[test]
    fn a_model_whose_key_is_missing_names_the_key() {
        let said = model_answers_line_with(true, None, "claude-opus-5-5", &no_key).expect("a line");
        assert!(said.contains("claude-opus-5-5") && said.contains("ANTHROPIC_API_KEY") && said.contains("not set"), "{said}");
    }

    #[test]
    fn a_model_with_its_key_is_named_alone() {
        let said = model_answers_line_with(true, None, "claude-opus-5-5", &a_key).expect("a line");
        assert_eq!(said, "  model calls go to claude-opus-5-5");
    }
}
