# The agent graph: `corvid graph`

`corvid graph` draws what each agent does, from the compiled program: every tool, connector operation, Python function, prompt, nested agent, table operation and `approve`, the paths of each branch, and each loop's bound. Every step shows its worst-case cost and where it is in the source. Dangerous tools are marked. Tools, connector operations and prompts that no entry point reaches are listed.

The graph is the tree `@budget` checks, not a second description of the program. So it cannot drift from the code, and its numbers are the ones the budget check compares.

```console
$ corvid graph refund.cor
agent refund_bot                                 worst case $0.030
├─ tool lookup_order                             free                     refund.cor:22
├─ approve IssueRefund                           a person decides         refund.cor:23
├─ one of these paths                            $0.020                   refund.cor:25
│  ├─ path 1
│  │  └─ prompt escalate                         $0.020                   refund.cor:26
│  └─ path 2
│     └─ tool issue_refund (dangerous)           $0.010                   refund.cor:28
└─ loop, at most 50 times                        $0.010                   refund.cor:29
   └─ tool notify                                $0.0002                  refund.cor:30

Never reached:
  tool archive_order (refund.cor:16)
```

The program is the `agent-graph` tour topic (`corvid tour --topic agent-graph`).

## The command

```sh
corvid graph [FILE] [--agent NAME] [--format text|mermaid|json]
```

- `FILE` defaults to the project's `src/main.cor`. A program that does not check prints its errors, and the command exits 1.
- Without `--agent`, every **entry point** is drawn: each action, each public agent, and each agent no other agent calls. Route handlers and scheduled agents are among those. `--agent NAME` draws one agent, and the never-reached list still covers every entry point, so naming one agent does not make the rest of the program look unused. An unknown name exits 1.
- A step's location is the line that calls it. A never-reached declaration's location is where it is declared.
- A call into an imported `.cor` module is followed there: an imported agent's steps are drawn under the call, located in their own file (`billing.cor:7`), and costed with that module's effects, the way `@budget` charges them.

## What a step costs

- A step's cost is its worst case in each dimension the program declares. `cost` is in US dollars. A cost under a tenth of a cent shows its digits (`$0.0002`).
- A branch costs its most expensive path. A loop with a known bound costs its body times the bound. That bound comes from a list literal, `range(start, end)`, a query's `take`, or a refined field or parameter.
- A loop nothing bounds, and a lambda whose body costs something, are drawn with their steps but have **no bound**. Their cost reads `no bound`, never a number, because the number would cover one pass, not the worst case. `@budget` refuses to pass such an agent for the same reason.
- An `approve` costs nothing and reads `a person decides`.
- A connector operation's retries and polls are a bounded loop around its call.
- A table operation costs nothing. It is drawn so that a reader can see what reaches persistence.

## Mermaid

`--format mermaid` writes a flowchart for a pull request or the docs. Steps follow one another in the order they run. A branch fans out to its paths, and the paths meet again at the next step. A loop's body runs from the loop node and returns to it on a dotted edge. Each kind of step has its own shape:

| Step | Shape |
| --- | --- |
| entry point | stadium |
| tool, connector operation, Python function | box |
| prompt | rounded box |
| nested agent | subroutine |
| `approve` | parallelogram |
| branch | diamond |
| loop | hexagon |
| table operation | cylinder |

Dangerous tools are outlined in red. The never-reached declarations are a separate group.

## JSON

`--format json` writes a `GraphDocument` (`corvid_driver::agent_graph`). That one serde type is what the dev console and an assistant asking the compiler (B22) serialize, so every reader gets the same shape. Every document carries `"schema": "corvid.agent_graph.v1"`, and a change a reader must handle differently takes a new version.

```json
{
  "schema": "corvid.agent_graph.v1",
  "file": "refund.cor",
  "entries": [
    {
      "id": "refund_bot",
      "kind": "agent",
      "name": "refund_bot",
      "location": { "line": 21, "column": 1 },
      "effects": ["dangerous", "lookup", "message", "model_call", "payment"],
      "worst_case": { "cost": 0.03, "latency_ms": 0.0, "tokens": 0.0 },
      "steps": [
        { "id": "refund_bot/lookup_order", "kind": "tool", "name": "lookup_order", "location": { "line": 22, "column": 14 },
          "effects": ["lookup"], "dangerous": false, "worst_case": { "cost": 0.0, "latency_ms": 0.0, "tokens": 0.0 } },
        { "id": "refund_bot/approve.IssueRefund", "kind": "approval", "name": "IssueRefund", "location": { "line": 23, "column": 5 },
          "effects": [], "dangerous": true, "guards": "issue_refund", "worst_case": { "cost": 0.0, "latency_ms": 0.0, "tokens": 0.0 } }
      ]
    }
  ],
  "never_reached": [
    { "kind": "tool", "name": "archive_order", "location": { "line": 16, "column": 1 } }
  ]
}
```

An **entry** has `id`, `kind` (`agent` or `action`), `name`, `location`, `effects`, `worst_case` and `steps`.

Each **step** has these fields:

