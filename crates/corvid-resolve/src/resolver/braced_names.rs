//! A text with a name of its body in braces, such as `"hi {name}"`.
//!
//! In a prompt `{name}` is the parameter's value. Everywhere else a text is
//! its characters, and other languages put a value there, so such a text is
//! most likely a mistake. Only the resolver knows which names a line can
//! read, so it gathers them; the checker words the warning.
//!
//! A program may fill such a text itself, and is not told anything where it
//! plainly does: the call the text is handed to also takes the value
//! (`fill("hi {name}", name)`), the file has the text `"{name}"` alone, as
//! in `.replace("{name}", name)`, or the method reads braces by a rule of
//! its own.

use super::Resolver;
use crate::scope::{Binding, LocalId};
use corvid_ast::{Expr, Literal, Span};
use std::collections::{HashMap, HashSet};

/// Methods whose text has braces with a meaning of their own.
const READS_BRACES: [&str; 2] = ["record_text", "replace_regex"];

/// A text that names a value in braces, and is written out as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracedText {
    pub span: Span,
    /// The text, as the program holds it.
    pub text: String,
    pub names: Vec<BracedName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracedName {
    /// What stands between the braces: `name`, `book.title`.
    pub written: String,
    /// How the body reads that value: `path.name` for a name of a route's address.
    pub read: String,
    /// The name the value is read from.
    pub local: LocalId,
}

/// The texts of a file met so far.
#[derive(Debug, Default)]
pub(super) struct BracedTexts {
    /// Each with the call it is handed to, when it is a call's own value.
    found: Vec<(BracedText, Option<Span>)>,
    /// The names a text of the file holds in braces and nothing else.
    alone: HashSet<String>,
}

impl BracedTexts {
    /// The texts nothing in the file fills.
    pub(super) fn unfilled(self, bindings: &HashMap<Span, Binding>) -> Vec<BracedText> {
        let BracedTexts { found, alone } = self;
        let handed = |local: LocalId, call: Span| {
            bindings.iter().any(|(read, binding)| {
                *binding == Binding::Local(local) && call.start <= read.start && read.end <= call.end
            })
        };
        found
            .into_iter()
            .filter_map(|(mut text, call)| {
                text.names.retain(|name| !alone.contains(&name.written) && !call.is_some_and(|call| handed(name.local, call)));
                (!text.names.is_empty()).then_some(text)
            })
            .collect()
    }
}

impl Resolver {
    /// The values a call is handed, each read with the call it belongs to.
    pub(super) fn resolve_call_values(&mut self, callee: &Expr, args: &[Expr], call: Span) {
        let reads_braces = matches!(callee, Expr::FieldAccess { field, .. } if READS_BRACES.contains(&field.name.as_str()));
        for arg in args {
            match arg {
                Expr::Literal { value: Literal::String(text), span } if !reads_braces => self.note_braced_names(text, *span, Some(call)),
                Expr::Literal { .. } => {}
                _ => self.resolve_expr(arg),
            }
        }
    }

    pub(super) fn note_braced_names(&mut self, text: &str, span: Span, call: Option<Span>) {
        if !text.contains('{') {
            return;
        }
        let mut names: Vec<BracedName> = Vec::new();
        for after in text.split('{').skip(1) {
            let Some((written, _)) = after.split_once('}') else { continue };
            let written = written.trim();
            if names.iter().any(|name| name.written == written) {
                continue;
            }
            if let Some((read, local)) = self.value_named(written) {
                names.push(BracedName { written: written.to_string(), read, local });
            }
        }
        if let [only] = names.as_slice() {
            if text.trim_start_matches('{').trim_end_matches('}').trim() == only.written {
                self.braced_texts.alone.insert(only.written.clone());
                return;
            }
        }
        if !names.is_empty() {
            self.braced_texts.found.push((BracedText { span, text: text.to_string(), names }, call));
        }
    }

    /// The value `written` names here: a name of the body, a field read
    /// from one, or a name of the route's address.
    fn value_named(&self, written: &str) -> Option<(String, LocalId)> {
        let is_name = |part: &str| {
            part.starts_with(|first: char| first.is_alphabetic() || first == '_') && part.chars().all(|c| c.is_alphanumeric() || c == '_')
        };
        if !written.split('.').all(is_name) {
            return None;
        }
        let scope = self.scopes.last()?;
        let root = written.split('.').next()?;
        if let Some(local) = scope.lookup(root) {
            return Some((written.to_string(), local));
        }
        let in_the_address = self.route_path_names.iter().any(|name| name == written);
        in_the_address.then(|| scope.lookup("path")).flatten().map(|path| (format!("path.{written}"), path))
    }
}
