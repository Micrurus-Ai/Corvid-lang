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
//! defines.
//!
//! Each parameter's and the answer's width is compared, not only their
//! number: a parameter is declared at least as wide as the export reads
//! it, and of the same kind, whole number or floating point, since a
//! narrower argument in a full register is how the calling convention
//! passes a `Bool`; an answer is declared no wider than the export gives
//! it. A declared parameter narrower than the export reads, or an answer
//! wider than the export writes, reads bits the call never set.
//!
//! Two imports are declared elsewhere on purpose, as neither is the
//! runtime's: a tool's `__corvid_tool_json_<name>` entry, which the
//! program's tool library defines (`lowering::expr`), and the C library's
//! `atexit` (`lowering::entry`).

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A function's shape at the boundary: its parameters' widths and its
/// answer's, if it gives one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shape {
    params: Vec<Width>,
    returns: Option<Width>,
}

/// How a value crosses the boundary: a whole number of so many bytes, or
/// a floating-point number of so many. A pointer is a whole number the
/// width of a machine word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Width {
    Whole(u8),
    Float(u8),
    /// A type the check does not know the width of: named as a problem, so
    /// a new type at the boundary is added here, never passed over.
    Unknown,
}

impl Width {
    /// The width of a Cranelift value type.
    fn of_declared(ty: cranelift_codegen::ir::Type) -> Width {
        if ty.is_float() {
            Width::Float(ty.bytes() as u8)
        } else {
            Width::Whole(ty.bytes() as u8)
        }
    }

    /// The width of a Rust type as written at the boundary.
    fn of_rust(ty: &str) -> Width {
        let ty = ty.trim();
        let last = ty.rsplit("::").next().unwrap_or(ty).trim();
        if ty.starts_with('*') || ty.starts_with('&') || ty.contains("fn(") || ty.starts_with("Option<") && ty.contains("fn") {
            return Width::Whole(8);
        }
        match last {
            "i64" | "u64" | "isize" | "usize" | "c_long" | "c_ulong" | "c_longlong" | "c_ulonglong" => Width::Whole(8),
            "i32" | "u32" | "c_int" | "c_uint" => Width::Whole(4),
            "i16" | "u16" | "c_short" | "c_ushort" => Width::Whole(2),
            "i8" | "u8" | "bool" | "c_char" | "c_uchar" | "c_schar" => Width::Whole(1),
            "f64" | "c_double" => Width::Float(8),
            "f32" | "c_float" => Width::Float(4),
            // Each a pointer, `#[repr(transparent)]` over one, or a
            // function pointer, at the boundary.
            "CorvidString" | "StreamingAgentEntry" | "CompiledArm" => Width::Whole(8),
            _ => Width::Unknown,
        }
    }

    /// The width of a C type as written at the boundary.
    fn of_c(ty: &str) -> Width {
        let ty = ty.trim().trim_start_matches("const ").trim();
        if ty.contains('*') || ty.contains("(*") {
            return Width::Whole(8);
        }
        match ty {
            "int64_t" | "uint64_t" | "long long" | "unsigned long long" | "long" | "unsigned long" | "size_t" | "ssize_t" | "intptr_t" | "uintptr_t" => Width::Whole(8),
            "int32_t" | "uint32_t" | "int" | "unsigned" | "unsigned int" => Width::Whole(4),
            "int16_t" | "uint16_t" | "short" => Width::Whole(2),
            "int8_t" | "uint8_t" | "char" | "bool" | "_Bool" => Width::Whole(1),
            "double" => Width::Float(8),
            "float" => Width::Float(4),
            _ => Width::Unknown,
        }
    }
}

