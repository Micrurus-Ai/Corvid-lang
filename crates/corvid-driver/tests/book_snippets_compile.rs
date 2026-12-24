//! Phase 44a — CI guard for the book's syntax/types chapters.
//!
//! The 2026-07-09 language gap audit found docs/book chapters
//! teaching at least 20 features that do not parse. The locked
//! remediation ("implement the book") keeps every chapter honest
//! in the interim via a fence-tag convention this test enforces:
//!
//! - ```corvid           — MUST compile through `corvid_driver::compile`.
//! - ```corvid-planned   — designed-but-unimplemented syntax; MUST
//!                         sit under a nearby "Planned" marker that
//!                         names its roadmap slice, and MUST NOT
//!                         compile-check (it wouldn't).
//! - ```corvid-error E0101 — deliberately-failing example (e.g. the
//!                         quickstart's dangerous-call-without-approve
//!                         program); MUST FAIL to compile, with the
//!                         error code the fence names among its errors.
//!                         Pins the book's "does not compile" claims so
//!                         a checker regression that silently ACCEPTS
//!                         the program breaks CI, and so does an example
//!                         that fails for a reason the page is not
//!                         talking about (a typo, a renamed function).
//! - ```corvid-fragment  — illustrative fragment, not a standalone
//!                         program; skipped.
//! - ```corvid in NAME   — an excerpt that needs declarations made
//!                         elsewhere on the page. It MUST compile when
//!                         placed after the page's hidden context NAME:
//!                         an HTML comment that opens with
//!                         `<!-- corvid-context NAME` on its own line
//!                         and closes with `-->`. A reference page
//!                         declares its tables once and shows queries
//!                         against them; this keeps every such excerpt
//!                         compiled without repeating the declarations
//!                         in front of the reader.
//!
//! When a Phase 45/46 slice ships its feature, the chapter's
//! `corvid-planned` block flips to `corvid` and this guard starts
//! compiling it — the doc and the language re-converge with zero
//! extra test wiring.
//!
//! The README joined on 2026-11-28, after the B23 first-hour audit found
//! its lead example did not compile. Scope began with chapters 04 + 05
//! (the 44a slice). 44d extends the
//! same pattern to the quickstart; further chapters can join by
//! adding to `GUARDED_CHAPTERS`.

use std::fs;
use std::path::PathBuf;

#[path = "support/local_model_examples.rs"]
mod local_model_examples;

const GUARDED_CHAPTERS: &[&str] = &[
    "README.md",
    "docs/book/02-quickstart.md",
    "docs/book/03-tutorial-refund-agent.md",
    "docs/book/04-syntax.md",
    "docs/book/05-types.md",
    "docs/book/06-modules.md",
    "docs/book/07-effects.md",
    "docs/book/08-approve.md",
    "docs/book/09-grounded.md",
    "docs/book/10-agents.md",
    "docs/book/11-prompts.md",
    "docs/book/12-errors.md",
    "docs/book/13-pattern-matching.md",
    "docs/book/14-project-layout.md",
    "docs/book/15-testing.md",
    "docs/book/16-building.md",
    "docs/book/17-replay.md",
    "docs/book/18-talking-to-the-outside-world.md",
    "docs/book/19-browser-views.md",
    "docs/book/20-tables.md",
    "docs/book/21-your-first-app.md",
    "docs/guides/auth.md",
    "docs/guides/backend.md",
    "docs/guides/capabilities.md",
    "docs/guides/connectors.md",
    "docs/guides/debugging.md",
    "docs/guides/ffi-c-rust.md",
    "docs/guides/ffi-python.md",
    "docs/guides/jobs.md",
    "docs/guides/observability.md",
    "docs/guides/other-languages.md",
    "docs/guides/persistence.md",
    "docs/migration/from-python.md",
    "docs/recipes/README.md",
    "docs/reference/action-runs.md",
    "docs/reference/cryptography.md",
    "docs/reference/decimal.md",
    "docs/reference/exported-abi.md",
    "docs/reference/field-rules.md",
    "docs/reference/grammar.md",
    "docs/reference/invention-catalog.md",
    "docs/reference/inventions.md",
    "docs/reference/lexer-rules.md",
    "docs/reference/local-models.md",
    "docs/reference/package-imports.md",
    "docs/reference/recorded-answers.md",
    "docs/reference/stdlib/README.md",
    "docs/reference/stdlib/cache.md",
    "docs/reference/stdlib/db.md",
    "docs/reference/stdlib/http.md",
    "docs/reference/stdlib/io.md",
    "docs/reference/stdlib/json.md",
    "docs/reference/stdlib/rag.md",
    "docs/reference/stdlib/random.md",
    "docs/reference/stdlib/secrets.md",
    "docs/reference/stdlib/time.md",
    "docs/reference/tables.md",
    "docs/reference/text-and-encoding.md",
];

