//! A local bound again with a value native code holds differently.
//!
//! `word = 1` then `word = "a" + "b"` is one name with two types, and the
//! interpreter has always run it. Native code keeps one slot per local and
//! assumes the slot keeps one type: lowering, the ownership analysis and
//! the loop analysis all read a local's type from its bindings. An `Int`
//! and a `String` are both one machine word, so the second binding reused
//! the slot, released the number as if it were text, and the built program
//! was killed by a signal.
//!
//! So before ownership analysis each binding of another type becomes a
//! local of its own: the binding gets a fresh local, and every later
//! mention of the name in the same block names the fresh one. Every later
//! pass then sees one type per local, which is what each of them assumes.
//! A function made before the rebinding keeps the value it captured.
//!
//! A name first bound inside a block is renamed the other way round: its
//! earlier bindings take the fresh local and the rebinding keeps the
//! name's own, so a read after the block (after an `if` whose arms each
//! bind it) names the binding that ends the block. The checker holds that
//! binding's type the same on every path.
//!
//! Two places cannot be renamed, because which binding a later read sees
//! depends on the path the run took (the checker refuses both, `E0271`):
//!
//! - a local bound before a branch, given another type inside it and read
//!   after the branch, where the run may or may not have taken the branch;
//! - a local bound outside a loop and given another type inside it, where a
//!   read earlier in the loop sees the other type on the next pass.
//!
//! Native code refuses both by name ([`refusal`]), and the compiler's
//! answer for them is filed for the checker. A rebinding whose two types
//! native code holds alike (two records), or one the checker could not
//! fully type on its own and one that fills it in (`summary = None`, then
//! `summary = Some(meaning)` in a branch), is left as it is: the slot
//! holds either, as it always has.

use corvid_ast::Span;
use corvid_ir::{for_each_local_in_expr_mut, for_each_local_mut, IrBlock, IrFile, IrStmt};
use corvid_resolve::LocalId;
use corvid_types::Type;
use std::collections::HashMap;

/// A rebinding native code does not run, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetypedLocal {
    /// The agent the rebinding is written in, by id: two files may each
    /// declare an agent of one name.
    pub agent: Option<corvid_resolve::DefId>,
    pub name: String,
    pub span: Span,
    pub inside_a_loop: bool,
}

impl RetypedLocal {
    /// The refusal's words: what native code does not run, and what to
    /// write instead.
    pub fn message(&self) -> String {
        let place = if self.inside_a_loop {
            "inside a loop, though it was bound before the loop"
        } else {
            "inside a branch and reads it after the branch"
        };
        format!(
            "program gives `{name}` a value of another type {place}, which native code does not run yet; give the new value its own name (`{name}_text = ...`), or run on the interpreter (`corvid run --target interp`)",
            name = self.name
        )
    }
}

/// The first rebinding in `ir` that native code does not run, if any.
pub fn refusal(ir: &IrFile) -> Option<RetypedLocal> {
    refusals(ir).into_iter().next()
}

/// Every local of `ir` bound again with another type where the code
/// generator cannot give the new binding a local of its own, in the order
/// they are written, so a check can list them all at once.
pub fn refusals(ir: &IrFile) -> Vec<RetypedLocal> {
    let mut ir = ir.clone();
    renamed(&mut ir)
}

/// Give each rebinding of another type a local of its own, in every agent
/// of `ir`; or the first one that cannot be.
pub(crate) fn rename(ir: &mut IrFile) -> Result<(), RetypedLocal> {
    match renamed(ir).into_iter().next() {
        Some(refused) => Err(refused),
        None => Ok(()),
    }
}

/// Rename what can be renamed in every agent of `ir`, and give back each
/// rebinding that cannot be.
fn renamed(ir: &mut IrFile) -> Vec<RetypedLocal> {
    let mut next = first_unused_local(ir);
    let mut refused = Vec::new();
    for agent in &mut ir.agents {
        let mut known = HashMap::new();
        for param in &agent.params {
            known.insert(param.local_id, Known { ty: param.ty.clone(), outer: false, across_a_loop: false });
        }
        let mut in_agent = Vec::new();
        rename_block(&mut agent.body, known, &mut next, &mut in_agent);
        refused.extend(in_agent.into_iter().map(|one| RetypedLocal { agent: Some(agent.id), ..one }));
    }
    refused
}

