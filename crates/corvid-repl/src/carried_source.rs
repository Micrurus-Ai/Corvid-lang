//! A function the REPL carries to later turns as its source (RC-1): the
//! text the person typed, the values it captured as hidden parameters, and
//! snapshots of the carried functions it calls, declared again at the start
//! of each later turn so that turn's checks see its calls.

use corvid_ir::{IrBlock, IrStmt};
use corvid_types::{Checked, Type};

use crate::{carried_function, session_source, StoredLocal};

/// A function carried as its source: the lambda as the person typed it,
/// and the values its body read when it was made, each carried as a
/// hidden parameter so the function sees exactly those values.
#[derive(Clone)]
pub(crate) struct CarriedLambda {
    pub(crate) lambda: String,
    /// The lambda as the person typed it, shown in an error, and where
    /// each rename in `lambda` is: its start, the hidden name's length and
    /// the typed name's, so an error's column maps back to `written`.
    pub(crate) written: String,
    pub(crate) renames: Vec<(usize, usize, usize)>,
    pub(crate) captures: Vec<StoredLocal>,
    /// The functions carried as their source that this one calls, each a
    /// snapshot taken when this one was made, under a hidden name its
    /// `lambda` was rewritten to use. Each is declared again just before
    /// this one, so a later turn checks its calls too, and binding the
    /// original name to another function later does not change this one.
    pub(crate) uses: Vec<StoredLocal>,
}

/// Each local in the order a turn agent declares it: a function carried
/// as its source comes after every function it uses, which come first in
/// their own order.
/// Each comes with the function that uses it, when it is a snapshot.
pub(crate) fn declaration_order(locals: &[StoredLocal]) -> Vec<(&StoredLocal, Option<&str>)> {
    fn push<'a>(local: &'a StoredLocal, user: Option<&'a str>, order: &mut Vec<(&'a StoredLocal, Option<&'a str>)>) {
        if let Some(function) = &local.source {
            for used in &function.uses {
                push(used, Some(shown_local_name(&local.name)), order);
            }
        }
        order.push((local, user));
    }
    let mut order = Vec::new();
    for local in locals {
        push(local, None, &mut order);
    }
    order
}

/// The name a person gave a local: a used function's snapshot shows the
/// name it was bound to.
pub(crate) fn shown_local_name(name: &str) -> &str {
    name.strip_prefix("__repl_uses")
        .and_then(|rest| rest.split_once('_'))
        .filter(|(number, _)| number.chars().all(|c| c.is_ascii_digit()))
        .map_or(name, |(_, used)| used)
}

/// A name for a used function's snapshot that no other local has: hidden,
/// so it is never the person's, and numbered, so two snapshots of
/// functions once bound to the same name never meet in one turn.
pub(crate) fn snapshot_name(used: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("__repl_uses{number}_{used}")
}

