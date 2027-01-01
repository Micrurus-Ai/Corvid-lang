//! Every command's help is in words a first-time user knows.
//!
//! `corvid replay --help` spoke of "counterfactual replay" and of a flag
//! that "becomes optional once `SchemaHeader.source_path` is populated",
//! which it had long been; others named the crate a check lives in, or the
//! project's next slice. Help is written in the doc comments of the command
//! tree, which the check of messages (`messages_name_no_internal_tasks`)
//! does not read, so it is read here as it is printed.

use clap::CommandFactory;

use crate::cli::root::Cli;

/// What only the people who built Corvid know: names from its source, its
/// own words for a piece of work, and promises with no date.
const NOT_A_USERS_WORDS: &[&str] = &[
    "SchemaHeader", "ToolCall", "LlmCall", "ApprovalRequest", "ReviewQueueRecord", "::", ".rs", "crates/", " slice", "Phase ", "v1.0", "ounterfactual",
    "ifferential", "Eventually", "becomes optional", "later version adds", "follow-up", "deterministic Rust", " IR ", "IR +", "algebraic",
];

fn help_of_every_command(command: &mut clap::Command, path: &str, read: &mut Vec<(String, String)>) {
    read.push((path.to_string(), command.render_long_help().to_string()));
    for inner in command.get_subcommands_mut() {
        let path = format!("{path} {}", inner.get_name());
        help_of_every_command(inner, &path, read);
    }
}

#[test]
fn no_help_speaks_in_the_projects_own_words() {
    // The command tree is larger than a test thread's stack, as it is larger
    // than the one `main` starts on.
    let read = std::thread::Builder::new()
        .stack_size(crate::CLI_STACK_BYTES)
        .spawn(|| {
            let mut read = Vec::new();
            help_of_every_command(&mut Cli::command(), "corvid", &mut read);
            read
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(read.len() > 100, "{} commands were read", read.len());
    let found: Vec<String> = read
        .iter()
        .flat_map(|(command, help)| help.lines().flat_map(move |line| NOT_A_USERS_WORDS.iter().filter(move |word| line.contains(**word)).map(move |word| format!("{command} --help: `{}` in: {}", word.trim(), line.trim()))))
        .collect();
    assert!(found.is_empty(), "say it in a first-time user's words:\n{}", found.join("\n"));
}
