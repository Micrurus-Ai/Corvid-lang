//! The agent graph as a document (B47 G2): the one shape `corvid graph
//! --format json`, the dev console and an assistant asking the compiler
//! (B22) all serialize, so they cannot drift. Documented in
//! `docs/reference/agent-graph.md`, versioned by [`AGENT_GRAPH_SCHEMA`].

use super::{has_unbounded_loop, steps, ActionSurface, AgentGraph, Declared};
use corvid_types::{CostNodeKind, CostTreeNode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The schema name every graph document carries. A change a reader must
/// handle differently takes a new version.
pub const AGENT_GRAPH_SCHEMA: &str = "corvid.agent_graph.v1";

/// The whole graph: one entry per entry point drawn, and what no entry
/// point reaches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphDocument {
    pub schema: String,
    /// The source file, as the command was given it.
    pub file: String,
    pub entries: Vec<GraphEntry>,
    /// Each route and `live` declaration, rooted at its handler (G3a).
    #[serde(default)]
    pub routes: Vec<GraphRoute>,
    /// Each `schedule`, naming the entry it runs (G3c).
    #[serde(default)]
    pub schedules: Vec<GraphSchedule>,
    pub never_reached: Vec<NeverReached>,
}

/// A route or `live` declaration: where outside callers enter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphRoute {
    /// `server:METHOD path`, or `server:live path` for a `live`
    /// declaration, unique in a program; step ids under it start with it.
    pub id: String,
    pub server: String,
    pub method: String,
    pub path: String,
    /// For a `live` declaration, the row type it delivers.
    pub live: Option<String>,
    /// Who may call it; `None` (JSON `null`) for a public route.
    pub requires: Option<Requires>,
    pub location: Location,
    pub effects: Vec<String>,
    /// Worst-case cost by dimension (`cost` in US dollars), or `None` when
    /// a loop has no bound.
    pub worst_case: Option<BTreeMap<String, f64>>,
    pub steps: Vec<GraphStep>,
}

/// A `schedule`: work the program starts with no caller. The agent it
/// runs is an entry, drawn there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphSchedule {
    /// `schedule:<agent>`, with `#2` for a second schedule of one agent.
    pub id: String,
    pub cron: String,
    /// The IANA time zone the cron is read in.
    pub zone: String,
    /// The entry it runs.
    pub runs: String,
    /// What happens to a missed run, as the source writes it (`skip`,
    /// `run once`, `run each, up to 7`; schedule policy SP-1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed: Option<String>,
    /// How many times a failed run is retried before it is dead-lettered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    pub location: Location,
}

/// A `requires` policy: every listed role and permission is needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requires {
    pub authenticated: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

/// How an action is called from outside the program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionCall {
    /// The route `corvid serve` mounts it at: `POST /actions/<name>`.
    pub method: String,
    pub path: String,
    pub requires: Requires,
    /// Whether an assistant is offered it; `None` (JSON `null`) when not,
    /// which is the case unless the source says so.
    pub assistants: Option<AssistantOffer>,
    /// Each `form_for` and `button_for` naming it, in source order.
    pub used_by: Vec<ActionUse>,
}

/// An action's `assistants:` line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantOffer {
    /// `confirm` (each call waits for the person) or `allow`.
    pub mode: String,
    pub description: String,
}

/// A `form_for` or `button_for` that calls an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionUse {
    /// `form_for` or `button_for`.
    pub builder: String,
    /// The id of the agent or route containing it.
    #[serde(rename = "in")]
    pub container: String,
    pub location: Location,
}

/// One entry point: an action, or an agent nothing else calls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEntry {
    /// The agent's name; every step's id starts with it.
    pub id: String,
    /// `agent` or `action`.
    pub kind: StepKind,
    pub name: String,
    pub location: Location,
    /// Every effect a step under it declares, sorted.
    pub effects: Vec<String>,
    /// Worst-case cost by dimension (`cost` in US dollars), the numbers
    /// `@budget` checks. `None` (JSON `null`) when a loop has no bound.
    pub worst_case: Option<BTreeMap<String, f64>>,
    pub steps: Vec<GraphStep>,
    /// For an action, how it is called from outside the program (G3a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<ActionCall>,
}

