//! Every runtime function code generation declares matches the runtime's
//! export of that name: the same number of parameters, and a value back
//! exactly when the export returns one. A declaration that disagrees is
//! undefined behaviour in a built program, found before only if a test
//! happened to call that function.
//!
//! The declarations are read back from a module after
//! [`declare_runtime_funcs`] fills it, so every style of declaration is
//! seen. The exports are read from the runtime's sources: each Rust
//! `#[no_mangle] extern "C"` function and each C function the runtime
//! defines. The widths of the parameters are not compared, only their
//! number, since a narrower argument in a full register is how the
//! calling convention passes a `Bool`.

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A function's shape at the boundary: how many parameters it takes and
/// whether it gives a value back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    params: usize,
    returns: bool,
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn files_under(dir: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, extension, found);
        } else if path.extension().and_then(|e| e.to_str()) == Some(extension) {
            found.push(path);
        }
    }
}

/// The text between the bracket that opens at `open` and the one that
/// closes it, and where the closing one is.
fn bracketed(text: &str, open: usize) -> Option<(&str, usize)> {
    let mut depth = 0usize;
    for (offset, c) in text[open..].char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' => {
                // `->` inside a parameter list is a function pointer's
                // return, not a closing bracket.
                if c == '>' && text[..open + offset].ends_with('-') {
                    continue;
                }
                depth -= 1;
                if depth == 0 {
                    return Some((&text[open + 1..open + offset], open + offset));
                }
            }
            _ => {}
        }
    }
    None
}

/// How many parameters a parameter list holds: its commas at the top
/// level, plus one, with an empty list, `void`, or a trailing comma
/// counting nothing.
fn parameter_count(list: &str) -> usize {
    let list = without_comments(list);
    let trimmed = list.trim().trim_end_matches(',').trim();
    if trimmed.is_empty() || trimmed == "void" {
        return 0;
    }
    let mut depth = 0i32;
    let mut count = 1;
    let bytes = trimmed.as_bytes();
    for (i, c) in trimmed.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' if i > 0 && bytes[i - 1] != b'-' => depth -= 1,
            ',' if depth == 0 => count += 1,
            _ => {}
        }
    }
    count
}

