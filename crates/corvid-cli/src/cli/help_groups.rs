//! `corvid --help`, with its commands grouped by what a person is doing
//! (`docs/proposals/corvid-help-in-groups.md`).
//!
//! The help listed about sixty commands in one block, in the order they
//! were added. A person looking for "how do I run this" read past
//! `effect-diff` and `import-summary` to find `serve`. The commands are
//! the same; the page now puts each under the thing it is for, and shows
//! the first sentence of what it does.
//!
//! [`GROUPS`] is the one place a command's group is written. A command
//! that is in no group is still listed, under "Other", so a new command
//! is never missing from the help; a test fails until it is given a group.

use clap::Command;

/// Each group's heading and its commands, in the order they are shown.
pub(crate) const GROUPS: &[(&str, &[&str])] = &[
    ("Start", &["new", "doctor", "tour", "repl"]),
    ("Write and check", &["check", "fmt", "test", "verify", "graph", "launch-check"]),
    ("Run", &["run", "serve", "act", "dev", "build"]),
    ("Database and background work", &["migrate", "keys", "jobs", "schedule"]),
    ("AI calls", &["replay", "trace", "eval", "eval-drift", "eval-from-feedback", "cost-frontier", "routing-report", "observe"]),
    ("People and approvals", &["auth", "approvals", "approver", "review-queue"]),
    ("Packages and capabilities", &["add", "remove", "update", "skill", "mcp", "add-dimension", "connectors", "package"]),
    ("Ship", &["ship", "deploy", "release", "generate", "bind", "audit", "ops"]),
    ("Proof of what was built", &["abi", "contract", "claim", "bundle", "capsule", "receipt", "trace-diff", "effect-diff", "import-summary"]),
    ("Maintain", &["upgrade", "bench", "app", "beta"]),
];

/// The heading for a command that [`GROUPS`] does not name.
pub(crate) const UNGROUPED: &str = "Other";

/// The first sentence of what a command does: its help, up to the first
/// full stop that ends a sentence. A colon that introduces a list is where
/// a sentence about "what it is" ends too.
fn first_sentence(about: &str) -> String {
    let about = about.trim();
    let ends = about
        .char_indices()
        .find(|(at, letter)| matches!(letter, '.' | ':') && about[at + 1..].chars().next().is_none_or(char::is_whitespace))
        .map_or(about.len(), |(at, _)| at);
    about[..ends].to_string()
}

/// The commands of `root`, laid out under their groups.
pub(crate) fn listing(root: &Command) -> String {
    let named: Vec<(&str, String)> = root
        .get_subcommands()
        .filter(|command| !command.is_hide_set())
        .map(|command| (command.get_name(), command.get_about().map(|about| first_sentence(&about.to_string())).unwrap_or_default()))
        .collect();
    let grouped = |name: &str| GROUPS.iter().any(|(_, commands)| commands.contains(&name));
    let ungrouped: Vec<&str> = named.iter().map(|(name, _)| *name).filter(|name| !grouped(name)).collect();
    let wide = named.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut shown = String::new();
    let headed = GROUPS.iter().map(|(heading, commands)| (*heading, commands.to_vec())).chain(std::iter::once((UNGROUPED, ungrouped)));
    for (heading, commands) in headed {
        let lines: Vec<String> = commands
            .iter()
            .filter_map(|wanted| named.iter().find(|(name, _)| name == wanted))
            .map(|(name, about)| format!("  {name:<wide$}  {about}"))
            .collect();
        if !lines.is_empty() {
            shown.push_str(&format!("{heading}:\n{}\n\n", lines.join("\n")));
        }
    }
    shown.push_str("See what one command takes with `corvid <command> --help`.\n");
    shown
}

/// `root`, with its help page laid out in groups.
pub(crate) fn grouped(root: Command) -> Command {
    let commands = listing(&root);
    root.help_template(format!("{{about}}\n\nUsage: {{usage}}\n\n{commands}\nOptions:\n{{options}}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn every_command_is_in_exactly_one_group_and_every_grouped_name_is_a_command() {
        // The whole argument tree is large; it is built on a thread with
        // room for it, as `main` builds it.
        let commands: Vec<String> = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = crate::cli::root::Cli::command();
                root.get_subcommands().filter(|command| !command.is_hide_set()).map(|command| command.get_name().to_string()).collect()
            })
            .expect("a thread")
            .join()
            .expect("the commands");
        let grouped: Vec<&str> = GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
        for command in &commands {
            assert_eq!(grouped.iter().filter(|name| *name == command).count(), 1, "`{command}` must be in exactly one group of `GROUPS`");
        }
        for name in &grouped {
            assert!(commands.iter().any(|command| command == name), "`GROUPS` names `{name}`, which is not a command");
        }
    }

    #[test]
    fn a_command_is_shown_by_the_first_sentence_of_what_it_does() {
        assert_eq!(first_sentence("Scaffold a new Corvid project"), "Scaffold a new Corvid project");
        assert_eq!(first_sentence("Format Corvid source files. Defaults to project sources and tests"), "Format Corvid source files");
        assert_eq!(first_sentence("Skill maintenance: sign a skill you publish, or update one"), "Skill maintenance");
        // A full stop inside a name is not the end of a sentence.
        assert_eq!(first_sentence("Check src/main.cor or a file. Then stop"), "Check src/main.cor or a file");
    }

    #[test]
    fn a_command_in_no_group_is_still_listed() {
        let root = Command::new("corvid").subcommand(Command::new("new").about("Make a project")).subcommand(Command::new("brand-new").about("Not grouped yet"));
        let shown = listing(&root);
        assert!(shown.contains("Start:\n  new        Make a project"), "{shown}");
        assert!(shown.contains("Other:\n  brand-new  Not grouped yet"), "{shown}");
    }
}