/// One step a path takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphStep {
    /// The entry's name, then each enclosing step and this one by what it
    /// calls (`approve.Label`, `branch`, `loop`, `lambda` for the rest),
    /// with `pathN` for a branch's paths and `#N` for a repeat in the same
    /// block: `refund_bot/branch/path2/issue_refund`. Adding or removing
    /// an unrelated step changes no other step's id.
    pub id: String,
    pub kind: StepKind,
    /// The callee, for a tool, connector operation, Python function,
    /// prompt, agent or action; the label, for an approval; `Table.operation`
    /// for a table operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub location: Location,
    /// The effects the callee declares, or every effect under a grouping
    /// step, sorted.
    pub effects: Vec<String>,
    /// For a tool or connector operation: whether it is `dangerous`. For an
    /// approval: whether the tool it guards is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dangerous: Option<bool>,
    /// For an approval: the dangerous tool its label names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guards: Option<String>,
    /// For a table operation: the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    /// For a table operation: `get`, `insert`, `save`, `delete`, `query`
    /// for a query chain, or the aggregate that ends one (`count`, `sum`,
    /// `min`, `max`, `count_by`, `sum_by`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    /// For a loop: the most times it runs. Absent when nothing bounds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u64>,
    /// Worst-case cost by dimension (`cost` in US dollars); `None` when a
    /// loop inside it has no bound.
    pub worst_case: Option<BTreeMap<String, f64>>,
    /// The steps inside an agent, action or loop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<GraphStep>,
    /// A branch's paths, each its own list of steps (an empty one does
    /// nothing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<GraphStep>>,
}

/// A declaration nothing reaches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeverReached {
    pub kind: StepKind,
    pub name: String,
    pub location: Location,
}

/// Where something is: 1-based line and column (in characters), and the
/// file when it is not the document's own (a step inside an imported
/// agent), relative to the root file's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Agent,
    Action,
    Tool,
    ConnectorOperation,
    PythonFunction,
    Prompt,
    Approval,
    Branch,
    Loop,
    /// A function value whose body runs any number of times.
    Lambda,
    /// A table write, or a query chain run as one statement.
    TableOperation,
}

impl StepKind {
    /// The kind as a reader says it: `tool`, `connector operation`.
    pub fn word(self) -> &'static str {
        match self {
            StepKind::Agent => "agent",
            StepKind::Action => "action",
            StepKind::Tool => "tool",
            StepKind::ConnectorOperation => "connector operation",
            StepKind::PythonFunction => "Python function",
            StepKind::Prompt => "prompt",
            StepKind::Approval => "approval",
            StepKind::Branch => "branch",
            StepKind::Loop => "loop",
            StepKind::Lambda => "lambda",
            StepKind::TableOperation => "table operation",
        }
    }
}