/// `text` with its `//` and `/* */` comments taken out, since a comment in
/// a parameter list can hold commas.
fn without_comments(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("//") {
            rest = after.find('\n').map_or("", |end| &after[end..]);
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.find("*/").map_or("", |end| &after[end + 2..]);
        } else {
            let c = rest.chars().next().unwrap();
            kept.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    kept
}

/// The exports a `macro_rules!` makes: for each call of the macro, each
/// `no_mangle` function its body defines under a name given as one of its
/// arguments.
fn macro_exports(text: &str, exports: &mut BTreeMap<String, Shape>) {
    let mut from = 0;
    while let Some(at) = text[from..].find("macro_rules! ") {
        let start = from + at + "macro_rules! ".len();
        from = start;
        let name: String = text[start..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let Some(open) = text[start..].find('{').map(|i| start + i) else { continue };
        let Some(body_end) = matching_brace(text, open) else { continue };
        let body = &text[open..body_end];
        // The macro's arguments, in order, from its first rule's pattern.
        let Some(pattern_open) = body.find('(') else { continue };
        let Some((pattern, _)) = bracketed(body, pattern_open) else { continue };
        let arguments: Vec<&str> = pattern.split(',').map(|part| part.trim().trim_start_matches('$').split(':').next().unwrap_or("").trim()).collect();
        // Each function the body exports under an argument's name.
        let mut made = Vec::new();
        let mut inner = 0;
        while let Some(fn_at) = body[inner..].find("extern \"C\" fn $") {
            let name_start = inner + fn_at + "extern \"C\" fn $".len();
            inner = name_start;
            let argument: String = body[name_start..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let Some(position) = arguments.iter().position(|a| *a == argument) else { continue };
            let Some(paren) = body[name_start..].find('(').map(|i| name_start + i) else { continue };
            let Some((params, close)) = bracketed(body, paren) else { continue };
            let after = &body[close + 1..];
            let until = after.find('{').unwrap_or(after.len());
            made.push((position, Shape { params: parameter_count(params), returns: after[..until].contains("->") }));
        }
        if made.is_empty() {
            continue;
        }
        // Each call: `name!(arg, arg, ...);`.
        let call = format!("{name}!(");
        let mut search = body_end;
        while let Some(call_at) = text[search..].find(&call) {
            let paren = search + call_at + call.len() - 1;
            search = paren + 1;
            let Some((args, _)) = bracketed(text, paren) else { continue };
            let args: Vec<&str> = macro_arguments(args);
            for (position, shape) in &made {
                if let Some(symbol) = args.get(*position) {
                    exports.insert(symbol.to_string(), *shape);
                }
            }
        }
    }
}

/// A macro call's arguments, split at its top-level commas.
fn macro_arguments(args: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(args[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(args[start..].trim());
    parts
}

/// Where the brace that closes the one at `open` is.
fn matching_brace(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// The runtime's Rust exports: every `extern "C" fn` marked `no_mangle`.
fn rust_exports(exports: &mut BTreeMap<String, Shape>) {
    let mut files = Vec::new();
    for krate in ["corvid-runtime", "corvid-native-runtime"] {
        files_under(&workspace().join(krate).join("src"), "rs", &mut files);
    }
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        macro_exports(&text, exports);
        let mut from = 0;
        while let Some(at) = text[from..].find("no_mangle") {
            let mark = from + at;
            from = mark + "no_mangle".len();
            // The function the mark is on, within the next few lines.
            let window = &text[mark..(mark + 600).min(text.len())];
            let Some(fn_at) = window.find("extern \"C\" fn ") else { continue };
            if window[..fn_at].contains("no_mangle") && window[..fn_at].matches("no_mangle").count() > 1 {
                continue;
            }
            let start = mark + fn_at + "extern \"C\" fn ".len();
            let name: String = text[start..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // A function a macro names (`$symbol`) is read with the macro.
            if name.is_empty() {
                continue;
            }
            let Some(open) = text[start..].find('(').map(|i| start + i) else { continue };
            let Some((params, close)) = bracketed(&text, open) else { continue };
            let after = &text[close + 1..];
            let body = after.find('{').unwrap_or(after.len());
            let returns = after[..body].contains("->") && !after[..body].contains("-> ()");
            exports.insert(name, Shape { params: parameter_count(params), returns });
        }
    }
}

/// The runtime's C exports: every function defined at the top level of a
/// runtime C file, which a `static` one is not.
fn c_exports(exports: &mut BTreeMap<String, Shape>) {
    let mut files = Vec::new();
    files_under(&workspace().join("corvid-runtime").join("runtime"), "c", &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let mut line_start = 0;
        for line in text.split_inclusive('\n') {
            let here = line_start;
            line_start += line.len();
            // A definition starts at the left margin with its return type.
            if line.starts_with([' ', '\t', '#', '/', '*', '}', '{']) || line.trim().is_empty() || line.starts_with("static") || line.starts_with("typedef") || line.starts_with("extern") || line.starts_with("struct") {
                continue;
            }
            let Some(paren) = line.find('(') else { continue };
            let head = line[..paren].trim_end();
            let name: String = head.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>().chars().rev().collect();
            if name.is_empty() || !head[..head.len() - name.len()].trim().chars().any(char::is_alphabetic) {
                continue;
            }
            let Some((params, close)) = bracketed(&text, here + paren) else { continue };
            // A definition is followed by its body, a declaration by `;`.
            if !text[close + 1..].trim_start().starts_with('{') {
                continue;
            }
            let return_type = head[..head.len() - name.len()].trim();
            let returns = return_type != "void" && !return_type.ends_with(" void");
            exports.insert(name, Shape { params: parameter_count(params), returns });
        }
    }
}

#[test]
fn every_declared_runtime_function_matches_its_export() {
    let mut module = crate::module::make_host_object_module("export_check").unwrap();
    let overflow = crate::lowering::declare_overflow_handler(&mut module).unwrap();
    declare_runtime_funcs(&mut module, overflow).unwrap();

    let mut exports = BTreeMap::new();
    rust_exports(&mut exports);
    c_exports(&mut exports);

    let mut problems = Vec::new();
    let mut checked = 0;
    for (_, declaration) in module.declarations().get_functions() {
        if declaration.linkage != Linkage::Import {
            continue;
        }
        let Some(name) = declaration.name.as_deref() else { continue };
        let declared = Shape { params: declaration.signature.params.len(), returns: !declaration.signature.returns.is_empty() };
        match exports.get(name) {
            None => problems.push(format!("{name}: declared {declared:?}, and the runtime's sources define no such function")),
            Some(exported) if *exported != declared => problems.push(format!("{name}: declared {declared:?}, exported {exported:?}")),
            Some(_) => checked += 1,
        }
    }
    assert!(problems.is_empty(), "{} of the declarations disagree with the runtime ({checked} agree):\n{}", problems.len(), problems.join("\n"));
    assert!(checked > 300, "the check found only {checked} declarations; it is reading less than it should");
}
