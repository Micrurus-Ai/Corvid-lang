# Extending your agent: skills, MCP, connectors

One verb — `corvid add` — three capability kinds. Everything lands as
visible source and declarative config, inside the moat: effects,
approval, tracing, replay, and budgets apply to added capabilities
exactly as they do to code you wrote yourself.

## Skills — effect-audited packages

A skill is a directory of Corvid source plus a `skill.toml` declaring
its **capability label**: which stdlib capability groups it uses
(`io`, `http`, `db`, `llm`, ...), its maximum trust tier and
per-effect cost, which data classes it touches, its declared reach
(hosts, paths), and the config it needs (env secrets).

```sh
corvid add skill ./summarize-repo
corvid add skill github:acme/skills/summarize-repo@v1.2
corvid add skill git:https://example.com/skills.git#main//summarize
```

To install a subdirectory from a local Git repository on Unix, use a file URL such as `git:file:///tmp/skill%20repo#main//skills/greeter`. Here `%20` encodes a space in the repository path, `main` selects the branch and `skills/greeter` selects the directory containing `skill.toml`.

The label is **computed from the source, never self-reported** —
capability groups by scanning for stdlib tool usage (a tool's group is
the std module that declares it: `std:crypto`'s `random_token` is
`crypto`, `std:uuid`'s `uuid_v7` is `uuid`), trust/cost/data
from the skill's own `effect` declarations. What you consent to at
add time is what the code actually does:

```text
skill: summarize-repo v1.2.0
  Summarizes repository activity.

capability label (verified against the source):
  uses:       http, llm
  max trust:  supervisor_required
  max cost:   $0.2500 per call
  data:       external
  reach:      hosts api.github.com (enforced at runtime by [http] allow)
  requires:   env GITHUB_TOKEN
```

Enforcement is double: a **dishonest label refuses to install**, and
every `corvid check` / `corvid run` re-verifies each vendored skill —
so a skill edited past what you consented to fails the very next
check, naming the exceeded dimension.

The skill vendors into `src/skills/<name>/` as visible, git-diffable
source with a `skill.lock` pin (source + consented content hash +
signer). Write skill imports for the installed layout: from
`src/skills/<name>/`, the vendored stdlib is `../../std/<module>`.

### Signing (registry-free)

```sh
corvid skill sign ./summarize-repo --key signing.hex   # publisher
corvid add skill ... --publisher-key their-key.hex     # consumer
```

The signature covers the skill's content manifest (per-file sha256),
so one verification proves publisher identity AND content integrity —
tampered content refuses at add time. Unsigned skills install behind
a loud UNSIGNED banner; there is no registry to trust, only keys you
chose to accept.

### Updating

```sh
corvid skill update summarize-repo
```

Re-fetches the pinned source, hash-diffs, and — only when upstream
actually changed — shows the NEW label for fresh consent before
replacing the vendored copy and re-pinning. Name-swapped updates
refuse.

## MCP — typed modules in one command

```sh
corvid add mcp github --cmd npx --cmd my-github-mcp
corvid add mcp search --url https://mcp.example.com --trusted
```

Pass each command argument with its own `--cmd`. On Windows, quote a script path containing spaces in the shell, for example `--cmd python --cmd 'C:\My Tools\server.py'`. Corvid saves the full path as one argument for subsequent calls and regeneration.

Discovery runs first (`tools/list`); the config entry only lands for
a server that was actually reached. The generated
`src/mcp/<name>.cor` has one **typed public agent per tool**, with
parameters from the server's own JSON schemas. Each tool's arguments
are a record, written as JSON with `to_json()`, so escaping is the
compiler's, never string concatenation, and the module runs the same on
the interpreter and built with `corvid build`:

```corvid
# GENERATED — regenerate with `corvid mcp regen github`.
import "std:mcp" use mcp_call

type SearchIssuesArguments:
    limit: Int
    @json(key: "per-page")
    per_page: Int
    query: String

public agent search_issues(limit: Int, per_page: Int, query: String) -> Result<String, String>:
    return mcp_call("github", "search-issues", SearchIssuesArguments(limit, per_page, query).to_json())
```

A key that is not a plain Corvid name, such as `per-page`, is kept with `@json(key:)`, so the server receives the key it declared. Two tools whose names read alike once written as Corvid names, such as `list-items` and `list_items`, get wrappers of their own: `list_items` and `list_items_2`.

Run `corvid check src/mcp/github.cor` from the project root to check the generated module against the bundled standard library.

A tool can declare a field named `args`. Pass it as an ordinary typed parameter. The wrapper sends the value under the original JSON field name. If multiple fields map to the same Corvid parameter name, later parameters receive numbered suffixes. For example, `item-id` and `item_id` become `item_id` and `item_id__2`. The tool receives both original JSON keys.

Servers are **untrusted by default** — every call through the
generated wrappers stays approval-gated until you add
`trust = "autonomous"` after review. Schemas outside the typed v1
mapping (string/integer/number/boolean) fall back to a single
`args_json: String` parameter with the reason stated in the generated
comment. When the server changes, `corvid mcp regen <name>` refreshes
the module.

## Connectors — scaffolds from the shipped manifests

```sh
corvid add connector gmail
```

Generates `src/connectors/gmail.cor` **from the connector's
manifest**: each scope becomes an effect with honest dimensions
(approval-required scopes render `trust: human_required` +
`reversible: false`), each declared operation becomes a tool bound to
the matching effect — quarantined writes are `dangerous`, so call
sites need a compile-checked `approve`. The header carries the setup
checklist: mock mode works immediately; real mode is
`corvid connectors oauth <provider>` plus `CORVID_PROVIDER_LIVE=1`.
Tool bodies live host-side (the host routes the declared names to
`corvid_connector_runtime`).

## Related references

- [`std.secrets`](../reference/stdlib/secrets.md) — skills commonly
  declare their env needs; `secret_read` is the replay-safe way to
  read them.
- [Connectors guide](./connectors.md) — modes, OAuth, webhook
  verification, the adversarial corpus.
- `docs/reference/stdlib/mcp.md` — the governed `mcp_call` the
  generated wrappers delegate to.