impl GraphDocument {
    /// `graph` as a document. `file` names the source in it; `source` is
    /// the text, which turns spans into lines and columns.
    pub fn new(graph: &AgentGraph, file: &str, source: &str) -> Self {
        let build = Builder { declared: &graph.declared, files: &graph.files, source };
        let entries = graph
            .entries
            .iter()
            .map(|entry| {
                let tree = &entry.tree;
                let steps = build.step_list(&tree.children, &tree.name);
                GraphEntry {
                    id: tree.name.clone(),
                    kind: build.declared.get(&tree.name).map_or(StepKind::Agent, |d| d.kind),
                    name: tree.name.clone(),
                    location: build.location(tree.span),
                    effects: union(&steps),
                    worst_case: (entry.bounded && !has_unbounded_loop(tree)).then(|| worst_case(tree)),
                    steps,
                    action: graph.actions.get(&tree.name).map(|surface| build.action(&tree.name, surface)),
                }
            })
            .collect();
        let routes = graph
            .routes
            .iter()
            .map(|route| {
                let tree = &route.estimate.tree;
                let steps = build.step_list(&tree.children, &route.id);
                GraphRoute {
                    id: route.id.clone(),
                    server: route.server.clone(),
                    method: route.method.to_string(),
                    path: route.path.clone(),
                    live: route.live.clone(),
                    requires: route.policy.as_ref().map(requires),
                    location: build.location(tree.span),
                    effects: union(&steps),
                    worst_case: (route.estimate.bounded && !has_unbounded_loop(tree)).then(|| worst_case(tree)),
                    steps,
                }
            })
            .collect();
        let never_reached = graph
            .never_reached
            .iter()
            .map(|(kind, name, span)| NeverReached { kind: *kind, name: name.clone(), location: build.location(*span) })
            .collect();
        let schedules = graph
            .schedules
            .iter()
            .map(|s| GraphSchedule {
                id: s.id.clone(),
                cron: s.cron.clone(),
                zone: s.zone.clone(),
                runs: s.runs.clone(),
                missed: s.missed.clone(),
                retries: s.retries,
                location: build.location(s.span),
            })
            .collect();
        GraphDocument {
            schema: AGENT_GRAPH_SCHEMA.to_string(),
            file: file.to_string(),
            entries,
            routes,
            schedules,
            never_reached,
        }
    }
}

struct Builder<'a> {
    declared: &'a BTreeMap<String, Declared>,
    files: &'a BTreeMap<String, super::ModuleFile>,
    source: &'a str,
}

impl Builder<'_> {
    fn location(&self, span: corvid_ast::Span) -> Location {
        self.location_in(None, span)
    }

    /// `span` in the file `file` names (a module's path, as a tree node
    /// records it), or in the document's own file.
    fn location_in(&self, file: Option<&str>, span: corvid_ast::Span) -> Location {
        let module = file.and_then(|path| self.files.get(path));
        let source = module.map_or(self.source, |module| module.source.as_str());
        // The one line-and-column reading, which never slices inside a
        // character of a non-ASCII line.
        let (line, column) = corvid_ast::line_column(source, span.start);
        Location { file: module.map(|module| module.label.clone()), line, column }
    }

    fn action(&self, name: &str, surface: &ActionSurface) -> ActionCall {
        ActionCall {
            method: "POST".to_string(),
            path: format!("{}{name}", corvid_types::action_input::ACTIONS_PATH),
            requires: requires(&surface.policy),
            assistants: surface.assistants.as_ref().map(|offer| AssistantOffer {
                mode: offer.mode.as_str().to_string(),
                description: offer.description.clone(),
            }),
            used_by: surface
                .used_by
                .iter()
                .map(|site| ActionUse {
                    builder: site.builder.to_string(),
                    container: site.container.clone(),
                    location: Location {
                        file: site.module.as_deref().map(|path| self.files.get(path).map_or_else(|| path.to_string(), |module| module.label.clone())),
                        line: site.line,
                        column: site.column,
                    },
                })
                .collect(),
        }
    }

    fn step_list(&self, children: &[CostTreeNode], parent: &str) -> Vec<GraphStep> {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        steps(children)
            .into_iter()
            .map(|node| {
                let segment = id_segment(node);
                let count = seen.entry(segment.clone()).or_insert(0);
                *count += 1;
                let id = match *count {
                    1 => format!("{parent}/{segment}"),
                    n => format!("{parent}/{segment}#{n}"),
                };
                self.step(node, id)
            })
            .collect()
    }

    fn step(&self, node: &CostTreeNode, id: String) -> GraphStep {
        let declared = self.declared.get(&node.name);
        let kind = match node.kind {
            CostNodeKind::Tool => declared.map_or(StepKind::Tool, |d| d.kind),
            CostNodeKind::Prompt => StepKind::Prompt,
            CostNodeKind::Agent => declared.map_or(StepKind::Agent, |d| d.kind),
            CostNodeKind::Approval => StepKind::Approval,
            CostNodeKind::Branch => StepKind::Branch,
            CostNodeKind::Table { .. } => StepKind::TableOperation,
            CostNodeKind::Loop { .. } if node.name == "lambda" => StepKind::Lambda,
            // `steps` never yields a grouping node; a connector's retries
            // and polls are a bounded loop around its call.
            CostNodeKind::Loop { .. } | CostNodeKind::Sequence | CostNodeKind::Condition => StepKind::Loop,
        };
        let calls = matches!(node.kind, CostNodeKind::Tool | CostNodeKind::Prompt | CostNodeKind::Agent);
        let (steps, paths) = match node.kind {
            CostNodeKind::Branch => {
                let paths = node
                    .children
                    .iter()
                    .enumerate()
                    .map(|(index, path)| self.step_list(std::slice::from_ref(path), &format!("{id}/path{}", index + 1)))
                    .collect();
                (Vec::new(), paths)
            }
            CostNodeKind::Agent | CostNodeKind::Loop { .. } => (self.step_list(&node.children, &id), Vec::new()),
            _ => (Vec::new(), Vec::new()),
        };
        let effects = match (node.kind.clone(), declared) {
            (CostNodeKind::Tool | CostNodeKind::Prompt, Some(d)) => {
                let mut effects = d.effects.clone();
                effects.sort();
                effects.dedup();
                effects
            }
            _ => union(steps.iter().chain(paths.iter().flatten())),
        };
        let guards = (node.kind == CostNodeKind::Approval)
            .then(|| {
                self.declared
                    .iter()
                    .find(|(name, d)| d.dangerous && corvid_types::approve_label_for(name) == node.name)
                    .map(|(name, _)| name.clone())
            })
            .flatten();
        let dangerous = match node.kind {
            CostNodeKind::Tool => Some(node.dangerous),
            CostNodeKind::Approval => Some(guards.is_some()),
            _ => None,
        };
        GraphStep {
            id,
            kind,
            name: match node.kind {
                CostNodeKind::Table { operation } => Some(format!("{}.{operation}", node.name)),
                _ => (calls || node.kind == CostNodeKind::Approval).then(|| node.name.clone()),
            },
            location: self.location_in(node.file.as_deref(), node.span),
            effects,
            dangerous,
            guards,
            table: matches!(node.kind, CostNodeKind::Table { .. }).then(|| node.name.clone()),
            operation: match node.kind {
                CostNodeKind::Table { operation } => Some(operation.to_string()),
                _ => None,
            },
            iterations: match node.kind {
                CostNodeKind::Loop { iterations } => iterations,
                _ => None,
            },
            worst_case: (!has_unbounded_loop(node)).then(|| worst_case(node)),
            steps,
            paths,
        }
    }
}

