//! `page language: "fr"` on a server (docs/proposals/a-servers-pages-say-their-language.md):
//! the tag is read as a `Locale` literal is read, by `corvid_currency`, so a
//! tag the language refuses in one place it refuses in the other. A server
//! whose routes answer `html` and that says no language is warned about
//! once, by name: its pages leave a screen reader to guess the voice.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use corvid_ast::{RouteResponseKind, ServerDecl};

impl<'a> Checker<'a> {
    pub(super) fn check_page_language(&mut self, server: &ServerDecl) {
        match &server.page_language {
            Some(declared) => {
                if let Err(error) = corvid_currency::Locale::parse(&declared.tag) {
                    let problem = match error {
                        corvid_currency::CurrencyError::UnknownLocale { reason, .. } => reason,
                        other => other.to_string(),
                    };
                    self.errors.push(TypeError::new(
                        TypeErrorKind::PageLanguageNotATag { server: server.name.name.clone(), tag: declared.tag.clone(), problem },
                        declared.span,
                    ));
                }
            }
            None if server.routes.iter().any(|route| route.response.kind == RouteResponseKind::Html) => {
                self.warnings.push(TypeWarning::new(TypeWarningKind::PagesSayNoLanguage { server: server.name.name.clone() }, server.name.span));
            }
            None => {}
        }
    }
}