/// `local` as a function carried by its source: the lambda the person
/// bound it to in this turn, or the list, record or option of lambdas they
/// built at the prompt, with the values its functions read. `Err(None)`
/// when it was not built that way at the prompt; `Err(Some(reason))` when
/// it was, but cannot be carried yet.
pub(crate) fn carried_lambda(
    typed: &IrBlock,
    local: &StoredLocal,
    agent: &corvid_ir::IrAgent,
    checked: &Checked,
    layout: &session_source::Layout,
    write_type: &dyn Fn(&Type) -> Option<String>,
    declared_again: &std::collections::HashMap<corvid_resolve::LocalId, StoredLocal>,
) -> Result<CarriedLambda, Option<String>> {
    if !carried_function::holds_function(&local.value) {
        return Err(None);
    }
    // A lambda, or a list, record or option built of lambdas and literals
    // at the prompt: building it again makes the same value.
    let lambda_expr = typed
        .stmts
        .iter()
        .rev()
        .find_map(|stmt| match stmt {
            IrStmt::Let { name, value, .. } if *name == local.name && carried_function::builds_only(value) => Some(value),
            _ => None,
        })
        .ok_or(None)?;
    let lambda = layout.text.get(lambda_expr.span.start..lambda_expr.span.end).ok_or(None)?;
    if lambda.contains('\n') {
        return Err(Some("a function carried as its source must be written on one line".into()));
    }
    let mut names = std::collections::HashMap::new();
    for param in &agent.params {
        names.insert(param.local_id, (param.name.clone(), param.ty.clone()));
    }
    for stmt in &agent.body.stmts {
        if let IrStmt::Let { local_id, name, ty, .. } = stmt {
            names.insert(*local_id, (name.clone(), ty.clone()));
        }
    }
    let mut captures = Vec::new();
    let mut uses = Vec::new();
    let mut renames = Vec::new();
    for (local_id, value) in carried_function::captured_in(&local.value) {
        let Some((name, ty)) = names.get(&local_id).cloned() else {
            return Err(Some("it captures a value the REPL cannot name".into()));
        };
        // A function carried as its source that this one calls: an earlier
        // turn's, declared again at the top of this turn. (A turn is one
        // statement, so no function this turn made can be captured.)
        if let Some(mut used) = declared_again.get(&local_id).cloned() {
            let hidden = snapshot_name(&name);
            renames.push((local_id, name.clone(), hidden.clone()));
            used.name = hidden;
            uses.push(used);
            continue;
        }
        let ty = checked.local_types.get(&local_id).cloned().unwrap_or(ty);
        if session_source::is_hidden(&name) {
            return Err(Some(format!("it captures `{name}`, a name the REPL keeps for itself")));
        }
        if let Some(reason) = carried_function::why_not_carried(&value) {
            return Err(Some(format!("it captures `{name}`: {reason}")));
        }
        let Some(ty_source) = write_type(&ty) else {
            return Err(Some(format!("it captures `{name}`, a `{}` that cannot be written as a parameter yet", ty.display_name())));
        };
        captures.push(StoredLocal { name, ty, ty_source, value, source: None });
    }
    let written = lambda.to_string();
    let (lambda, renames) = rename_uses(lambda, lambda_expr, &renames)?;
    Ok(CarriedLambda { lambda, written, renames, captures, uses })
}

/// `lambda`'s text with each read or call of a used function renamed to
/// its snapshot's hidden name, found by the local it reads, so a string or
/// another name that merely spells the same word is left alone.
fn rename_uses(
    lambda: &str,
    lambda_expr: &corvid_ir::IrExpr,
    renames: &[(corvid_resolve::LocalId, String, String)],
) -> Result<(String, Vec<(usize, usize, usize)>), Option<String>> {
    let mut places = Vec::new();
    corvid_ir::for_each_subexpr(lambda_expr, &mut |expr| {
        let read = match &expr.kind {
            corvid_ir::IrExprKind::Local { local_id, .. } => Some(*local_id),
            corvid_ir::IrExprKind::Call { kind: corvid_ir::IrCallKind::ClosureLocal { local_id, .. }, .. } => Some(*local_id),
            _ => None,
        };
        if let Some((_, name, hidden)) = read.and_then(|read| renames.iter().find(|(local_id, _, _)| *local_id == read)) {
            places.push((expr.span.start - lambda_expr.span.start, name.clone(), hidden.clone()));
        }
    });
    places.sort_by(|a, b| b.0.cmp(&a.0));
    places.dedup_by_key(|place| place.0);
    // Renamed from the end, so each earlier start still holds.
    let mut text = lambda.to_string();
    for (start, name, hidden) in &places {
        if text.get(*start..start + name.len()) != Some(name.as_str()) {
            return Err(Some(format!("it calls `{name}` in a way the REPL cannot carry yet")));
        }
        text.replace_range(*start..start + name.len(), hidden);
    }
    // Where each rename sits in the renamed text, first to last.
    let mut shift = 0;
    let mut renames = Vec::new();
    for (start, name, hidden) in places.iter().rev() {
        renames.push((start + shift, hidden.len(), name.len()));
        shift += hidden.len() - name.len();
    }
    Ok((text, renames))
}