/// What the renaming knows of a local where it is: its type now, whether
/// it was bound outside the block being walked, and whether a loop lies
/// between that binding and here.
#[derive(Clone)]
struct Known {
    ty: Type,
    outer: bool,
    across_a_loop: bool,
}

/// One past the highest local any agent names, so a fresh local is new.
pub(crate) fn first_unused_local(ir: &mut IrFile) -> u32 {
    first_unused_local_among(&mut ir.agents)
}

/// [`first_unused_local`], over `agents`.
pub(crate) fn first_unused_local_among(agents: &mut [corvid_ir::IrAgent]) -> u32 {
    let mut highest = 0;
    for agent in agents {
        for param in &agent.params {
            highest = highest.max(param.local_id.0 + 1);
        }
        for stmt in &mut agent.body.stmts {
            for_each_local_mut(stmt, &mut |local| highest = highest.max(local.0 + 1));
        }
    }
    highest
}

/// Whether native code holds a value of `old` and one of `new` alike, in
/// one slot with one ownership rule.
fn held_alike(old: &Type, new: &Type) -> bool {
    if old == new {
        return true;
    }
    // A binding the checker could not fully type on its own (`summary =
    // None`, `seen = []`) and one that fills it in are one local: the
    // checker's own rule says each fits the other.
    if (old.did_not_resolve() || new.did_not_resolve()) && (old.is_assignable_to(new) || new.is_assignable_to(old)) {
        return true;
    }
    let span = Span::new(0, 0);
    let slot = |ty: &Type| crate::lowering::cl_type_for(ty, span).ok();
    slot(old) == slot(new) && crate::ownership::is_refcounted(old) == crate::ownership::is_refcounted(new)
}

/// What renaming a block tells the block around it.
struct Renamed {
    /// The locals it gave another type, with their names, so the block
    /// around it can refuse a read of one after it: a name lives for the
    /// whole body, so one first bound in the block can be read after it too.
    retyped: Vec<(LocalId, String)>,
    /// Each local first bound in the block, and its type where the block
    /// ends, so the block around it knows the local by that type: a later
    /// binding there of another type is then a rebinding, not a first one.
    ended: HashMap<LocalId, Type>,
}

