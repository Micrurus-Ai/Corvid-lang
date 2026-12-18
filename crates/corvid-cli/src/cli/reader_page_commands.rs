//! Every `corvid ...` command a reader page shows is one `corvid` takes.
//!
//! Each command line in any fenced block of a page a person reads is parsed by
//! the real command-line definition, the same one `main` parses with. A
//! command, subcommand, flag or value the binary would refuse fails the
//! test, with the page and line.
//!
//! Found 2026-12-17: the auth guide showed four flags that do not exist,
//! and the earlier check covered only the CLI reference and the jobs guide,
//! and read help text instead of parsing.

use std::path::{Path, PathBuf};

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::CommandFactory;

use crate::cli::help_groups;
use crate::cli::root::Cli;

/// Folders and files that are records of work, not pages a person reads to
/// use Corvid. They describe what was planned or what happened at the time,
/// so a command in them may name what no longer exists, on purpose.
const NOT_READER_PAGES: &[&str] = &[
    // The record of each slice, as it was when it merged.
    "dev-log/",
    // Pages kept for history.
    "docs/archive/",
    // Designs, some for commands not built yet.
    "docs/proposals/",
    // The roadmap's checklists and their history.
    "docs/roadmap/",
    "docs/backend-ai-roadmap.md",
    "docs/frontend-roadmap.md",
    "docs/phase-43-market-readiness.md",
    // Plans for each phase of work, as written then.
    "docs/phases/",
    // The launch plan and its lists.
    "docs/launch/",
    // How the project works inside, for its maintainers.
    "docs/internals/",
    // Notes about the project's own process.
    "docs/meta/",
    // Release notes say what one past release shipped.
    "docs/releases/",
];

#[path = "../../tests/support/reader_lines.rs"]
mod reader_lines;
use reader_lines::{Fences, Line};

/// One `corvid` command on a reader page.
struct Shown {
    page: String,
    line: usize,
    words: Vec<String>,
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The reader pages: the README, `docs/` and `learnings/`, less the records,
/// and the READMEs next to the examples and benchmarks.
fn reader_pages() -> Vec<String> {
    let root = repository();
    let mut pages = vec!["README.md".to_string()];
    for folder in ["docs", "learnings", "examples", "benches"] {
        let mut stack = vec![root.join(folder)];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_symlink() || path.ends_with("target") || path.ends_with("node_modules") {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "md") {
                    if matches!(folder, "examples" | "benches") && !path.ends_with("README.md") {
                        continue;
                    }
                    let page = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                    if !NOT_READER_PAGES.iter().any(|record| page.starts_with(record)) {
                        pages.push(page);
                    }
                }
            }
        }
    }
    pages.sort();
    pages
}

/// Shell words, as a shell splits them: quotes hold spaces and are removed,
/// and `#` outside quotes starts a comment.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for letter in line.chars() {
        match quote {
            Some(open) if letter == open => quote = None,
            Some(_) => word.push(letter),
            None if letter == '"' || letter == '\'' => {
                quote = Some(letter);
                started = true;
            }
            None if letter.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            None if letter == '#' && !started => break,
            None => {
                word.push(letter);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// The words that end one command and start the next, or send its output
/// somewhere: what follows them is not an argument of `corvid`.
fn ends_the_command(word: &str) -> bool {
    matches!(word, "|" | "||" | "&&" | ";" | "&" | ">" | ">>" | "2>" | "2>&1" | "<<")
}

/// A documented command can show its choices in one line: `--format
/// mermaid|json`, `[--dry-run]`. Each choice becomes its own command.
fn choices(words: &[String]) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    for word in words {
        let word = word.trim_start_matches('[').trim_end_matches(']');
        // `a|b` is a choice; a lone `|` was already cut as a pipe. In
        // `--mode=mock|real` the choice is the value: `--mode=` stays.
        let (flag, value) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") && !flag.contains('|') => (format!("{flag}="), value),
            _ => (String::new(), word),
        };
        let options: Vec<String> = value.split('|').map(|option| format!("{flag}{option}")).collect();
        commands = commands
            .into_iter()
            .flat_map(|prefix| {
                options.iter().map(move |option| {
                    let mut next = prefix.clone();
                    next.push(option.clone());
                    next
                })
            })
            .collect();
    }
    commands
}