/// How far above a `corvid-planned` fence the word "Planned" must
/// appear (in lines). Generous enough for a marker + blank line +
/// prose sentence; tight enough that a stray planned block can't
/// borrow a marker from an unrelated section.
const PLANNED_MARKER_WINDOW: usize = 12;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("corvid-driver sits two levels below the repo root")
        .to_path_buf()
}

struct Fence {
    tag: String,
    start_line: usize,
    body: String,
}

/// Extract fenced code blocks whose info string starts with `corvid`.
fn corvid_fences(markdown: &str) -> Vec<Fence> {
    let mut fences = Vec::new();
    let mut in_fence: Option<(String, usize, Vec<String>)> = None;
    for (idx, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some((tag, start, body)) = in_fence.as_mut() {
            if trimmed.starts_with("```") {
                fences.push(Fence {
                    tag: tag.clone(),
                    start_line: *start,
                    body: body.join("\n"),
                });
                in_fence = None;
            } else {
                body.push(line.to_string());
            }
            continue;
        }
        if let Some(info) = trimmed.strip_prefix("```") {
            let info = info.trim();
            if info.starts_with("corvid") {
                in_fence = Some((info.to_string(), idx + 1, Vec::new()));
            } else if !info.is_empty() {
                // Non-corvid language fence (sh, toml, …) — skip until close.
                in_fence = Some(("__skip__".to_string(), idx + 1, Vec::new()));
            } else {
                // Bare ``` fence — also skip, but flag via tag so the
                // convention test can reject untagged corvid-looking code.
                in_fence = Some(("__bare__".to_string(), idx + 1, Vec::new()));
            }
        }
    }
    fences.retain(|f| f.tag.starts_with("corvid") || f.tag == "__bare__");
    fences
}