| Field | Meaning |
| --- | --- |
| `id` | The entry's name, then each enclosing step and this one, each named by what it calls (`approve.Label` for an approval; `branch`, `loop` or `lambda` otherwise), with `pathN` for a branch's paths: `refund_bot/branch/path2/issue_refund`. A repeat of the same name in the same block is `#2`, `#3`: `refund_bot/lookup_order#2`. Adding or removing an unrelated step changes no other step's id, so a coding assistant's saved reference keeps its meaning. |
| `kind` | `tool`, `connector_operation`, `python_function`, `prompt`, `agent`, `action`, `approval`, `table_operation`, `branch`, `loop` or `lambda`. |
| `name` | The callee, for a call. The label, for an approval. `Table.operation` for a table operation. Absent for a branch or loop. |
| `location` | 1-based `line` and `column` (in characters) of the call, and `file` (relative to the root file's folder) when the step is in an imported module rather than the document's own file. |
| `effects` | The effects the callee declares with `uses`, plus `dangerous` for a dangerous tool. For an agent, branch or loop, every effect under it. Sorted. |
| `dangerous` | For a tool or connector operation, whether it is dangerous. For an approval, whether the tool it guards is. |
| `guards` | For an approval, the dangerous tool its label names (`IssueRefund` guards `issue_refund`, by the rule the checker uses). |
| `table`, `operation` | For a table operation, the table and what it does: `get`, `insert`, `save` or `delete`; `query` for a query chain; or the aggregate that ends one (`count`, `sum`, `min`, `max`, `count_by`, `sum_by`). A chain such as `Card.where(...).order_by(...).take(10)` runs as one statement, so it is one step. |
| `iterations` | For a loop, the most times it runs. Absent when nothing bounds it. |
| `worst_case` | Worst-case cost by dimension, as numbers (`cost` in US dollars), or `null` when a loop inside has no bound. |
| `steps` | The steps inside a nested agent, action or loop. |
| `paths` | A branch's paths, each a list of steps. An empty list is a path that does nothing. |

`never_reached` lists each tool, connector operation and prompt that no entry point or route reaches, with its `kind`, `name` and declared `location`.

### Routes and actions

Routes and `live` declarations are where outside callers enter, so each is a root of its own in `routes`, drawn under the other entry points in the text and Mermaid forms:

```console
action archive_card                              worst case $0.001
└─ tool notify_watchers                          $0.001                   board.cor:31
   POST /actions/archive_card, needs permission board.edit, offered to assistants (confirm), button_for in board_app:GET /cards/{card} (board.cor:42)

live /boards/{board}/cards -> Card, needs permission board.view worst case free
```

A **route** has these fields:

| Field | Meaning |
| --- | --- |
| `id` | `server:METHOD path`, or `server:live path` for a `live` declaration, which may share a GET route's path. Step ids under the route start with it. |
| `server`, `method`, `path` | As declared. |
| `live` | For a `live` declaration, the row type it delivers; otherwise `null`. |
| `requires` | `{authenticated, roles, permissions}`, or `null` for a public route, so a missing policy is never mistaken for an empty one. |
| `location`, `effects`, `worst_case`, `steps` | As for an entry. The handler is costed by the analysis that costs an agent's body. |

An agent a route calls is drawn under the route, not as an entry of its own, unless it is public or an action.

A **schedule** is work the program starts with no caller. The agent it runs is an entry, drawn once there, so `schedules` names it rather than drawing it again. Text prints `schedule 0 8 * * * America/New_York -> daily_brief (missed: run once, retries: 3) (brief.cor:10)`, and Mermaid draws the schedule, with its policy on a second line, and an edge to the agent.

| Field | Meaning |
| --- | --- |
| `id` | `schedule:<agent>`, with `#2` for a second schedule of the same agent. |
| `cron`, `zone` | As declared; the cron is read in the IANA time zone `zone`. |
| `runs` | The entry it runs. |
| `missed`, `retries` | What happens to a missed run (`skip`, `run once`, `run each, up to N`) and how many times a failed run is retried, as the schedule declares them. |
| `location` | Where the schedule is declared. |

An **action** entry also has `action`:

| Field | Meaning |
| --- | --- |
| `method`, `path` | The route `corvid serve` mounts it at: `POST /actions/<name>`. |
| `requires` | The action's `requires` policy. |
| `assistants` | `{mode, description}` from its `assistants:` line, or `null` when no assistant is offered it. Nothing is offered to an assistant unless the source says so. |
| `used_by` | Each `form_for` and `button_for` naming the action: its `builder`, the id of the agent or route it is `in`, and its `location`. |

## Developer console

`corvid dev examples/project_board/src/main.cor` serves the graph alongside the action forms. The **Agent graph** section shows entries and routes as roots, with ordered steps under each caller and separate lists for each branch path. A schedule links to the entry it runs. The source position beside each node identifies the declaration or call.

`corvid dev <file> --out console.html` embeds the same document in the exported page. The Rust renderer `corvid_abi::dev_console::emit_dev_console_with_graph(contract, ai, graph)` takes the serializable compiler document and returns the self-contained HTML or a serialization error. Reading the graph requires no running application backend.

## Not in scope

- A run's actual path. `corvid trace lineage` draws that.
- Editing the graph. The code is the graph.
- Entry points of other files. The graph draws the entry points, routes and schedules of the file it is given, and follows their calls into every module they import; it does not draw an imported module's own entry points, and the never-reached list covers the given file's declarations.