/// A shell line or help example may hold several commands. Benchmarks
/// also show TOML such as `corvid = "rejected"`, which is data.
fn collect_commands(shown: &mut Vec<Shown>, page: &str, line: usize, text: &str) {
    let words = shell_words(text);
    for command in words.split(|word| ends_the_command(word)) {
        if command.first().is_some_and(|word| word == "corvid") && !command.get(1).is_some_and(|word| word == "=") {
            for words in choices(command) {
                shown.push(Shown { page: page.to_string(), line, words });
            }
        }
    }
}

/// Each `corvid` command in a page's fenced blocks. A line may continue on
/// the next with `\`, and may hold more than one command (`corvid new hello
/// && cd hello && corvid run`). In a `console` block a command follows a
/// `$ ` prompt, and a line without one is what the command printed.
fn shown_commands(page: &str, text: &str) -> Vec<Shown> {
    let mut shown = Vec::new();
    let mut fences = Fences::default();
    let mut pending: Option<(usize, String)> = None;
    for (at, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        let Line::Code(language) = fences.read(line) else {
            pending = None;
            continue;
        };
        let (start, joined) = match pending.take() {
            Some((start, so_far)) => (start, format!("{so_far} {trimmed}")),
            None => {
                let command = match trimmed.strip_prefix("$ ") {
                    Some(command) => command,
                    None if language == "console" => continue,
                    None => trimmed,
                };
                (at + 1, command.to_string())
            }
        };
        if let Some(rest) = joined.strip_suffix('\\') {
            pending = Some((start, rest.trim_end().to_string()));
            continue;
        }
        collect_commands(&mut shown, page, start, &joined);
    }
    shown
}

/// Whether a refusal is only about a placeholder such as `<n>` that the page
/// writes where a reader puts a number: the shape is right, and the reader's
/// own value is what will be checked.
fn refuses_only_a_placeholder(error: &clap::Error) -> bool {
    matches!(error.kind(), ErrorKind::InvalidValue | ErrorKind::ValueValidation)
        && matches!(
            error.get(ContextKind::InvalidValue),
            Some(ContextValue::String(value)) if value.starts_with('<') && value.ends_with('>')
        )
}

/// `None` when `corvid` takes the command; otherwise why not.
fn refusal(root: &clap::Command, words: &[String]) -> Option<String> {
    match root.clone().try_get_matches_from(words) {
        Ok(_) => None,
        Err(error) => match error.kind() {
            ErrorKind::DisplayHelp | ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => None,
            _ if refuses_only_a_placeholder(&error) => None,
            // The error's first paragraph: what is wrong, and for a missing
            // argument, which one.
            _ => Some(
                error
                    .render()
                    .to_string()
                    .lines()
                    .take_while(|line| !line.trim().is_empty())
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_start_matches("error: ")
                    .to_string(),
            ),
        },
    }
}

/// The whole argument tree is large; it is built and walked on a thread
/// with room for it, as `main` builds it.
fn with_the_real_command_line<T: Send + 'static>(work: impl FnOnce(clap::Command) -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || work(help_groups::grouped(Cli::command())))
        .expect("a thread")
        .join()
        .expect("the check")
}

#[test]
fn every_corvid_command_on_a_reader_page_is_one_corvid_takes() {
    let root = repository();
    let shown: Vec<Shown> = reader_pages()
        .iter()
        .flat_map(|page| shown_commands(page, &std::fs::read_to_string(root.join(page)).unwrap()))
        .collect();
    assert!(shown.len() > 300, "the reader pages' commands were found ({})", shown.len());
    eprintln!("checking {} commands", shown.len());
    with_the_real_command_line(move |command_line| check_commands(&command_line, &shown));
}

