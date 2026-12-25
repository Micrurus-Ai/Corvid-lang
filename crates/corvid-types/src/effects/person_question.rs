//! The question to a person, `ask` or `choose`, that code can reach, and
//! the calls that lead to it.
//!
//! What counts as reaching one is what the effect analyzer counts as
//! reaching the `human` effect: the same body walk (`collect_body_effects`)
//! and the same resolution of a call into another `.cor` module
//! (`imported_target`), so the two can never disagree. This only keeps the
//! way there, so a refusal can name it.

use super::analyze::{collect_body_effects, collect_expr_effects, find_agent, imported_target, BodyEffects, ImportedCall};
use super::cost::CostImports;
use corvid_resolve::{DeclKind, DefId, Resolved, ResolvedModule};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

/// A question to a person that code can reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonQuestion {
    /// `ask` or `choose`.
    pub asks: &'static str,
    /// The agents called on the way, in order, as each call is written;
    /// the last is the one whose body asks. Empty when the code asks itself.
    pub calls: Vec<String>,
}

impl PersonQuestion {
    /// The way to the question, as `` `pick_team` → `ask` ``.
    pub fn path(&self) -> String {
        self.calls
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(self.asks))
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(" → ")
    }
}

/// An agent the walk enters: one of the file checked, or of a module it
/// imports.
enum Callee<'m> {
    Here(DefId),
    There { module: &'m ResolvedModule, id: DefId },
}

/// The question to a person `block` can reach, through the agents it
/// calls, in this file and in the modules it imports; the one with the
/// fewest calls on the way.
pub fn person_question_in_block(
    block: &corvid_ast::Block,
    file: &corvid_ast::File,
    resolved: &Resolved,
    imports: Option<&CostImports<'_>>,
    methods: &super::MethodCalls,
) -> Option<PersonQuestion> {
    let mut body = BodyEffects::default();
    collect_body_effects(block, file, resolved, methods, &mut body);
    reach(body, Vec::new(), file, resolved, imports, methods)
}

/// The question to a person the call `call` can reach: the agent it calls,
/// in this file or in the module a `use` name comes from, and what its
/// arguments call. A schedule is followed through this, as the call each of
/// its runs makes (`ScheduleDecl::target_call`).
pub fn person_question_in_call(
    call: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &Resolved,
    imports: Option<&CostImports<'_>>,
    methods: &super::MethodCalls,
) -> Option<PersonQuestion> {
    let mut body = BodyEffects::default();
    collect_expr_effects(call, file, resolved, methods, &mut body);
    reach(body, Vec::new(), file, resolved, imports, methods)
}

/// The question to a person the agent `name` of `file` can reach, its own
/// name first on the way.
pub fn person_question_in_agent(
    name: &str,
    file: &corvid_ast::File,
    resolved: &Resolved,
    imports: Option<&CostImports<'_>>,
    methods: &super::MethodCalls,
) -> Option<PersonQuestion> {
    let agent = find_agent(file, name)?;
    person_question_in_block(&agent.body, file, resolved, imports, methods).map(|mut question| {
        question.calls.insert(0, name.to_string());
        question
    })
}

/// Breadth first from a body already walked, so the way named is the
/// shortest.
fn reach<'m>(
    start: BodyEffects,
    prefix: Vec<String>,
    file: &corvid_ast::File,
    resolved: &Resolved,
    imports: Option<&CostImports<'m>>,
    methods: &super::MethodCalls,
) -> Option<PersonQuestion> {
    let mut seen_here: HashSet<DefId> = HashSet::new();
    let mut seen_there: HashSet<(PathBuf, DefId)> = HashSet::new();
    let mut pending: VecDeque<(Callee<'m>, Vec<String>)> = VecDeque::new();

    // What a body asks, or else the agents it calls, queued with the way.
    let visit = |body: BodyEffects,
                     way: Vec<String>,
                     place: Option<&'m ResolvedModule>,
                     pending: &mut VecDeque<(Callee<'m>, Vec<String>)>|
     -> Option<PersonQuestion> {
        if let Some(asks) = body.asks {
            return Some(PersonQuestion { asks, calls: way });
        }
        // An agent declared as a method is named `Type.method`.
        let names_of = |id: DefId| match place {
            None => super::agent_decl(file, resolved, id).map(|(_, name)| name),
            Some(module) => super::agent_decl(module.file.as_ref(), &module.resolved, id).map(|(_, name)| name),
        }
        .unwrap_or_else(|| place.map_or(resolved, |module| module.resolved.as_ref()).symbols.get(id).name.clone());
        for id in &body.agents {
            let mut next = way.clone();
            next.push(names_of(*id));
            let callee = match place {
                None => Callee::Here(*id),
                Some(module) => Callee::There { module, id: *id },
            };
            pending.push_back((callee, next));
        }
        let Some(imports) = imports else { return None };
        // A call out of a module is resolved with that module's imports.
        let there;
        let resolving = match place {
            None => imports,
            Some(module) => {
                there = CostImports { all_modules: imports.all_modules, here: module.imports.clone(), config: imports.config };
                &there
            }
        };
        for call in &body.imported {
            let Some((module, name, kind)) = imported_target(call, resolving) else { continue };
            if kind != DeclKind::Agent {
                continue;
            }
            let mut next = way.clone();
            next.push(match call {
                ImportedCall::Use(written) => written.clone(),
                ImportedCall::Alias { alias, name } => format!("{alias}.{name}"),
            });
            let Some(id) = module.resolved.symbols.lookup_def(&name) else { continue };
            pending.push_back((Callee::There { module, id }, next));
        }
        None
    };

    if let Some(found) = visit(start, prefix, None, &mut pending) {
        return Some(found);
    }
    while let Some((callee, way)) = pending.pop_front() {
        let mut body = BodyEffects::default();
        let place = match callee {
            Callee::Here(id) => {
                if !seen_here.insert(id) {
                    continue;
                }
                let Some((agent, _)) = super::agent_decl(file, resolved, id) else { continue };
                collect_body_effects(&agent.body, file, resolved, methods, &mut body);
                None
            }
            Callee::There { module, id } => {
                if !seen_there.insert((module.path.clone(), id)) {
                    continue;
                }
                let Some((agent, _)) = super::agent_decl(module.file.as_ref(), &module.resolved, id) else { continue };
                // Its method calls, as the module's own check resolved them.
                collect_body_effects(&agent.body, module.file.as_ref(), &module.resolved, super::module_method_calls(module), &mut body);
                Some(module)
            }
        };
        if let Some(found) = visit(body, way, place, &mut pending) {
            return Some(found);
        }
    }
    None
}