/// The hidden contexts of a page, by name: each `<!-- corvid-context
/// NAME` comment's lines up to its closing `-->`.
fn contexts(markdown: &str) -> std::collections::HashMap<String, String> {
    let mut found = std::collections::HashMap::new();
    let mut open: Option<(String, Vec<&str>)> = None;
    for line in markdown.lines() {
        match open.as_mut() {
            Some((name, body)) => {
                if line.trim() == "-->" {
                    found.insert(name.clone(), body.join("
"));
                    open = None;
                } else {
                    body.push(line);
                }
            }
            None => {
                if let Some(name) = line.trim().strip_prefix("<!-- corvid-context ") {
                    open = Some((name.trim().to_string(), Vec::new()));
                }
            }
        }
    }
    found
}

/// Compile `source` as a saved file, the way `corvid check` compiles what
/// a reader saves, so its imports resolve.
fn compile_as_a_file(source: &str) -> Result<(), Vec<corvid_driver::Diagnostic>> {
    let saved = tempfile::tempdir().expect("a directory for the example");
    let path = saved.path().join("main.cor");
    std::fs::write(&path, source).expect("write the example");
    corvid_driver::compile_to_ir_with_config_at_path(source, &path, None).map(|_| ())
}

/// Hold a deliberately failing example to the error its fence names.
/// `expected` is what follows `corvid-error` in the fence: an error code.
fn fails_with(expected: &str, source: &str) -> Result<(), String> {
    let compiled = corvid_driver::compile(source);
    if compiled.ok() {
        return Err("`corvid-error` block COMPILED CLEAN. The page claims this program does not compile; either a checker regression now accepts it (fix the checker) or the example is stale (fix the page).".to_string());
    }
    let said: Vec<String> = compiled.diagnostics.iter().map(|d| format!("{} {}", d.code, d.message)).collect();
    if expected.is_empty() {
        return Err(format!("`corvid-error` block does not name the error it shows. Write the code after the tag (`corvid-error E0101`). It fails with:\n  {}", said.join("\n  ")));
    }
    if compiled.diagnostics.iter().any(|d| d.code == expected) {
        return Ok(());
    }
    Err(format!("`corvid-error {expected}` block fails, and not with {expected}. It fails with:\n  {}", said.join("\n  ")))
}

#[test]
fn every_corvid_block_in_guarded_chapters_compiles() {
    let root = repo_root();
    let mut failures = Vec::new();
    for chapter in GUARDED_CHAPTERS {
        let path = root.join(chapter);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {chapter}: {e}"));
        let contexts = contexts(&text);
        let fences = corvid_fences(&text);
        if *chapter == "docs/reference/local-models.md" {
            local_model_examples::check_page(&fences, &mut failures);
        }
        for fence in fences {
            match fence.tag.as_str() {
                excerpt if excerpt.starts_with("corvid in ") => {
                    let name = excerpt["corvid in ".len()..].trim();
                    match contexts.get(name) {
                        None => failures.push(format!(
                            "{chapter}:{} names the context `{name}`, and the page has no `<!-- corvid-context {name}` comment",
                            fence.start_line
                        )),
                        Some(context) => {
                            if let Err(diagnostics) = compile_as_a_file(&format!("{context}

{}
", fence.body)) {
                                failures.push(format!(
                                    "{chapter}:{} excerpt does not compile after its context `{name}`:
{diagnostics:#?}",
                                    fence.start_line
                                ));
                            }
                        }
                    }
                }
                "corvid" => {
                    let compiled = corvid_driver::compile(&fence.body);
                    if !compiled.ok() {
                        failures.push(format!(
                            "{chapter}:{} — `corvid` block fails to compile:\n{:#?}",
                            fence.start_line, compiled.diagnostics
                        ));
                    }
                }
                "corvid interp" => {
                    // Compiled as a file, the way `corvid check` compiles
                    // what a reader saves: an example that imports the
                    // standard library (`import "std:ui" as ui`) resolves
                    // only when it has a path to resolve from.
                    if let Err(diagnostics) = compile_as_a_file(&fence.body) {
                        failures.push(format!(
                            "{chapter}:{} interpreter example failed to lower:\n{diagnostics:#?}",
                            fence.start_line
                        ));
                    }
                }
                failing if failing.starts_with("corvid-error") => {
                    let expected = failing["corvid-error".len()..].trim();
                    if let Err(why) = fails_with(expected, &fence.body) {
                        failures.push(format!("{chapter}:{} {why}", fence.start_line));
                    }
                }
                _ => {}
            }
        }
    }
    assert!(
        failures.is_empty(),
        "book blocks tagged `corvid` must compile through the driver \
         (retag deliberately-unimplemented syntax as `corvid-planned` \
         under a Planned marker, or fix the snippet):\n\n{}",
        failures.join("\n\n")
    );
}

#[test]
fn every_planned_block_sits_under_a_planned_marker() {
    let root = repo_root();
    let mut violations = Vec::new();
    for chapter in GUARDED_CHAPTERS {
        let path = root.join(chapter);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {chapter}: {e}"));
        let lines: Vec<&str> = text.lines().collect();
        for fence in corvid_fences(&text) {
            if fence.tag != "corvid-planned" {
                continue;
            }
            let fence_idx = fence.start_line - 1;
            let window_start = fence_idx.saturating_sub(PLANNED_MARKER_WINDOW);
            let has_marker = lines[window_start..fence_idx]
                .iter()
                .any(|l| l.contains("Planned"));
            if !has_marker {
                violations.push(format!(
                    "{chapter}:{} — `corvid-planned` block has no \"Planned\" \
                     marker within the preceding {PLANNED_MARKER_WINDOW} lines",
                    fence.start_line
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "planned blocks must be visibly marked so readers know the \
         syntax is not yet shipped:\n\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_bare_fences_hide_corvid_code() {
    let root = repo_root();
    let mut violations = Vec::new();
    for chapter in GUARDED_CHAPTERS {
        let path = root.join(chapter);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {chapter}: {e}"));
        for fence in corvid_fences(&text) {
            if fence.tag == "__bare__" {
                violations.push(format!(
                    "{chapter}:{} — untagged ``` fence; tag it `corvid`, \
                     `corvid-planned`, `corvid-fragment`, or a non-corvid \
                     language so the guard knows how to treat it",
                    fence.start_line
                ));
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

/// The hidden-context mechanism itself: a context is read by its name,
/// an excerpt compiles only with the declarations it depends on, and an
/// excerpt that is wrong fails even with them.
#[test]
fn an_excerpt_is_compiled_after_its_named_context() {
    let page = "\
# A page

<!-- corvid-context library
database library:
    engine: sqlite
    location: \"library.sqlite\"

table Shelf:
    key shelf: Int
    title: String
-->

<!-- corvid-context other
type Unused:
    n: Int
-->
";
    let found = contexts(page);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found["library"].starts_with("database library:") && found["library"].ends_with("title: String"), "{}", found["library"]);
    assert!(!found.contains_key("missing"));

    let excerpt = "agent titles() -> Int:\n    return Shelf.all().count()\n";
    // Alone it does not compile: `Shelf` is declared elsewhere.
    assert!(compile_as_a_file(excerpt).is_err());
    // After its context it does.
    compile_as_a_file(&format!("{}\n\n{excerpt}", found["library"])).unwrap_or_else(|e| panic!("{e:#?}"));
    // The wrong context does not help, and a wrong excerpt still fails.
    assert!(compile_as_a_file(&format!("{}\n\n{excerpt}", found["other"])).is_err());
    let wrong = "agent titles() -> Int:\n    return Shelf.all().no_such_method()\n";
    assert!(compile_as_a_file(&format!("{}\n\n{wrong}", found["library"])).is_err());
}

/// A failing example is held to why it fails: the code its fence names
/// must be among its errors. One that fails for another reason, names no
/// code, or compiles, is refused.
#[test]
fn a_failing_example_is_held_to_the_error_it_names() {
    let unapproved = "tool wire(amount: Int) -> Int dangerous\n\nagent pay(amount: Int) -> Int:\n    return wire(amount)\n";
    let code = match fails_with("", unapproved) {
        Err(why) => {
            assert!(why.contains("does not name the error"), "{why}");
            let listed = why.split("fails with:").nth(1).expect("the errors are listed");
            listed.split_whitespace().next().expect("a code").to_string()
        }
        Ok(()) => panic!("an example that names no error passed"),
    };
    assert_eq!(fails_with(&code, unapproved), Ok(()));
    // The same example with a typo fails too, but for another reason.
    let typo = unapproved.replace("return wire(amount)", "return wire(amount");
    let why = fails_with(&code, &typo).expect_err("a typo is not the error the page shows");
    assert!(why.contains(&format!("not with {code}")), "{why}");
    // And one that compiles is refused whatever it names.
    let fine = "agent main() -> Int:\n    return 1\n";
    assert!(fails_with(&code, fine).expect_err("it compiles").contains("COMPILED CLEAN"));
}

/// A block that declares a `server` looks like a program a reader can save
/// and serve, so it is compiled, never skipped as a fragment. The browser
/// chapter's first example did not serve as printed while it was a
/// fragment: it had no `traces:` line, and nothing compiled it. The one
/// fragment allowed a `server` is a file of a larger project, which says
/// so by importing a file beside it.
#[test]
fn a_block_that_declares_a_server_is_compiled() {
    let root = repo_root();
    let mut skipped = Vec::new();
    for chapter in GUARDED_CHAPTERS {
        let text = fs::read_to_string(root.join(chapter)).unwrap_or_else(|e| panic!("cannot read {chapter}: {e}"));
        for fence in corvid_fences(&text) {
            let declares_a_server = fence.body.lines().any(|line| line.starts_with("server "));
            let part_of_a_project = fence.body.lines().any(|line| line.starts_with("import \"./"));
            if fence.tag == "corvid-fragment" && declares_a_server && !part_of_a_project {
                skipped.push(format!(
                    "{chapter}:{} declares a `server` in a `corvid-fragment`, which nothing compiles; make it a whole program and tag it `corvid interp`",
                    fence.start_line
                ));
            }
        }
    }
    assert!(skipped.is_empty(), "{}", skipped.join("\n"));
}