fn check_commands(root: &clap::Command, shown: &[Shown]) {
    let wrong = shown.iter().filter_map(|example| {
        refusal(root, &example.words).map(|why| format!("{}:{}: {why}", example.page, example.line))
    }).collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{} commands need correcting:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_page_line_becomes_the_commands_it_shows() {
    let page = "```sh\n$ corvid graph [FILE] --format mermaid|json   # two forms\ncorvid connectors run [--mode=mock|real]\ncorvid new hello && cd hello && corvid run\ncorvid jobs run \\\n  --source app.cor --workers=4\necho corvid run\n```\n```text\ncorvid not-a-command\n```\n```console\n$ corvid check\ncorvid upgrade report\n```\n";
    let shown: Vec<String> = shown_commands("p.md", page).iter().map(|shown| format!("{}: {}", shown.line, shown.words.join(" "))).collect();
    assert_eq!(
        shown,
        [
            "2: corvid graph FILE --format mermaid",
            "2: corvid graph FILE --format json",
            "3: corvid connectors run --mode=mock",
            "3: corvid connectors run --mode=real",
            "4: corvid new hello",
            "4: corvid run",
            "5: corvid jobs run --source app.cor --workers=4",
            "10: corvid not-a-command",
            "13: corvid check",
        ]
    );
    assert_eq!(shell_words(r#"corvid approvals deny 1 --reason "not this month" # why"#), ["corvid", "approvals", "deny", "1", "--reason", "not this month"]);
}

#[test]
fn the_real_command_line_refuses_what_does_not_exist() {
    let refusals = with_the_real_command_line(|command_line| {
        [vec!["corvid", "jobs", "inspect", "7"], vec!["corvid", "serve", "--no-such-flag"], vec!["corvid", "no-such-command"], vec!["corvid", "jobs", "inspect", "--job", "<id>"]]
            .into_iter()
            .map(|words| refusal(&command_line, &words.into_iter().map(String::from).collect::<Vec<_>>()).is_some())
            .collect::<Vec<_>>()
    });
    assert_eq!(refusals, [true, true, true, false]);
}

#[test]
fn commands_in_unlabelled_and_other_fences_and_readmes_are_checked() {
    let pages = reader_pages();
    for dir in ["examples/", "benches/"] {
        assert!(pages.iter().any(|page| page.starts_with(dir) && page.ends_with("/README.md")), "{dir}");
    }
    let data = "```toml\ncorvid = \"rejected\"\n```\n```\ncd hello && corvid check\n```";
    let shown = shown_commands("p.md", data);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].words, ["corvid", "check"]);
    for fence in ["```", "```text", "```powershell", "~~~other"] {
        let page = format!("{fence}\ncorvid serve --no-such-flag\n{}", &fence[..3]);
        let shown = shown_commands("p.md", &page);
        assert_eq!(shown.len(), 1, "{fence}");
        assert_eq!(shown[0].line, 2);
    }
}

/// Render the same command tree that serves --help. Read both standalone
/// examples and command references in backticks in a longer explanation.
fn help_examples(command: &mut clap::Command, path: &str, examples: &mut Vec<Shown>) {
    let help = command.render_long_help().to_string();
    let page = format!("{path} --help");
    for (index, line) in help.lines().enumerate() {
        for example in std::iter::once(line.trim()).chain(line.split('`').skip(1).step_by(2)) {
            let example = example.strip_prefix("$ ").unwrap_or(example);
            if example.starts_with("corvid ") {
                // Supply one real command name for the root help template.
                let example = example.replace("corvid <command> ", "corvid serve ");
                collect_commands(examples, &page, index + 1, &example);
            }
        }
    }
    for child in command.get_subcommands_mut() {
        let path = format!("{path} {}", child.get_name());
        help_examples(child, &path, examples);
    }
}

#[test]
fn commands_in_help_use_the_real_command_line() {
    with_the_real_command_line(|mut root| {
        let mut examples = Vec::new();
        help_examples(&mut root, "corvid", &mut examples);
        assert!(examples.iter().any(|e| e.page == "corvid serve --help"));
        eprintln!("checking {} help examples", examples.len());
        check_commands(&root, &examples);
    });
}
