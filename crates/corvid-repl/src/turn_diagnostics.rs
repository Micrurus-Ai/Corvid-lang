//! A turn's compiler errors, shown in the text the person wrote.
//!
//! The REPL compiles its whole session as one file, so a diagnostic's
//! span is an offset in that file. This shows it under the part it falls
//! in: the turn the person just typed (`<input>`, at their own line and
//! column), or the earlier declaration it is in. An error in an imported
//! module is shown in that module, as `corvid run` shows it.

use std::path::Path;

use corvid_ast::Span;
use corvid_driver::{render_pretty, Diagnostic};

use crate::session_source::{session_path, Layout};

pub(crate) fn render(diagnostic: &Diagnostic, layout: &Layout) -> String {
    if diagnostic.origin.is_some() {
        return render_pretty(diagnostic, &session_path(), &layout.text);
    }
    // A diagnostic about the whole program (an unreadable `corvid.toml`,
    // a model file) has no place in any one turn.
    let whole_program = diagnostic.span.start == 0 && diagnostic.span.end == 0;
    match layout.place(diagnostic.span.start).filter(|_| !whole_program) {
        Some((label, written, start)) => {
            let end = match layout.place(diagnostic.span.end) {
                Some((_, end_written, end)) if std::ptr::eq(end_written, written) && end >= start => end,
                _ => start,
            };
            let mut placed = diagnostic.clone();
            placed.span = Span::new(start, end);
            render_pretty(&placed, Path::new(label), written)
        }
        None => plain(diagnostic),
    }
}

/// The message and hint alone, for a diagnostic with no place to show.
fn plain(diagnostic: &Diagnostic) -> String {
    let mut text = format!("error[{}]: {}\n", diagnostic.code, diagnostic.message);
    if let Some(hint) = &diagnostic.hint {
        text.push_str(&format!("  help: {hint}\n"));
    }
    text
}
