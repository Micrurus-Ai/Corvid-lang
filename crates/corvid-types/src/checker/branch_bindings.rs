//! A name keeps one type inside a branch or a loop.
//!
//! Names live for the whole body (`x = ...` in an `if` binds the same `x`
//! as before it), and the checker reads a body once, top to bottom. So
//! when `word = 1` is followed by `if flag: word = "a" + "b"`, the type
//! the checker carries on is `String`, while with `flag` false the value
//! is still the `Int`. The same holds for an `else`, a match arm (whose
//! pattern binds the name), and a loop body, where code before the new
//! binding runs again on the next pass and finds the new value.
//!
//! The rule: inside an `if`, an `else`, a `for` or `while` body or a
//! match arm, a name that already holds a value may be bound again only
//! to a value of the type it holds. Outside every such block a binding
//! runs unconditionally, so a name may take another type there, as it
//! always could. Nothing here tracks scopes of its own: the checker's
//! one record of a name's type, `local_types`, is what is compared.
//! See `docs/proposals/a-local-keeps-one-type-across-a-branch.md`.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Block, Span};
use corvid_resolve::LocalId;

/// A block that may run zero times, part way or more than once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockKind {
    If,
    Else,
    For,
    While,
    MatchArm,
}

impl BlockKind {
    /// The block as the error names it: "inside this `for` loop".
    fn spelled(self) -> &'static str {
        match self {
            BlockKind::If => "`if`",
            BlockKind::Else => "`else`",
            BlockKind::For => "`for` loop",
            BlockKind::While => "`while` loop",
            BlockKind::MatchArm => "match arm",
        }
    }
}

impl Checker<'_> {
    /// Check `body` as a block of the given kind.
    pub(super) fn check_block_inside(&mut self, kind: BlockKind, body: &Block) {
        self.blocks.push(kind);
        self.check_nested_block(body);
        self.blocks.pop();
    }

    /// Record that `local`, written `name` at `span`, now holds a `ty`:
    /// a `name = value` binding or a name a pattern binds. Inside a block,
    /// a name that already holds a value of another type is refused. It
    /// then takes the new type, as the author meant, so the code after it
    /// is checked as written and reports no second error for the one fault.
    pub(super) fn bind_local(&mut self, local: LocalId, name: &str, ty: Type, span: Span) {
        if let (Some(&block), Some(held)) = (self.blocks.last(), self.local_types.get(&local)) {
            if !held.holds_the_same_values_as(&ty) {
                let kind = TypeErrorKind::LocalChangesTypeInBlock {
                    name: name.to_string(),
                    held: self.type_name(held),
                    given: self.type_name(&ty),
                    block: block.spelled().to_string(),
                };
                self.errors.push(TypeError::new(kind, span));
            }
        }
        self.local_types.insert(local, ty);
    }
}
