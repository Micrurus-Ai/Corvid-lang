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
//! match arm, a name that held a value before the block was entered may
//! be bound again only to a value of the type it holds. A name first
//! bound inside the block may take another type in the block's own
//! straight-line code, as any name may outside every block: on every
//! path that reaches the later line the earlier one ran too, and on a
//! path that skips the block the name holds nothing.
//!
//! What can still leave such a name with another type is a `break` or
//! `continue` between its two bindings: after the loop it holds the
//! earlier value on that path. The types each `break` and `continue`
//! leaves are gathered, and where they differ from the body's end, a read
//! after the loop is refused until the name is bound again. On the next
//! pass the body binds it first, so nothing inside the loop is refused.
//!
//! A name a match pattern binds that held nothing before the `match`
//! belongs to the arms: `Ok(v) -> v.length()` beside `Err(v) -> 0` gives
//! each arm a `v` of its own type, and the arms are not compared. Only
//! where such a name is read outside the arms that bind it (after the
//! `match`, or in an arm reached when an earlier arm's guard failed) and
//! the arms gave it different types is the read refused, since it could
//! hold either.
//!
//! The checker's one record of a name's type, `local_types`, is what is
//! compared; each block notes only which names held a value when it was
//! entered. See `docs/proposals/a-local-keeps-one-type-across-a-branch.md`.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Block, Span};
use corvid_resolve::LocalId;
use std::collections::{HashMap, HashSet};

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

    fn is_loop(self) -> bool {
        matches!(self, BlockKind::For | BlockKind::While)
    }
}

/// Names with every type they may hold, and the name as written.
type ArmTypes = HashMap<LocalId, (String, Vec<Type>)>;

/// One block around the code being checked.
#[derive(Debug)]
struct OpenBlock {
    kind: BlockKind,
    /// The names that held a value when the block was entered.
    held_before: HashSet<LocalId>,
    /// For a loop: the names first bound in its body, with the types each
    /// `break` and `continue` left them holding.
    exits: ArmTypes,
}

/// What the rule needs while a body is checked.
#[derive(Debug, Default)]
pub(super) struct BranchBindings {
    /// The blocks around the code being checked, innermost last.
    blocks: Vec<OpenBlock>,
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
    /// Each bound name as written, for the errors.
    names: HashMap<LocalId, String>,
    /// Names first bound in a loop body that a `break` or `continue` left
    /// holding another type than the body's end, which a read after the
    /// loop may not use.
    left_by_exit: ArmTypes,
}

fn all_agree(types: &[Type]) -> bool {
    types.windows(2).all(|pair| pair[0].holds_the_same_values_as(&pair[1]))
}

fn add_type(types: &mut Vec<Type>, ty: Type) {
    if !types.iter().any(|seen| seen.holds_the_same_values_as(&ty)) {
        types.push(ty);
    }
}

