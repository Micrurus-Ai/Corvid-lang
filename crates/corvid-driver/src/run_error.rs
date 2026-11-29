//! A run error shown where it happened: the file, line and column, and the
//! line itself, as a compile error is shown (first-hour audit, stumble 16:
//! `corvid run` printed `error: [384..425] ...`).
//!
//! A span is an offset into the file of the agent whose body raised the
//! error (`InterpError::agent`). An agent from an imported module has that
//! module's spans, which `IrFile::agent_sources` names, so an error there
//! is shown in the module, never at a wrong line of the root file.

use std::path::Path;

use corvid_ir::IrFile;
use corvid_vm::InterpError;

/// `error` as a person reads it, for the program at `root`.
pub fn render_run_error(error: &InterpError, root: &Path, ir: &IrFile) -> String {
    let message = format!("error: {}\n", error.kind);
    let file = error
        .agent
        .as_ref()
        .and_then(|agent| ir.agent_sources.get(agent))
        .map(|path| path.as_path())
        .unwrap_or(root);
    let Ok(source) = std::fs::read_to_string(file) else {
        return message;
    };
    // A span the runtime made up (nothing in the source) has no place.
    if error.span.end == 0 || error.span.start >= source.len() {
        return message;
    }
    let (line, column) = corvid_ast::line_column(&source, error.span.start);
    let text = source.lines().nth(line - 1).unwrap_or("");
    let line_start = source[..error.span.start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = line_start + text.len();
    let marked = source[error.span.start..error.span.end.min(line_end).max(error.span.start)].chars().count().max(1);
    let gutter = " ".repeat(line.to_string().len());
    format!(
        "{message}{gutter}--> {}:{line}:{column}\n{gutter} |\n{line} | {text}\n{gutter} | {}{}\n",
        file.display(),
        " ".repeat(column - 1),
        "^".repeat(marked),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Span;
    use corvid_vm::InterpErrorKind;

    fn ir() -> IrFile {
        crate::compile_to_ir("").expect("an empty program compiles")
    }

    #[test]
    fn an_error_is_shown_at_its_line_and_column_with_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("main.cor");
        let source = "agent main() -> String:\n    summary = summarize(\"notes\")\n    return summary\n";
        std::fs::write(&root, source).unwrap();
        let start = source.find("summarize").unwrap();
        let mut error = InterpError::new(InterpErrorKind::Other("no recorded answer".into()), Span::new(start, start + 18));
        error.agent = Some("main".into());
        let shown = render_run_error(&error, &root, &ir());
        assert!(shown.starts_with("error: no recorded answer\n"), "{shown}");
        assert!(shown.contains(&format!("{}:2:15", root.display())), "{shown}");
        assert!(shown.contains("2 |     summary = summarize(\"notes\")"), "{shown}");
        assert!(shown.contains(&format!("  | {}{}", " ".repeat(14), "^".repeat(18))), "{shown}");
        assert!(!shown.contains(&format!("[{start}..")), "{shown}");
    }

    /// An error in an imported module's agent is shown in that module.
    #[test]
    fn an_error_in_an_imported_agent_is_shown_in_its_module() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("main.cor");
        let module = dir.path().join("helpers.cor");
        std::fs::write(&root, "import \"./helpers\" use boom\n\nagent main() -> Int:\n    return boom()\n").unwrap();
        std::fs::write(&module, "public agent boom() -> Int:\n    return 1 / 0\n").unwrap();
        let mut ir = ir();
        ir.agent_sources.insert("boom".into(), module.clone());
        let at = "public agent boom() -> Int:\n    return ".len();
        let mut error = InterpError::new(InterpErrorKind::Other("division by zero".into()), Span::new(at, at + 5));
        error.agent = Some("boom".into());
        let shown = render_run_error(&error, &root, &ir);
        assert!(shown.contains(&format!("{}:2:12", module.display())), "{shown}");
        assert!(shown.contains("return 1 / 0"), "{shown}");
    }

    #[test]
    fn an_error_with_no_place_is_its_message() {
        let error = InterpError::new(InterpErrorKind::Other("the runtime stopped".into()), Span::new(0, 0));
        assert_eq!(render_run_error(&error, Path::new("missing.cor"), &ir()), "error: the runtime stopped\n");
    }
}