/// Rename in `block`, where `known` holds what is bound on entry.
fn rename_block(block: &mut IrBlock, mut known: HashMap<LocalId, Known>, next: &mut u32, refused: &mut Vec<RetypedLocal>) -> Renamed {
    let mut retyped = Vec::new();
    // The locals a `Let` of this block binds first: nothing outside the
    // block bound them, so a read after the block sees whichever binding
    // ended it.
    let mut first_bound_here: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
    for at in 0..block.stmts.len() {
        let stmt_span = block.stmts[at].span();
        let (before, after) = block.stmts.split_at_mut(at + 1);
        let (earlier, rest) = before.split_at_mut(at);
        let stmt = &mut rest[0];
        let inside = |known: &HashMap<LocalId, Known>, loop_body: bool| -> HashMap<LocalId, Known> {
            known
                .iter()
                .map(|(local, k)| (*local, Known { ty: k.ty.clone(), outer: true, across_a_loop: k.across_a_loop || loop_body }))
                .collect()
        };
        let mut nested = Vec::new();
        let mut ended: Vec<HashMap<LocalId, Type>> = Vec::new();
        let mut walk = |renamed: Renamed, nested: &mut Vec<(LocalId, String)>| {
            nested.extend(renamed.retyped);
            ended.push(renamed.ended);
        };
        match stmt {
            IrStmt::Let { local_id, name, ty, span, value } => {
                match known.get(local_id) {
                    Some(old) if !held_alike(&old.ty, ty) => {
                        if old.across_a_loop {
                            refused.push(RetypedLocal { agent: None, name: name.clone(), span: *span, inside_a_loop: true });
                            // Known by its new type from here, so a later
                            // binding of that type is not refused again.
                            known.insert(*local_id, Known { ty: ty.clone(), ..old.clone() });
                            continue;
                        }
                        if first_bound_here.contains(local_id) {
                            // First bound in this block: the earlier
                            // bindings, and every mention of them, take the
                            // fresh local, and this binding keeps the name's
                            // own. A read after the block then names the
                            // binding that ends it, whose type the checker
                            // holds the same on every path.
                            let (from, to) = (*local_id, LocalId(*next));
                            *next += 1;
                            let mut rename = |local: &mut LocalId| {
                                if *local == from {
                                    *local = to;
                                }
                            };
                            for prior in earlier.iter_mut() {
                                for_each_local_mut(prior, &mut rename);
                            }
                            // This binding's value reads the earlier one
                            // (`word = word.to_string()`); the binding
                            // itself keeps the name's own local.
                            for_each_local_in_expr_mut(value, &mut rename);
                            known.insert(to, old.clone());
                            known.insert(from, Known { ty: ty.clone(), outer: false, across_a_loop: false });
                            continue;
                        }
                        // The new local is named only later in this block.
                        // A read after the block, whether the name was
                        // bound before it or first bound in it, still names
                        // the old one.
                        retyped.push((*local_id, name.clone()));
                        let (from, to) = (*local_id, LocalId(*next));
                        *next += 1;
                        *local_id = to;
                        for later in after.iter_mut() {
                            for_each_local_mut(later, &mut |local| {
                                if *local == from {
                                    *local = to;
                                }
                            });
                        }
                        known.insert(to, Known { ty: ty.clone(), outer: false, across_a_loop: false });
                    }
                    Some(old) => {
                        // The local keeps the fuller of its two types, so
                        // `x = Some(1)` then `x = None` still knows `x`.
                        let ty = if ty.did_not_resolve() { old.ty.clone() } else { ty.clone() };
                        let old = Known { ty, ..old.clone() };
                        known.insert(*local_id, old);
                    }
                    None => {
                        first_bound_here.insert(*local_id);
                        known.insert(*local_id, Known { ty: ty.clone(), outer: false, across_a_loop: false });
                    }
                }
            }
            IrStmt::If { then_block, else_block, .. } => {
                walk(rename_block(then_block, inside(&known, false), next, refused), &mut nested);
                if let Some(else_block) = else_block {
                    walk(rename_block(else_block, inside(&known, false), next, refused), &mut nested);
                }
            }
            IrStmt::For { var_local, iter, body, .. } => {
                let mut entry = inside(&known, true);
                if let Type::List(item) = &iter.ty {
                    entry.insert(*var_local, Known { ty: (**item).clone(), outer: false, across_a_loop: false });
                }
                walk(rename_block(body, entry, next, refused), &mut nested);
            }
            IrStmt::While { body, .. } => walk(rename_block(body, inside(&known, true), next, refused), &mut nested),
            IrStmt::Atomic { body, .. } => walk(rename_block(body, inside(&known, false), next, refused), &mut nested),
            IrStmt::Parallel { arms, .. } => {
                for arm in arms.iter() {
                    known.insert(arm.local_id, Known { ty: arm.call.ty.clone(), outer: false, across_a_loop: false });
                }
            }
            _ => {}
        }
        // A local first bound in a nested block is known here by the type
        // that block ends with; the checker holds it the same on every
        // path that binds it. Nothing outside this block bound it, so it
        // is first bound here too: a later binding of another type renames
        // its earlier bindings, in the nested block as well, and keeps the
        // name's own local for a read after this block.
        for block_ended in ended {
            for (local, ty) in block_ended {
                if let std::collections::hash_map::Entry::Vacant(entry) = known.entry(local) {
                    entry.insert(Known { ty, outer: false, across_a_loop: false });
                    first_bound_here.insert(local);
                }
            }
        }
        // A local a nested block gave another type, read after that block
        // here: which binding the read sees depends on the path taken.
        for (local, name) in nested {
            let mut read_after = false;
            for later in after.iter_mut() {
                for_each_local_mut(later, &mut |seen| read_after |= *seen == local);
            }
            if read_after {
                refused.push(RetypedLocal { agent: None, name, span: stmt_span, inside_a_loop: false });
                continue;
            }
            // Bound before this block, or first bound in the nested one: a
            // read after this block too would name the old local.
            if known.get(&local).is_none_or(|k| k.outer) {
                retyped.push((local, name));
            }
        }
    }
    let ended = known.into_iter().filter(|(_, k)| !k.outer).map(|(local, k)| (local, k.ty)).collect();
    Renamed { retyped, ended }
}
