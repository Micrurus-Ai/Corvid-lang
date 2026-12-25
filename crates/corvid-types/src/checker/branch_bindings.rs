//! A name keeps one type inside a branch or a loop.
//!
//! Names live for the whole body (`x = ...` in an `if` binds the same `x`
//! as before it), and the checker reads a body once, top to bottom. So
//! when `word = 1` is followed by `if flag: word = "a" + "b"`, the type
//! the checker carries on is `String`, while with `flag` false the value
//! is still the `Int`. The same holds for an `else`, a match arm whose
//! pattern binds a name from before the `match`, and a loop body, where
//! code before the new binding runs again on the next pass.
//!
//! The rule: inside an `if`, an `else`, a `for` or `while` body or a
//! match arm, a name that already holds a value may be bound again only
//! to a value of the type it holds. Outside every such block a binding
//! runs unconditionally, so a name may take another type there, as it
//! always could.
//!
//! A name a match pattern binds that held nothing before the `match`
//! belongs to the arms: `Ok(v) -> v.length()` beside `Err(v) -> 0` gives
//! each arm a `v` of its own type, and the arms are not compared. Only
//! where such a name is read outside the arms that bind it (after the
//! `match`, or in an arm reached when an earlier arm's guard failed) and
//! the arms gave it different types is the read refused, since it could
//! hold either.
//!
//! Nothing here tracks scopes of its own: the checker's one record of a
//! name's type, `local_types`, is what is compared.
//! See `docs/proposals/a-local-keeps-one-type-across-a-branch.md`.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Block, Span};
use corvid_resolve::LocalId;
use std::collections::HashMap;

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

/// Names only match patterns have bound, with each type the arms gave.
type ArmTypes = HashMap<LocalId, (String, Vec<Type>)>;

/// What the rule needs while a body is checked.
#[derive(Debug, Default)]
pub(super) struct BranchBindings {
    /// The blocks around the code being checked, innermost last.
    blocks: Vec<BlockKind>,
    /// For each `match` being checked, innermost last, the names its
    /// patterns bind that belong to its arms, with each type they took.
    matches: Vec<ArmTypes>,
    /// Names only match patterns have bound, after their `match`, with
    /// every type the arms gave them. A later `match` may bind them
    /// afresh; any other binding makes them ordinary names.
    pattern_names: ArmTypes,
    /// Of those, the ones the arms gave different types, which a read
    /// outside the arms that bind them may not use.
    unsettled: ArmTypes,
}

fn all_agree(types: &[Type]) -> bool {
    types.windows(2).all(|pair| pair[0].holds_the_same_values_as(&pair[1]))
}

impl Checker<'_> {
    /// Check `body` as a block of the given kind.
    pub(super) fn check_block_inside(&mut self, kind: BlockKind, body: &Block) {
        self.branch.blocks.push(kind);
        self.check_nested_block(body);
        self.branch.blocks.pop();
    }

    /// A `match` starts: its arms' own names are gathered from here.
    pub(super) fn enter_match(&mut self) {
        self.branch.matches.push(HashMap::new());
    }

    /// An arm starts. A name earlier arms gave different types holds one
    /// of them here, until this arm's pattern binds it.
    pub(super) fn enter_arm(&mut self) {
        self.branch.blocks.push(BlockKind::MatchArm);
        if let Some(frame) = self.branch.matches.last() {
            for (local, entry) in frame {
                if !all_agree(&entry.1) {
                    self.branch.unsettled.insert(*local, entry.clone());
                }
            }
        }
    }

    pub(super) fn leave_arm(&mut self) {
        self.branch.blocks.pop();
    }

    /// The `match` ends. Its arms' names stay pattern names; one the arms
    /// gave different types cannot be read until it is bound again.
    pub(super) fn leave_match(&mut self) {
        let Some(frame) = self.branch.matches.pop() else { return };
        for (local, entry) in frame {
            if all_agree(&entry.1) {
                self.branch.unsettled.remove(&local);
            } else {
                self.branch.unsettled.insert(local, entry.clone());
            }
            self.branch.pattern_names.insert(local, entry);
        }
    }

    /// The error for `name`, which match arms gave the `types` it shows.
    fn depends_on_arm(&self, name: &str, types: &[Type]) -> TypeErrorKind {
        let mut shown: Vec<String> = Vec::new();
        for ty in types {
            let spelled = format!("`{}`", self.type_name(ty));
            if !shown.contains(&spelled) {
                shown.push(spelled);
            }
        }
        TypeErrorKind::LocalTypeDependsOnArm { name: name.to_string(), types: shown.join(" and ") }
    }

    /// The type of a read of `local`, written `name` at `span`. A name
    /// match arms gave different types is refused outside the arms that
    /// bind it.
    pub(super) fn read_local(&mut self, local: LocalId, name: &str, span: Span) -> Type {
        if let Some((_, types)) = self.branch.unsettled.get(&local) {
            let kind = self.depends_on_arm(name, types);
            self.errors.push(TypeError::new(kind, span));
            return Type::Unknown;
        }
        self.local_types.get(&local).cloned().unwrap_or(Type::Unknown)
    }

    /// Record that `local`, written `name` at `span`, now holds a `ty`:
    /// a `name = value` binding or a name a pattern binds. Inside a block,
    /// a name that already holds a value of another type is refused. It
    /// then takes the new type, as the author meant, so the code after it
    /// is checked as written and reports no second error for the one fault.
    pub(super) fn bind_local(&mut self, local: LocalId, name: &str, ty: Type, span: Span) {
        let in_arm = self.branch.blocks.last() == Some(&BlockKind::MatchArm);
        if in_arm && self.bind_arm_name(local, name, &ty) {
            self.local_types.insert(local, ty);
            return;
        }
        // Bound any other way, a pattern name becomes an ordinary one.
        self.branch.pattern_names.remove(&local);
        if let Some((_, types)) = self.branch.unsettled.get(&local) {
            if self.branch.blocks.is_empty() {
                // Nothing skips this line: from here the name holds `ty`.
                self.branch.unsettled.remove(&local);
            } else {
                let kind = self.depends_on_arm(name, types);
                self.errors.push(TypeError::new(kind, span));
            }
            self.local_types.insert(local, ty);
            return;
        }
        if let (Some(&block), Some(held)) = (self.branch.blocks.last(), self.local_types.get(&local)) {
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

    /// When the innermost `match`'s pattern binds a name that belongs to
    /// its arms (one that held nothing before, an earlier arm of this
    /// `match` bound, or only patterns have bound), record its type there
    /// and say so. Such a name is not compared across arms.
    fn bind_arm_name(&mut self, local: LocalId, name: &str, ty: &Type) -> bool {
        let fresh = !self.local_types.contains_key(&local);
        let earlier = self.branch.pattern_names.get(&local).map(|(_, types)| types.clone());
        let Some(frame) = self.branch.matches.last_mut() else { return false };
        if !(fresh || frame.contains_key(&local) || earlier.is_some()) {
            return false;
        }
        // A name an earlier `match` bound may still hold that value when
        // this arm's pattern does not run, so its types carry over.
        let entry = frame.entry(local).or_insert_with(|| (name.to_string(), earlier.unwrap_or_default()));
        entry.1.push(ty.clone());
        self.branch.unsettled.remove(&local);
        true
    }
}
