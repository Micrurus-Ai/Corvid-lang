//! `"hi {name}"` outside a prompt: the braces are written out, and the
//! value is not. The resolver finds such texts (`braced_names.rs`); this
//! says how the same text is joined from its parts.

use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::prompt_template::{template_parts, TemplatePart};
use corvid_resolve::resolver::{BracedName, BracedText};

impl<'a> Checker<'a> {
    pub(super) fn check_braces_in_texts(&mut self, texts: &[BracedText]) {
        for text in texts {
            let Some(first) = text.names.first() else { continue };
            self.warnings.push(TypeWarning::new(
                TypeWarningKind::NameInBracesIsText {
                    written: first.written.clone(),
                    read: first.read.clone(),
                    joined: self.joined(text),
                },
                text.span,
            ));
        }
    }

    /// The text joined with `+`, when this can be written for certain: each
    /// value's type is known and has a text, and no character of the text
    /// is one a source file writes another way.
    fn joined(&self, text: &BracedText) -> Option<String> {
        if text.text.contains(|c: char| c == '"' || c == '\\' || c.is_control()) {
            return None;
        }
        let written: Vec<&str> = text.names.iter().map(|name| name.written.as_str()).collect();
        let parts = template_parts(&text.text, &written)
            .into_iter()
            .map(|part| match part {
                TemplatePart::Text(fixed) => Some(format!("\"{fixed}\"")),
                TemplatePart::Param(index) => self.as_text(&text.names[index]),
            })
            .collect::<Option<Vec<_>>>()?;
        Some(parts.join(" + "))
    }

    fn as_text(&self, name: &BracedName) -> Option<String> {
        if name.read.contains('.') {
            return None;
        }
        match self.local_types.get(&name.local)? {
            Type::String => Some(name.read.clone()),
            Type::Int | Type::Float | Type::Bool | Type::Decimal => Some(format!("{}.to_string()", name.read)),
            _ => None,
        }
    }
}