/// A step's part of its id: what it calls, so adding or removing an
/// unrelated step elsewhere changes no other step's id. `#2`, `#3` mark a
/// repeat of the same segment in the same block.
fn id_segment(node: &CostTreeNode) -> String {
    match node.kind {
        CostNodeKind::Tool | CostNodeKind::Prompt | CostNodeKind::Agent => node.name.clone(),
        CostNodeKind::Approval => format!("approve.{}", node.name),
        CostNodeKind::Branch => "branch".to_string(),
        CostNodeKind::Table { operation } => format!("{}.{operation}", node.name),
        CostNodeKind::Loop { .. } if node.name == "lambda" => "lambda".to_string(),
        CostNodeKind::Loop { .. } | CostNodeKind::Sequence | CostNodeKind::Condition => "loop".to_string(),
    }
}

fn requires(policy: &corvid_ast::RoutePolicy) -> Requires {
    Requires {
        authenticated: policy.requires_auth(),
        roles: policy.roles.clone(),
        permissions: policy.permissions.clone(),
    }
}

/// Every effect the steps declare, sorted, once each.
fn union<'a>(steps: impl IntoIterator<Item = &'a GraphStep>) -> Vec<String> {
    let all: BTreeSet<&String> = steps.into_iter().flat_map(|step| step.effects.iter()).collect();
    all.into_iter().cloned().collect()
}

fn worst_case(node: &CostTreeNode) -> BTreeMap<String, f64> {
    // The graph document carries numbers, read from the exact amounts.
    node.costs.iter().map(|(dim, value)| (dim.clone(), value.to_float())).collect()
}
