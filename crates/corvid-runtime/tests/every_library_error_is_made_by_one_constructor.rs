//! Every error that comes from the HTTP library or the Postgres driver
//! becomes text in one place, `library_error::message`, which shows each
//! address without its user name, password and query (readiness 635).
//!
//! A library writes the address it was given into its error. Before, each
//! call formatted that error itself, and the ones that forgot to strip
//! the address printed a password or a key into a message, a log and a
//! trace. This test reads the source of every crate and fails on a call
//! whose error is turned into text any other way, so a new call cannot
//! quietly print what the library wrote.
//!
//! What it reads, in a file that uses the library:
//!
//! - **HTTP** (`reqwest`): each call that can fail with the library's
//!   error (`.send()`, `.text()`, `.json()`, `.bytes()`, `.chunk()`,
//!   `.error_for_status()`, `.execute(request)`) must hand its error to
//!   the constructor in a `.map_err(...)` on the call itself, or drop it.
//!   A request's `.build()` is held the same way when it has a `.map_err`.
//! - **Postgres**: each `.connect(...)`, and each function or closure that
//!   takes a `postgres::Error`, must call the constructor.
//!
//! It is a scan of source text, so it holds the shapes above and no
//! others: an error kept in a variable and formatted later is refused
//! outright (the error must become text at the call), and a stream's
//! items (`bytes_stream`) are not seen. `llm/sse.rs` reads those and is
//! checked by name below.

use std::path::{Path, PathBuf};

/// What a `.map_err(...)` must mention: the constructor, one of the two
/// functions in `http_trust.rs` that call it after checking for a refused
/// certificate, or `connect_failure` in `tables/postgres.rs`, which makes
/// each cause of a failed connection through it.
const THROUGH_THE_CONSTRUCTOR: &[&str] = &["library_error::message(", "http_trust::send_failure(", "http_trust::refused_or(", "send_failure(", "refused_or(", "connect_failure("];

/// Calls on a response or a request that fail with the HTTP library's
/// own error.
const HTTP_CALLS: &[&str] = &[".send()", ".text()", ".json()", ".bytes()", ".chunk()", ".error_for_status()", ".execute(request)", ".build()"];

/// Files whose every match of the scan is something else, each with why.
const NOT_A_LIBRARY_ERROR: &[(&str, &str)] = &[];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("crates directory").to_path_buf()
}