/// Why a declared shape cannot call the exported one, if it cannot.
fn disagreement(declared: &Shape, exported: &Shape) -> Option<String> {
    if declared.params.len() != exported.params.len() {
        return Some(format!("{} parameters declared, {} exported", declared.params.len(), exported.params.len()));
    }
    for (at, (declared, exported)) in declared.params.iter().zip(&exported.params).enumerate() {
        let fits = match (declared, exported) {
            (Width::Whole(declared), Width::Whole(exported)) => declared >= exported,
            (declared, exported) => declared == exported && *exported != Width::Unknown,
        };
        if !fits {
            return Some(format!("parameter {} declared {declared:?}, exported {exported:?}", at + 1));
        }
    }
    let fits = match (&declared.returns, &exported.returns) {
        (None, None) => true,
        (Some(Width::Whole(declared)), Some(Width::Whole(exported))) => declared <= exported,
        (Some(declared), Some(exported)) => declared == exported && *exported != Width::Unknown,
        _ => false,
    };
    (!fits).then(|| format!("answer declared {:?}, exported {:?}", declared.returns, exported.returns))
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

/// The parameters a parameter list holds, as written, split at its
/// commas at the top level, with an empty list, `void`, or a trailing
/// comma holding none.
fn parameters(list: &str) -> Vec<String> {
    let list = without_comments(list);
    let trimmed = list.trim().trim_end_matches(',').trim();
    if trimmed.is_empty() || trimmed == "void" {
        return Vec::new();
    }
    let mut depth = 0i32;
    let mut found = Vec::new();
    let mut start = 0;
    let bytes = trimmed.as_bytes();
    for (i, c) in trimmed.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' if i > 0 && bytes[i - 1] != b'-' => depth -= 1,
            ',' if depth == 0 => {
                found.push(trimmed[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    found.push(trimmed[start..].trim().to_string());
    found
}

/// The widths of a Rust parameter list: each `name: Type`.
fn rust_parameters(list: &str) -> Vec<Width> {
    parameters(list).iter().map(|param| Width::of_rust(param.split_once(':').map_or(param.as_str(), |(_, ty)| ty))).collect()
}

/// The width of a Rust answer, given the text between the parameter list
/// and the body: `-> Type`, or nothing.
fn rust_answer(after: &str) -> Option<Width> {
    let (_, ty) = after.split_once("->")?;
    let ty = ty.split(" where ").next().unwrap_or(ty).trim();
    (ty != "()").then(|| Width::of_rust(ty))
}

/// The widths of a C parameter list: each `type name`, the name the last
/// word, any `*` on it the type's.
fn c_parameters(list: &str) -> Vec<Width> {
    parameters(list)
        .iter()
        .map(|param| {
            if param.contains("(*") {
                return Width::Whole(8);
            }
            let name_at = param.rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |at| at + 1);
            let ty = if name_at == 0 { param.as_str() } else { &param[..name_at] };
            Width::of_c(ty)
        })
        .collect()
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
            made.push((position, Shape { params: rust_parameters(params), returns: rust_answer(&after[..until]) }));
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
                    exports.insert(symbol.to_string(), shape.clone());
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
            exports.insert(name, Shape { params: rust_parameters(params), returns: rust_answer(&after[..body]) });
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
            let returns = (return_type != "void" && !return_type.ends_with(" void")).then(|| Width::of_c(return_type));
            exports.insert(name, Shape { params: c_parameters(params), returns });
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
        let declared = Shape {
            params: declaration.signature.params.iter().map(|param| Width::of_declared(param.value_type)).collect(),
            returns: declaration.signature.returns.first().map(|answer| Width::of_declared(answer.value_type)),
        };
        match exports.get(name) {
            None => problems.push(format!("{name}: declared {declared:?}, and the runtime's sources define no such function")),
            Some(exported) => match disagreement(&declared, exported) {
                Some(why) => problems.push(format!("{name}: {why}")),
                None => checked += 1,
            },
        }
    }
    assert!(problems.is_empty(), "{} of the declarations disagree with the runtime ({checked} agree):\n{}", problems.len(), problems.join("\n"));
    assert!(checked > 300, "the check found only {checked} declarations; it is reading less than it should");
}

/// The widths are compared as the calling convention reads them: a wider
/// whole-number parameter carries a narrower one, as a `Bool` in a full
/// register does, and nothing else is let through.
#[test]
fn a_width_the_call_does_not_set_is_a_disagreement() {
    let shape = |params: &[Width], returns: Option<Width>| Shape { params: params.to_vec(), returns };
    let (word, int, byte, float) = (Width::Whole(8), Width::Whole(4), Width::Whole(1), Width::Float(8));
    assert_eq!(disagreement(&shape(&[word, word], Some(word)), &shape(&[word, byte], Some(word))), None, "a Bool in a full register");
    assert_eq!(disagreement(&shape(&[word], Some(byte)), &shape(&[word], Some(word))), None, "an answer read narrower");
    assert!(disagreement(&shape(&[int], None), &shape(&[word], None)).is_some(), "a parameter declared narrower");
    assert!(disagreement(&shape(&[word], Some(word)), &shape(&[word], Some(int))).is_some(), "an answer declared wider");
    assert!(disagreement(&shape(&[word], None), &shape(&[float], None)).is_some(), "a whole number for a float");
    assert!(disagreement(&shape(&[word], None), &shape(&[word], Some(word))).is_some(), "an answer left out");
    assert!(disagreement(&shape(&[word], None), &shape(&[Width::Unknown], None)).is_some(), "a width the check does not know");
    assert_eq!(Width::of_rust("CorvidString"), word);
    assert_eq!(Width::of_rust("*const u8"), word);
    assert_eq!(Width::of_rust("bool"), byte);
    assert_eq!(Width::of_c("const char *"), word);
    assert_eq!(Width::of_c("int32_t"), int);
}
