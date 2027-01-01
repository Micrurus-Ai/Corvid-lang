//! The statuses a route that answers a page gives beside `200`: each
//! `return status 422 <page>` its body writes, and `303` where it can send
//! the browser on with `std:ui`'s `redirect_page`.
//!
//! The redirect is found in the route's body and in the functions and
//! methods of its own file that the body calls. One made inside another file is not seen
//! here, so the contract does not claim to list every `303`.

use corvid_ast::{visit::walk_block, Block, Decl, Expr, File, HttpRouteDecl, RouteResponseKind, Stmt};
use corvid_resolve::{Binding, DefId, Resolved};
use corvid_types::effects::{method_agents, method_call_target};
use corvid_types::Checked;
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a route that sends the browser on is answered with.
pub const MOVED_ON: u16 = 303;

/// The page statuses of `route`, in order, `200` left out. Empty for a
/// route that answers no page.
pub fn statuses(route: &HttpRouteDecl, file: &File, resolved: &Resolved, checked: &Checked) -> Vec<u16> {
    if !matches!(route.response.kind, RouteResponseKind::Html) {
        return Vec::new();
    }
    let mut found = BTreeSet::new();
    walk_block(
        &route.body,
        &mut |stmt| {
            if let Stmt::Return { status: Some(status), .. } = stmt {
                found.extend(status.refusal());
            }
        },
        &mut |_| {},
    );
    if sends_the_browser_on(&route.body, &bodies_of(file, resolved), resolved, checked) {
        found.insert(MOVED_ON);
    }
    found.into_iter().collect()
}

/// The body of each function and method the file declares.
fn bodies_of<'a>(file: &'a File, resolved: &Resolved) -> HashMap<DefId, &'a Block> {
    file.decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Agent(agent) => Some((&agent.name.name, &agent.body)),
            Decl::Fn(calc) => Some((&calc.name.name, &calc.body)),
            _ => None,
        })
        .filter_map(|(name, body)| Some((resolved.symbols.lookup_def(name)?, body)))
        .chain(method_agents(file, resolved).into_iter().map(|(method, agent)| (method, &agent.body)))
        .collect()
}

fn sends_the_browser_on(route: &Block, bodies: &HashMap<DefId, &Block>, resolved: &Resolved, checked: &Checked) -> bool {
    let mut seen: HashSet<DefId> = HashSet::new();
    let mut waiting = vec![route];
    let mut moves_on = false;
    while let Some(body) = waiting.pop() {
        walk_block(body, &mut |_| {}, &mut |expr| {
            let Expr::Call { callee, .. } = expr else { return };
            moves_on |= checked.imported_calls.get(&callee.span()).is_some_and(|target| target.is_redirect_page());
            let called = match callee.as_ref() {
                Expr::Ident { name, .. } => match resolved.bindings.get(&name.span) {
                    Some(Binding::Decl(called)) => Some(*called),
                    _ => None,
                },
                // `value.name(...)`, as the checker resolved it.
                callee => method_call_target(callee, &checked.method_calls),
            };
            if let Some(called) = called.filter(|called| seen.insert(*called)) {
                waiting.extend(bodies.get(&called).copied());
            }
        });
    }
    moves_on
}