fn rust_files_under(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files_under(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn relative(path: &Path) -> String {
    path.strip_prefix(crates_dir()).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// `source` without its unit tests and without comments, which may name
/// a call in words.
fn code_of(source: &str) -> String {
    // A file's unit tests are a `#[cfg(test)]` on a `mod`; the same mark
    // on anything else leaves the code after it to be read.
    let tests_start = source.match_indices("#[cfg(test)]").find(|(at, mark)| source[at + mark.len()..].trim_start().starts_with("mod ")).map(|(at, _)| at);
    let code = &source[..tests_start.unwrap_or(source.len())];
    code.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// The text between the bracket that opens at `open` and its match, and
/// where the match ends.
fn bracketed(text: &str, open: usize) -> Option<(&str, usize)> {
    let (opening, closing) = match text[open..].chars().next()? {
        '(' => ('(', ')'),
        '{' => ('{', '}'),
        _ => return None,
    };
    let mut depth = 0usize;
    for (index, c) in text[open..].char_indices() {
        if c == opening {
            depth += 1;
        } else if c == closing {
            depth -= 1;
            if depth == 0 {
                return Some((&text[open + 1..open + index], open + index + 1));
            }
        }
    }
    None
}

/// Whether the function or the closure `name`, declared in `code`, calls
/// the constructor: `fn name(...) { ... }`, or `let name = |...| ...;`.
fn function_calls_the_constructor(code: &str, name: &str) -> bool {
    let through = |body: &str| THROUGH_THE_CONSTRUCTOR.iter().any(|through| body.contains(through));
    if let Some(declared) = code.find(&format!("fn {name}(")) {
        let Some(body_open) = code[declared..].find('{').map(|at| at + declared) else { return false };
        return bracketed(code, body_open).is_some_and(|(body, _)| through(body));
    }
    let Some(declared) = code.find(&format!("let {name} = |")) else { return false };
    let end = code[declared..].find(";\n").map_or(code.len(), |end| declared + end);
    through(&code[declared..end])
}

/// Whether what a `.map_err(` was given makes the error's text through
/// the constructor: it calls it, or it names a function of the same file
/// that does.
fn handler_is_through_the_constructor(code: &str, handler: &str) -> bool {
    let handler = handler.trim();
    if THROUGH_THE_CONSTRUCTOR.iter().any(|through| handler.contains(through)) {
        return true;
    }
    let is_a_name = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if is_a_name(handler) {
        return function_calls_the_constructor(code, handler);
    }
    // `|e| connect_error(e, tls)`: a function of this file, called.
    handler.match_indices('(').any(|(open, _)| {
        let name_start = handler[..open].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |at| at + 1);
        let name = &handler[name_start..open];
        is_a_name(name) && function_calls_the_constructor(code, name)
    })
}

/// What is wrong with how the result of the call that starts at `call`
/// and ends at `after` is handled, if anything.
fn problem_after_call(code: &str, call: usize, mut after: usize, only_when_mapped: bool) -> Option<&'static str> {
    loop {
        let rest = code[after..].trim_start();
        after = code.len() - rest.len();
        if let Some(rest) = rest.strip_prefix(".await") {
            after = code.len() - rest.len();
            continue;
        }
        // The call is the last thing in a closure or an argument, so its
        // result is the enclosing call's: read on after that one closes.
        if rest.starts_with(')') {
            after += 1;
            continue;
        }
        // The result is passed on unchanged to the next call in the chain.
        if let Some(through) = [".and_then(", ".map(", ".inspect_err("].into_iter().find(|through| rest.starts_with(through)) {
            let (_, end) = bracketed(code, after + through.len() - 1)?;
            after = end;
            continue;
        }
        if rest.starts_with(".map_err(") {
            let (handler, _) = bracketed(code, after + ".map_err".len())?;
            return (!handler_is_through_the_constructor(code, handler)).then_some("its `.map_err` makes the error's text itself");
        }
        if only_when_mapped {
            return None;
        }
        if rest.starts_with('?') {
            return Some("its error leaves through `?` as the library made it");
        }
        if rest.starts_with(".unwrap()") || rest.starts_with(".expect(") {
            return Some("its error is printed whole if it fails");
        }
        // Another method: the error is dropped (`.ok()`,
        // `.unwrap_or_default()`), or this was not the library's call.
        if rest.starts_with('.') {
            return None;
        }
        // `let _ = ...;` on one line: the result is thrown away.
        let line_start = code[..call].rfind('\n').map_or(0, |at| at + 1);
        if rest.starts_with(';') && code[line_start..call].trim_start().starts_with("let _ =") {
            return None;
        }
        return Some("its result is kept and its error turned into text somewhere else");
    }
}

/// Every problem the scan finds in `code`, as `(line, call, problem)`.
fn problems(code: &str) -> Vec<(usize, String, &'static str)> {
    let mut found = Vec::new();
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    if code.contains("reqwest") {
        for call in HTTP_CALLS {
            for (at, _) in code.match_indices(call) {
                if let Some(problem) = problem_after_call(code, at, at + call.len(), *call == ".build()") {
                    found.push((line_of(at), call.to_string(), problem));
                }
            }
        }
        // `.json::<T>()`, written with its type.
        for (at, _) in code.match_indices(".json::<") {
            let Some(end) = code[at..].find(">()").map(|end| at + end + 3) else { continue };
            if let Some(problem) = problem_after_call(code, at, end, false) {
                found.push((line_of(at), ".json::<T>()".to_string(), problem));
            }
        }
    }
    if code.contains("postgres") {
        for call in ["config.connect(", "Client::connect("] {
            for (at, _) in code.match_indices(call) {
                let Some((_, end)) = bracketed(code, at + call.len() - 1) else { continue };
                if let Some(problem) = problem_after_call(code, at, end, false) {
                    found.push((line_of(at), format!("{call}...)"), problem));
                }
            }
        }
        // A function or a closure that takes the driver's error.
        for (at, name) in code.match_indices("postgres::Error") {
            let after = at + name.len();
            let through = match code[after..].chars().next() {
                // A closure: its body runs to the end of the statement.
                Some('|') => {
                    let end = code[after..].find(';').map_or(code.len(), |end| after + end);
                    THROUGH_THE_CONSTRUCTOR.iter().any(|through| code[after..end].contains(through))
                }
                // A function's parameter: its body opens at the end of a line.
                Some(',' | ')') => {
                    let Some(body_open) = code[after..].find("{\n").map(|open| after + open) else { continue };
                    bracketed(code, body_open).is_some_and(|(body, _)| THROUGH_THE_CONSTRUCTOR.iter().any(|through| body.contains(through)))
                }
                // Named some other way, such as a result's type.
                _ => continue,
            };
            if !through {
                found.push((line_of(at), name.to_string(), "it takes the driver's error and does not make its text through the constructor"));
            }
        }
    }
    found
}

#[test]
fn no_library_error_becomes_text_outside_the_constructor() {
    let mut files = Vec::new();
    let crates = crates_dir();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files_under(&entry.path().join("src"), &mut files);
    }
    files.sort();
    let mut refused = Vec::new();
    let mut read = 0;
    for file in &files {
        let name = relative(file);
        if NOT_A_LIBRARY_ERROR.iter().any(|(listed, _)| *listed == name) {
            continue;
        }
        let code = code_of(&std::fs::read_to_string(file).unwrap());
        if code.contains("reqwest") || code.contains("postgres") {
            read += 1;
        }
        for (line, call, problem) in problems(&code) {
            refused.push(format!("{name}:{line}: `{call}`: {problem}"));
        }
    }
    assert!(read > 20, "the scan read the files that use the libraries ({read})");
    assert!(
        refused.is_empty(),
        "a library's error is turned into text outside `library_error::message`, so it can print the address it was given, \
         password and key included. Hand the error to the constructor in a `.map_err` on the call:\n{}",
        refused.join("\n")
    );
}

/// The functions other files may call in place of the constructor call it
/// themselves, and the reader of a model's stream does too.
#[test]
fn the_functions_that_stand_in_for_the_constructor_call_it() {
    let source = |file: &str| code_of(&std::fs::read_to_string(crates_dir().join(file)).unwrap());
    let trust = source("corvid-runtime/src/http_trust.rs");
    assert!(function_calls_the_constructor(&trust, "send_failure") || function_calls_the_constructor(&trust, "refused_or"));
    assert!(function_calls_the_constructor(&trust, "refused_or"), "`refused_or` makes the error's text through the constructor");
    // Every text `connect_failure` makes of the driver's error and of a
    // cause under it is the constructor's; it writes none itself.
    let postgres = source("corvid-runtime/src/tables/postgres.rs");
    let declared = postgres.find("fn connect_failure(").expect("the one text of a failed connection");
    let body_open = declared + postgres[declared..].find('{').unwrap();
    let (body, _) = bracketed(&postgres, body_open).unwrap();
    assert_eq!(body.matches("library_error::message(").count(), 3, "the server's answer, the driver's error and each cause: {body}");
    assert!(!body.contains("to_string()") && !body.contains("{error"), "no other text is made of an error: {body}");
    assert!(source("corvid-runtime/src/llm/sse.rs").contains("library_error::message("), "a stream's read error is made through the constructor");
    let runtime = source("corvid-runtime/src/library_error.rs");
    assert!(runtime.contains("corvid_text::library_error::message("), "the runtime's constructor is the shared one, with the known secrets replaced");
}

#[test]
fn the_scan_catches_each_way_of_printing_a_library_error() {
    let caught = |code: &str| !problems(code).is_empty();
    // Formatted at the call.
    assert!(caught("use reqwest;\nlet a = client.get(url).send().await.map_err(|e| format!(\"failed: {e}\"))?;"));
    // Left through `?`.
    assert!(caught("use reqwest;\nlet a = client.get(url).send().await?;"));
    // Kept, and matched on later.
    assert!(caught("use reqwest;\nmatch client.get(url).send().await {\n Err(e) => e.to_string(),\n}"));
    // Formatted at the end of a chain.
    assert!(caught("use reqwest;\nlet a = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.json()).map_err(|e| format!(\"{e}\"))?;"));
    // A typed read.
    assert!(caught("use reqwest;\nlet a = answer.json::<Value>().map_err(|e| e.to_string())?;"));
    // The driver's error, taken by a function and by a closure.
    assert!(caught("fn failed(error: tokio_postgres::Error) -> String {\n format!(\"{error}\")\n}"));
    assert!(caught("let failed = |e: tokio_postgres::Error| format!(\"cannot listen: {e}\");\n"));
    assert!(caught("use postgres;\nlet c = config.connect(postgres::NoTls).map_err(|e| anyhow!(\"{e}\"))?;"));

    let passes = |code: &str| problems(code).is_empty();
    assert!(passes("use reqwest;\nlet a = client.get(url).send().await.map_err(|e| format!(\"failed: {}\", crate::library_error::message(&e)))?;"));
    assert!(passes("use reqwest;\nlet a = client.get(url).send().await.map_err(|e| fail(crate::http_trust::send_failure(e, \"POST\")))?;"));
    assert!(passes("use reqwest;\nlet body = answer.text().await.unwrap_or_default();"));
    assert!(passes("use reqwest;\nfn told(e: reqwest::Error) -> String {\n corvid_text::library_error::message(&e)\n}\nlet a = x.send().map_err(told)?;"));
    assert!(passes("fn failed(error: tokio_postgres::Error) -> String {\n crate::library_error::message(&error)\n}"));
    assert!(passes("use reqwest;\nlet client = builder.build().expect(\"a client builds\");"));
    assert!(passes("let failed = |e: tokio_postgres::Error| format!(\"cannot listen: {}\", crate::library_error::message(&e));\n"));
    assert!(passes("use postgres;\nfn told(e: postgres::Error) -> String {\n crate::library_error::message(&e)\n}\nlet c = config.connect(postgres::NoTls).map_err(|e| told(e))?;"));
    // A closure of the same file that calls the constructor.
    assert!(passes("let failed = |e: tokio_postgres::Error| told(crate::library_error::message(&e));\nlet c = config.connect(tokio_postgres::NoTls).await.map_err(failed)?;"));
    // An error thrown away is never text.
    assert!(passes("use reqwest;\n let _ = client.post(url).send().await;\n"));
    // The call ends a closure whose result the chain hands to the constructor.
    assert!(passes("use reqwest;\nlet a = client.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| crate::library_error::message(&e))?;"));
    // Kept in a variable, to be formatted later.
    assert!(caught("use reqwest;\nlet sent = client.get(url).send().await;\n"));
    // A file that uses neither library is not read for these calls.
    assert!(passes("let sent = channel.send().unwrap();"));
}
