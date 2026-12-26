//! The hash of a function's source text: what a durable job names a
//! prompt's functions by, on both engines.
//!
//! A function-calling prompt in a durable job keeps its own journal, named
//! partly by the functions the model may call. Both engines read that name
//! from the hash lowering stores on each declaration and lambda, so a job
//! started on the interpreter resumes in a built program, and the other way
//! round. See `docs/proposals/function-calling-prompts-in-native-code.md`,
//! "Decided for slice 3".

use crate::{IrAgent, IrCallKind, IrExpr, IrExprKind};
use corvid_ast::Span;
use corvid_resolve::DefId;
use std::collections::{BTreeSet, HashSet};

/// SHA-256 of `text`, with every `\r\n` read as `\n`, as lowercase hex.
///
/// A file checked out with Windows line endings names its jobs as it does
/// on any other system. This is the one function that hashes source for a
/// journal's name; nothing else may.
pub fn source_hash(text: &str) -> String {
    corvid_models::sha256_hex(text.replace("\r\n", "\n").as_bytes())
}

/// The hash of the text `span` covers in `source`, when lowering was given
/// the source and the span lies inside it.
pub(crate) fn source_hash_of(source: Option<&str>, span: Span) -> Option<String> {
    source.and_then(|text| text.get(span.start..span.end)).map(source_hash)
}

/// The declarations `expr` calls or uses as a value, each once, in the
/// order they are first met.
pub fn declarations_named(expr: &IrExpr) -> Vec<DefId> {
    let mut named = Vec::new();
    crate::for_each_subexpr(expr, &mut |e| {
        let id = match &e.kind {
            IrExprKind::Call { kind: IrCallKind::Agent { def_id }, .. } | IrExprKind::Decl { def_id, .. } => *def_id,
            _ => return,
        };
        if !named.contains(&id) {
            named.push(id);
        }
    });
    named
}

/// What one agent contributes to a walk over what a function reaches: its
/// own source hash, if it has source, and the declarations its body names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub source_hash: Option<String>,
    pub names: Vec<DefId>,
}

/// The [`Reach`] of `agent`.
pub fn reach_of(agent: &IrAgent) -> Reach {
    let mut names = Vec::new();
    crate::for_each_agent_expr(agent, &mut |expr| {
        for id in declarations_named(expr) {
            if !names.contains(&id) {
                names.push(id);
            }
        }
    });
    Reach { source_hash: agent.source_hash.clone(), names }
}

/// The source hashes of the agents `roots` name and of every agent they
/// can reach through calls and function values, themselves included.
/// `reach` gives an agent's [`Reach`] ([`reach_of`]), and `None` for a
/// declaration that is not an agent (a prompt, a tool, a type), which adds
/// nothing. The interpreter computes it as it goes; native code looks it up
/// in a table built once.
///
/// An agent the compiler made has no source of its own (a lifted arm, a
/// route's handler); it is looked through, the declarations it names
/// followed.
pub fn reached_sources(roots: impl IntoIterator<Item = DefId>, reach: &dyn Fn(DefId) -> Option<Reach>) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut pending: Vec<DefId> = roots.into_iter().collect();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(found) = reach(id) else { continue };
        reached.extend(found.source_hash);
        pending.extend(found.names.into_iter().filter(|id| !seen.contains(id)));
    }
    reached
}

/// What names a function in a durable job's journal: its own source hash,
/// combined with the hash of every declaration it can reach
/// ([`reached_sources`]), so changing a helper it calls renames the job's
/// conversation. A function that reaches nothing else is named by its own
/// hash. `None` when it has no source of its own.
pub fn combined_source_hash(own: Option<&str>, reached: BTreeSet<String>) -> Option<String> {
    let own = own?;
    let mut all = reached;
    all.insert(own.to_string());
    if all.len() == 1 {
        return Some(own.to_string());
    }
    Some(source_hash(&all.into_iter().collect::<Vec<_>>().join("\n")))
}

/// [`combined_source_hash`] for a function value with source hash `own`
/// and body `body`: a lambda, or a declaration used as a value, whose body
/// is a call to the declaration.
pub fn function_identity(own: Option<&str>, body: &IrExpr, reach: &dyn Fn(DefId) -> Option<Reach>) -> Option<String> {
    combined_source_hash(own, reached_sources(declarations_named(body), reach))
}

/// [`combined_source_hash`] for declaration `id` used as a value.
pub fn declaration_identity(id: DefId, reach: &dyn Fn(DefId) -> Option<Reach>) -> Option<String> {
    let own = reach(id)?.source_hash;
    combined_source_hash(own.as_deref(), reached_sources([id], reach))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_that_reaches_nothing_is_named_by_its_own_hash() {
        assert_eq!(combined_source_hash(Some("own"), BTreeSet::new()), Some("own".to_string()));
        assert_eq!(combined_source_hash(Some("own"), BTreeSet::from(["own".to_string()])), Some("own".to_string()));
        assert_eq!(combined_source_hash(None, BTreeSet::from(["helper".to_string()])), None);
    }

    #[test]
    fn a_changed_helper_changes_the_name() {
        let before = combined_source_hash(Some("own"), BTreeSet::from(["helper v1".to_string()]));
        let after = combined_source_hash(Some("own"), BTreeSet::from(["helper v2".to_string()]));
        assert_ne!(before, after);
        assert_ne!(before.as_deref(), Some("own"));
    }

    #[test]
    fn a_windows_line_ending_does_not_change_the_hash() {
        assert_eq!(source_hash("fn f() -> Int:\r\n    return 1\r\n"), source_hash("fn f() -> Int:\n    return 1\n"));
    }

    #[test]
    fn different_text_has_a_different_hash() {
        assert_ne!(source_hash("fn f() -> Int:\n    return 1\n"), source_hash("fn f() -> Int:\n    return 2\n"));
    }

    #[test]
    fn a_span_outside_the_source_has_no_hash() {
        let span = Span { start: 2, end: 99, expansion: None };
        assert_eq!(source_hash_of(Some("short"), span), None);
        assert_eq!(source_hash_of(None, Span { start: 0, end: 1, expansion: None }), None);
    }
}
