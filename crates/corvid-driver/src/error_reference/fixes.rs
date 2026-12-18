//! Read the same diagnostic definitions as the code and meaning columns.
//! A code counts once if any of its cases can print a help line.

use std::collections::BTreeSet;

pub(super) fn codes() -> BTreeSet<String> {
    let mut codes = BTreeSet::new();
    for (_, name, source) in super::KIND_SOURCES {
        let source = source.replace("\r\n", "\n");
        let Some(hints) = super::method(&source, name, "hint") else { continue };
        let kinds = hinted_kinds(hints);
        for (kind, code) in super::code_match(&source, name) {
            if kinds.contains(kind.as_str()) {
                codes.insert(code);
            }
        }
    }

    // Driver diagnostics set their hint directly. Some compute it from
    // the source location or the particular failure (for example E0269).
    for source in super::DRIVER_SOURCES {
        for diagnostic in source.split("Diagnostic {").skip(1) {
            let Some((fields, code)) = diagnostic.split_once("code: \"") else { continue };
            if let Some((_, hint)) = fields.rsplit_once("hint:") {
                if !hint.trim_start().starts_with("None") {
                    codes.insert(code.split('"').next().unwrap().to_string());
                }
            }
        }
    }
    codes
}

/// Read the outer arms only. A pattern such as `nearest: Some(name)`
/// says nothing about whether the arm supplies help.
fn hinted_kinds(body: &str) -> BTreeSet<&str> {
    let mut kinds = BTreeSet::new();
    for arm in body.split("\n            Self::").skip(1) {
        let (pattern, result) = arm.split_once("=>").expect("hint arm");
        if result.contains("Some(") {
            for alternative in pattern.split(" | Self::") {
                kinds.insert(alternative.split_whitespace().next().unwrap());
            }
        }
    }
    kinds
}