impl Checker<'_> {
    fn open_block(&mut self, kind: BlockKind) {
        let held_before = self.local_types.keys().copied().collect();
        self.branch.blocks.push(OpenBlock { kind, held_before, exits: HashMap::new() });
    }

    /// Check `body` as a block of the given kind.
    pub(super) fn check_block_inside(&mut self, kind: BlockKind, body: &Block) {
        self.open_block(kind);
        self.check_nested_block(body);
        let Some(block) = self.branch.blocks.pop() else { return };
        if kind.is_loop() {
            self.settle_loop_exits(block);
        }
    }

    /// Every type `local` may hold here: one, unless a `match` or a loop
    /// exit above left it with several.
    fn possible_types(&self, local: LocalId) -> Vec<Type> {
        if let Some((_, types)) = self.branch.unsettled.get(&local) {
            return types.clone();
        }
        if let Some((_, types)) = self.branch.left_by_exit.get(&local) {
            return types.clone();
        }
        self.local_types.get(&local).cloned().into_iter().collect()
    }

    /// A `break` or `continue`: note what the names first bound in the
    /// innermost loop's body hold here, which is what they hold after the
    /// loop when it leaves this way.
    pub(super) fn note_loop_exit(&mut self) {
        let Some(at) = self.branch.blocks.iter().rposition(|block| block.kind.is_loop()) else { return };
        let fresh: Vec<LocalId> = self
            .local_types
            .keys()
            .copied()
            .filter(|local| !self.branch.blocks[at].held_before.contains(local))
            .collect();
        for local in fresh {
            let types = self.possible_types(local);
            let name = self.branch.names.get(&local).cloned().unwrap_or_default();
            let entry = self.branch.blocks[at].exits.entry(local).or_insert_with(|| (name, Vec::new()));
            for ty in types {
                add_type(&mut entry.1, ty);
            }
        }
    }

    /// A loop ends. A name first bound in its body that a `break` or
    /// `continue` left holding another type than the body's end may hold
    /// either after the loop.
    fn settle_loop_exits(&mut self, block: OpenBlock) {
        for (local, (name, mut types)) in block.exits {
            for ty in self.possible_types(local) {
                add_type(&mut types, ty);
            }
            if !all_agree(&types) {
                self.branch.left_by_exit.insert(local, (name, types));
            }
        }
    }

    /// A `match` starts: its arms' own names are gathered from here.
    pub(super) fn enter_match(&mut self) {
        self.branch.matches.push(HashMap::new());
    }

    /// An arm starts. A name earlier arms gave different types holds one
    /// of them here, until this arm's pattern binds it.
    pub(super) fn enter_arm(&mut self) {
        self.open_block(BlockKind::MatchArm);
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

    /// The types as the errors show them: "`Int` and `String`".
    fn shown_types(&self, types: &[Type]) -> String {
        let mut shown: Vec<String> = Vec::new();
        for ty in types {
            let spelled = format!("`{}`", self.type_name(ty));
            if !shown.contains(&spelled) {
                shown.push(spelled);
            }
        }
        shown.join(" and ")
    }

    /// The error for a read or a binding inside a block of `local`,
    /// written `name`, while it may hold several types; `None` when it
    /// holds one.
    fn holds_several(&self, local: LocalId, name: &str) -> Option<TypeErrorKind> {
        if let Some((_, types)) = self.branch.unsettled.get(&local) {
            return Some(TypeErrorKind::LocalTypeDependsOnArm {
                name: name.to_string(),
                types: self.shown_types(types),
            });
        }
        if let Some((_, types)) = self.branch.left_by_exit.get(&local) {
            return Some(TypeErrorKind::LocalTypeDependsOnLoopExit {
                name: name.to_string(),
                types: self.shown_types(types),
            });
        }
        None
    }

    /// The type of a read of `local`, written `name` at `span`. A name
    /// that could hold several types here is refused.
    pub(super) fn read_local(&mut self, local: LocalId, name: &str, span: Span) -> Type {
        if let Some(kind) = self.holds_several(local, name) {
            self.errors.push(TypeError::new(kind, span));
            return Type::Unknown;
        }
        // A name some path left with no value (`value_before_read.rs`).
        if self.flow_refuses_read(local, name, span) {
            return Type::Unknown;
        }
        self.local_types.get(&local).cloned().unwrap_or(Type::Unknown)
    }

    /// Record that `local`, written `name` at `span`, now holds a `ty`:
    /// a `name = value` binding or a name a pattern binds. Inside a block,
    /// a name that held a value of another type before the block was
    /// entered is refused. It then takes the new type, as the author
    /// meant, so the code after it is checked as written and reports no
    /// second error for the one fault.
    pub(super) fn bind_local(&mut self, local: LocalId, name: &str, ty: Type, span: Span) {
        // It has a value from here on (`value_before_read.rs`).
        self.flow_give_value(local);
        self.branch.names.entry(local).or_insert_with(|| name.to_string());
        let in_arm = self.branch.blocks.last().map(|block| block.kind) == Some(BlockKind::MatchArm);
        if in_arm && self.bind_arm_name(local, name, &ty) {
            self.local_types.insert(local, ty);
            return;
        }
        // Bound any other way, a pattern name becomes an ordinary one.
        self.branch.pattern_names.remove(&local);
        // Nothing between the block's start and this line skips it, so a
        // name the block first bound holds `ty` from here on every path.
        let fresh_here = self.branch.blocks.last().is_none_or(|block| !block.held_before.contains(&local));
        if let Some(kind) = self.holds_several(local, name) {
            if fresh_here {
                self.branch.unsettled.remove(&local);
                self.branch.left_by_exit.remove(&local);
            } else {
                self.errors.push(TypeError::new(kind, span));
            }
            self.local_types.insert(local, ty);
            return;
        }
        if let (false, Some(block), Some(held)) =
            (fresh_here, self.branch.blocks.last(), self.local_types.get(&local))
        {
            if !held.holds_the_same_values_as(&ty) {
                let kind = TypeErrorKind::LocalChangesTypeInBlock {
                    name: name.to_string(),
                    held: self.type_name(held),
                    given: self.type_name(&ty),
                    block: block.kind.spelled().to_string(),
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
