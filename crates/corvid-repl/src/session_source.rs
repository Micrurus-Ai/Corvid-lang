//! The REPL session kept as source text and compiled as one file.
//!
//! Each accepted declaration is kept as the text it was written in: the
//! turn the person typed, or the part of the file or trace it came from.
//! A turn compiles the whole session through the driver's file pipeline
//! at a path in the working directory, so imports resolve as they would
//! in a file there, and every span belongs to one file. An expression or
//! statement turn runs in a turn agent written into the same text, whose
//! parameters carry the locals of earlier turns.

use std::path::PathBuf;

use corvid_ast::{Ident, Span, TypeRef};
use corvid_driver::{compile_program_at_path, load_corvid_config_for, CompiledProgram, Diagnostic};
use corvid_resolve::ModuleResolution;
use corvid_types::ImportedStructType;

/// The name the session compiles under, in the working directory. It
/// names where the session's relative imports resolve from; nothing is
/// written there.
pub(crate) const SESSION_FILE_NAME: &str = "repl_session.cor";
pub(crate) const TURN_AGENT_NAME: &str = "__repl_turn__";
pub(crate) const TURN_VALUE_NAME: &str = "__repl_value";

#[derive(Debug, Clone, Default)]
pub(crate) struct SessionSource {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    name: Option<String>,
    import: bool,
    text: String,
}

impl SessionSource {
    /// The session with one more declaration. A declaration whose name
    /// the session already holds replaces that declaration's text, as
    /// editing the file would; the flag says whether it did. An import
    /// already in the session, word for word, is not added twice.
    pub(crate) fn with_decl(&self, name: Option<&str>, import: bool, text: &str) -> (Self, bool) {
        let text = text.trim_end().to_string();
        let existing = self.entries.iter().position(|entry| match (name, &entry.name) {
            (Some(name), Some(held)) => name == held && entry.import == import,
            (None, None) => import && entry.import && entry.text == text,
            _ => false,
        });
        let mut next = self.clone();
        let entry = Entry {
            name: name.map(str::to_string),
            import,
            text,
        };
        match existing {
            Some(index) => next.entries[index] = entry,
            None => next.entries.push(entry),
        }
        (next, existing.is_some())
    }

    /// The session as one file: its imports first, then its other
    /// declarations in the order they were accepted, then `turn_agent`.
    pub(crate) fn text_with(&self, turn_agent: Option<&str>) -> String {
        let imports = self.entries.iter().filter(|entry| entry.import);
        let rest = self.entries.iter().filter(|entry| !entry.import);
        let mut parts: Vec<&str> = imports.chain(rest).map(|entry| entry.text.as_str()).collect();
        parts.extend(turn_agent);
        let mut text = parts.join("\n\n");
        text.push('\n');
        text
    }
}

/// Where the session compiles from: a file name in the working directory.
pub(crate) fn session_path() -> PathBuf {
    std::env::current_dir().unwrap_or_default().join(SESSION_FILE_NAME)
}

/// Compile `source` as the session's file, with the `corvid.toml` a file
/// in the working directory would use.
pub(crate) fn compile(source: &str) -> Result<CompiledProgram, Vec<Diagnostic>> {
    let path = session_path();
    let config = load_corvid_config_for(&path);
    compile_program_at_path(source, &path, config.as_ref())
}

/// The agent an expression or statement turn runs in. Each earlier
/// local arrives as a parameter of its written type; an expression's
/// value is bound to [`TURN_VALUE_NAME`] so the REPL can print it.
pub(crate) fn turn_agent(params: &[(String, String)], input: &str, expression: bool) -> String {
    let params = params
        .iter()
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut body = String::new();
    let lines = input.trim_end().lines().skip_while(|line| line.trim().is_empty());
    for (index, line) in lines.enumerate() {
        body.push_str("    ");
        if index == 0 && expression {
            body.push_str(TURN_VALUE_NAME);
            body.push_str(" = ");
        }
        body.push_str(line);
        body.push('\n');
    }
    format!("agent {TURN_AGENT_NAME}({params}) -> Nothing:\n{body}    return nothing\n")
}

/// How the session's imports name an imported struct: by the name a
/// `use` gave it, else as `alias.Name`. `None` when no import of the
/// session names it.
pub(crate) fn imported_type_ref(
    modules: Option<&ModuleResolution>,
    ty: &ImportedStructType,
) -> Option<TypeRef> {
    let modules = modules?;
    let span = Span::new(0, 0);
    let mut used: Vec<&String> = modules
        .imported_uses
        .iter()
        .filter(|(_, target)| {
            target.module_path.to_string_lossy() == ty.module_path && target.export.def_id == ty.def_id
        })
        .map(|(name, _)| name)
        .collect();
    used.sort();
    if let Some(name) = used.first() {
        return Some(TypeRef::Named {
            name: Ident::new((*name).clone(), span),
            span,
        });
    }
    let mut aliases: Vec<&String> = modules
        .modules
        .iter()
        .filter(|(_, module)| module.path.to_string_lossy() == ty.module_path)
        .map(|(alias, _)| alias)
        .collect();
    aliases.sort();
    aliases.first().map(|alias| TypeRef::Qualified {
        alias: Ident::new((*alias).clone(), span),
        name: Ident::new(ty.name.clone(), span),
        span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redefinition_replaces_the_text_where_it_stood() {
        let (session, _) = SessionSource::default().with_decl(Some("a"), false, "fn a() -> Int:\n    return 1");
        let (session, _) = session.with_decl(Some("b"), false, "fn b() -> Int:\n    return a()");
        let (session, replaced) = session.with_decl(Some("a"), false, "fn a() -> Int:\n    return 2");
        assert!(replaced);
        assert_eq!(
            session.text_with(None),
            "fn a() -> Int:\n    return 2\n\nfn b() -> Int:\n    return a()\n"
        );
    }

    #[test]
    fn imports_come_first_and_are_not_repeated() {
        let (session, _) = SessionSource::default().with_decl(Some("a"), false, "fn a() -> Int:\n    return 1");
        let (session, _) = session.with_decl(None, true, "import \"std:json\" use parse");
        let (session, replaced) = session.with_decl(None, true, "import \"std:json\" use parse");
        assert!(replaced);
        assert_eq!(
            session.text_with(None),
            "import \"std:json\" use parse\n\nfn a() -> Int:\n    return 1\n"
        );
    }

    #[test]
    fn an_expression_turn_binds_its_value_inside_the_turn_agent() {
        let agent = turn_agent(&[("x".into(), "Int".into())], "x + 1\n", true);
        assert_eq!(
            agent,
            "agent __repl_turn__(x: Int) -> Nothing:\n    __repl_value = x + 1\n    return nothing\n"
        );
    }
}
