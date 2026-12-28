//! A run error shown where it happened: the file, line and column, and the
//! line itself, as a compile error is shown (first-hour audit, stumble 16:
//! `corvid run` printed `error: [384..425] ...`).
//!
//! The lines come from `corvid_ast::place_lines`, the rule a built program
//! shows a failed call's place by, and from the text the program was
//! compiled from (`IrFile::sources`), with its path from the project, so
//! both engines show the same lines. A program with no sources is shown
//! from the file on disk.
//!
//! A span is an offset into the file of the agent whose body raised the
//! error (`InterpError::agent`). An agent from an imported module has that
//! module's spans, which `IrFile::agent_module` names, so an error there
//! is shown in the module, never at a wrong line of the root file.

use std::path::Path;

use corvid_ir::IrFile;
use corvid_vm::InterpError;

/// `error` as a person reads it, for the program at `root`.
pub fn render_run_error(error: &InterpError, root: &Path, ir: &IrFile) -> String {
    let message = format!("error: {}\n", error.kind);
    // The text the program was compiled from, as a built program shows it:
    // a file edited since the run started is not shown in its place.
    if ir.sources.is_some() {
        return match ir.place_of(error.agent, error.span) {
            Some(place) => format!("{message}{place}"),
            None => message,
        };
    }
    let file = error.agent.and_then(|agent| ir.agent_module(agent)).unwrap_or(root);
    let Ok(source) = std::fs::read_to_string(file) else {
        return message;
    };
    // A span the runtime made up (nothing in the source) has no place.
    match corvid_ast::place_lines(&file.display().to_string(), &source, error.span) {
        Some(place) => format!("{message}{place}"),
        None => message,
    }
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
        error.agent = Some(corvid_resolve::DefId(0));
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
        // The module's `boom` and an agent of the same name in the root
        // file: the error names the module's by its id.
        let (boom, root_boom) = (corvid_resolve::DefId(7), corvid_resolve::DefId(3));
        let mut ir = ir();
        ir.agent_modules.insert(boom, module.clone());
        let at = "public agent boom() -> Int:\n    return ".len();
        let mut error = InterpError::new(InterpErrorKind::Other("division by zero".into()), Span::new(at, at + 5));
        error.agent = Some(boom);
        let shown = render_run_error(&error, &root, &ir);
        assert!(shown.contains(&format!("{}:2:12", module.display())), "{shown}");
        assert!(shown.contains("return 1 / 0"), "{shown}");
        // The same span in the root file's agent is read in the root file.
        error.agent = Some(root_boom);
        let shown = render_run_error(&error, &root, &ir);
        assert!(shown.contains(&format!("{}:3:11", root.display())), "{shown}");
    }

    #[test]
    fn an_error_with_no_place_is_its_message() {
        let error = InterpError::new(InterpErrorKind::Other("the runtime stopped".into()), Span::new(0, 0));
        assert_eq!(render_run_error(&error, Path::new("missing.cor"), &ir()), "error: the runtime stopped\n");
    }
}
