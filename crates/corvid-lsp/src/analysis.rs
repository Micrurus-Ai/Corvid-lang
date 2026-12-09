use crate::position::byte_span_to_lsp_range;
use corvid_driver::{analyze_with_open_sources, load_corvid_config_for};
use lsp_types::{
    Diagnostic, DiagnosticSeverity, DiagnosticTag, NumberOrString, Url,
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DocumentSnapshot {
    pub uri: Url,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct AnalysisResult {
    pub diagnostics: Vec<Diagnostic>,
    pub imported: std::collections::BTreeMap<Url, Vec<Diagnostic>>,
}

pub fn analyze_document(snapshot: &DocumentSnapshot) -> AnalysisResult {
    analyze_buffers(snapshot, &|_| None)
}

pub(crate) fn analyze_buffers(snapshot: &DocumentSnapshot, open_source: &dyn Fn(&Path) -> Option<Vec<u8>>) -> AnalysisResult {
    let path = snapshot
        .uri
        .to_file_path()
        .unwrap_or_else(|_| PathBuf::from("<memory>"));
    let config = if path == Path::new("<memory>") {
        None
    } else {
        load_corvid_config_for(&path)
    };
    let compiled = analyze_with_open_sources(&snapshot.text, &path, config.as_ref(), open_source);
    let mut diagnostics = Vec::new();
    let mut imported = std::collections::BTreeMap::<Url, Vec<Diagnostic>>::new();
    // A warning reaches the editor as one, beside the errors: the compiler
    // reports both, and `corvid check` prints both.
    let reported = compiled
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic, DiagnosticSeverity::ERROR))
        .chain(compiled.warnings.iter().map(|warning| (warning, DiagnosticSeverity::WARNING)));
    for (diagnostic, severity) in reported {
        if let Some((origin, source)) = &diagnostic.origin {
            if let Ok(uri) = Url::from_file_path(origin) {
                imported.entry(uri).or_default().push(to_lsp_diagnostic(source, diagnostic, severity));
                continue;
            }
        }
        diagnostics.push(to_lsp_diagnostic(&snapshot.text, diagnostic, severity));
    }
    AnalysisResult { diagnostics, imported }
}

fn to_lsp_diagnostic(source: &str, diagnostic: &corvid_driver::Diagnostic, severity: DiagnosticSeverity) -> Diagnostic {
    Diagnostic {
        range: byte_span_to_lsp_range(source, diagnostic.span.start, diagnostic.span.end),
        severity: Some(severity),
        code: stable_code(&diagnostic.message).map(NumberOrString::String),
        code_description: None,
        source: Some("corvid".to_string()),
        message: match &diagnostic.hint {
            Some(hint) => format!("{}\nhelp: {}", diagnostic.message, hint),
            None => diagnostic.message.clone(),
        },
        related_information: None,
        tags: Some(Vec::<DiagnosticTag>::new()),
        data: None,
    }
}

fn stable_code(message: &str) -> Option<String> {
    message
        .split_whitespace()
        .map(|part| part.trim_matches([':', ',']))
        .find(|part| part.len() == 5 && part.starts_with(['E', 'W']) && part[1..].bytes().all(|ch| ch.is_ascii_digit()))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(src: &str) -> DocumentSnapshot {
        DocumentSnapshot {
            uri: Url::parse("file:///workspace/main.cor").unwrap(),
            text: src.to_string(),
        }
    }

    #[test]
    fn clean_document_has_no_diagnostics() {
        let result = analyze_document(&snapshot(
            "agent answer() -> Int:\n    return 42\n",
        ));
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    }

    /// A compiler warning is shown in the editor as a warning with its
    /// code, and does not make a correct program look broken.
    #[test]
    fn a_compiler_warning_reaches_the_editor_as_a_warning() {
        let result = analyze_document(&snapshot(
            "agent main() -> Int:\n    return 1\n\nschedule \"0 8 * * *\" zone \"UTC\" -> main():\n    missed: run once\n    retries: 0\n",
        ));
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let warning = &result.diagnostics[0];
        assert_eq!(warning.severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(warning.code, Some(NumberOrString::String("W0280".into())));
    }

    /// The editor checks a file as `corvid check` does: a sum type
    /// imported with `use` brings its variants, so building and matching
    /// them shows no error (market readiness, item 2).
    #[test]
    fn variants_of_an_imported_sum_type_show_no_error_in_the_editor() {
        let dir = std::env::temp_dir().join(format!("corvid-lsp-imported-variants-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("colors.cor"), "public type Color:\n    | Red\n    | Shade(n: Int)\n").unwrap();
        let main = dir.join("main.cor");
        let text = "import \"./colors\" use Color\n\nagent main(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        Shade(n) -> \"shade \" + n.to_string()\n";
        std::fs::write(&main, text).unwrap();
        let result = analyze_document(&DocumentSnapshot { uri: Url::from_file_path(&main).unwrap(), text: text.to_string() });
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert!(result.imported.is_empty(), "{:?}", result.imported);
    }

    #[test]
    fn unknown_name_surfaces_live_lsp_diagnostic() {
        let result = analyze_document(&snapshot(
            "agent answer() -> Int:\n    return missing_name\n",
        ));
        assert_eq!(result.diagnostics.len(), 1);
        let diagnostic = &result.diagnostics[0];
        assert_eq!(diagnostic.source.as_deref(), Some("corvid"));
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
        assert!(
            diagnostic.message.contains("missing_name"),
            "{diagnostic:?}"
        );
        assert_eq!(diagnostic.range.start.line, 1);
    }

    #[test]
    fn approval_boundary_violation_uses_compiler_error_message() {
        let result = analyze_document(&snapshot(
            "tool send_email(to: String) -> Nothing dangerous\n\nagent bad(to: String) -> Nothing:\n    send_email(to)\n",
        ));
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("dangerous")
                    || diagnostic.message.contains("approve")),
            "{:?}",
            result.diagnostics
        );
    }
}
