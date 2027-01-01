# Grammar

## Status

This is the formal EBNF for Corvid v1.0, derived from the parser
implementation in `crates/corvid-syntax/src/parser/`. Two drift gates
in `crates/corvid-syntax/tests/grammar_drift.rs` keep it honest:

1. **Structural consistency** — every RHS reference resolves to a
   declared production or a listed terminal, and every production is
   reachable from `program`.
2. **Parse-evidence correspondence** — every production NOT marked
   `# PLANNED(<slice>)` must be mapped to a curated Corvid source
   snippet in the gate's evidence table, and that snippet must parse
   through the real parser. Adding a production without evidence (or
   with evidence that fails to parse) fails CI.

Productions marked `# PLANNED(<slice>)` are designed syntax that the
named ROADMAP slice implements — they are documentation of intent,
not descriptions of the shipped parser. When the slice ships, the
marker comes off and the evidence table gains a snippet.

The grammar is line-oriented: physical newlines are significant, with
continuation rules described in
[`docs/reference/lexer-rules.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/reference/lexer-rules.md).

## Notation

```text
A ::= B C       — sequence
A ::= B | C     — alternative
A*              — zero or more
A+              — one or more
A?              — optional
'literal'       — literal token
INDENT, DEDENT  — virtual indentation tokens
NEWLINE         — physical newline (after continuation rules apply)
```

## Top level

```ebnf
program           ::= (decl | NEWLINE)* EOF

# `visibility` applies to type / store / tool / prompt / agent /
# effect / model declarations (and annotation-prefixed agents).
# `public effect x:` / `public model m:` make the row
# importable via `use`; imported PUBLIC effects join the importing
# file's effect registry, so `uses <imported_effect>` composes
# exactly like a local declaration. Imports, extends, and the test
# surface cannot be `public`; import re-export is not scheduled.
decl              ::= visibility? (
                        type_decl
                      | store_decl
                      | table_decl
                      | database_decl
                      | traces_decl
                      | tool_decl
                      | prompt_decl
                      | agent_decl
                      | action_decl
                      | component_decl
                      | calc_decl
                      | deprecated_fn_decl
                      | effect_decl
                      | model_decl
                      | server_decl
                      )
                    | import_decl
                    | browser_callback_decl
                    | browser_lifecycle_decl
                    | identity_decl
                    | connector_decl
                    | schedule_decl
                    | eval_decl
                    | test_decl
                    | fixture_decl
                    | mock_decl
                    | extend_decl

visibility        ::= 'public' ('(' 'package' ')')?
```

## Imports

Local modules, package URIs (`corvid://name@version`), remote URLs
(hash-pinned), and external-ecosystem imports all use string targets;
the `use` list is braceless with optional per-item aliases. A Python import whose string starts with `./` or `../` names a file of the project, found from the folder of the importing file; any other string is an installed module. A Python import can end with an indented signature block: declare each Python function once, with its parameters and return type. A model import can end with an indented block of `output "<name in the file>" as <name>` lines, which name the model's outputs whose file names are not Corvid names, such as `onnx::Gemm_12`. A remote URL requires a SHA-256 pin with exactly 64 hexadecimal digits. Quote a digest that starts with a digit. Package imports use the digest in `Corvid.lock`.

```ebnf
import_decl       ::= 'import' import_target import_constraint* ('as' IDENT)? ('effects' ':' IDENT (',' IDENT)*)? ('use' import_list)? (':' NEWLINE INDENT (python_signature+ | model_output+) DEDENT | NEWLINE)

import_target     ::= STRING_LITERAL             # "./module", "corvid://pkg@1.0.0", "https://…"
                    | 'python' STRING_LITERAL    # external ecosystem: import python "mylib"
                    | 'model' STRING_LITERAL     # a model file run in-process: import model "models/sentiment.onnx"

import_constraint ::= 'requires' annotation+ | 'hash' ':' 'sha256' ':' (STRING_LITERAL | IDENT)

python_signature  ::= 'fn' IDENT params '->' type_ref NEWLINE

model_output      ::= 'output' STRING_LITERAL 'as' IDENT NEWLINE   # name a model file's output: output "onnx::Gemm_12" as boxes

import_list       ::= import_item (',' import_item)*

import_item       ::= IDENT ('as' IDENT)?
```

## Types and stores

```ebnf
type_decl         ::= json_case_attr? 'type' IDENT ':' INDENT type_field+ DEDENT
                    | 'choice' IDENT ':' INDENT choice_variant+ DEDENT
                    | 'type' IDENT '=' type_alias_body NEWLINE
choice_variant    ::= IDENT ('(' field_list ')')? NEWLINE

# A type declaration is a record (field lines) XOR a sum (variant
# lines) — mixing is a parse error. Unit variants (`| Pending`) are
# bare values; payload variants construct with `Approved("alice")`.
# Variant names are file-scope constructors (duplicates across types
# are duplicate-declaration errors).
type_field        ::= json_key_attr? IDENT ':' type_ref ('shown' 'as' STRING)? refinement? NEWLINE
                    | '|' IDENT ('(' field_list ')')? NEWLINE       # sum-type variant

# A field's key in the public JSON form (HTTP bodies, `to_json`,
# `from_json`, prompts, OpenAPI, generated clients), in a form and in a
# query string, when it differs from the field name. `@json(case:)`
# derives every key from the snake_case name (`created_at` is
# `createdAt`, `CreatedAt` or `created-at`); a field's own `@json(key:)`
# wins. Code always uses the field name. Two fields with one key, or an
# empty key, is a compile error. A variant's payload travels by position,
# so its fields take no `@json`.
json_case_attr    ::= '@' 'json' '(' 'case' ':' ('camel' | 'pascal' | 'kebab') ')' NEWLINE
json_key_attr     ::= '@' 'json' '(' 'key' ':' STRING_LITERAL ')' NEWLINE

field_list        ::= IDENT ':' type_ref refinement? (',' IDENT ':' type_ref refinement?)*

# A refinement bounds every value of the field, however it is built or
# decoded: `between` an `Int` or a `Decimal` field's value, `len_between` a `String`'s
# characters or a `List`'s items, both inclusive. It works the same on a record field
# and a variant's payload field: `ColumnFull(limit: Int where between(1, 50))`.
# A bound of `between` is a whole number or a decimal, read from its
# digits exactly: `amount: Decimal where between(0.01, 100000)`. A bound
# with a point goes on a `Decimal` only; an exponent is refused.
# `not_blank` is text with at least one character that is not white
# space: a length counts a space as a character, so three spaces pass
# `len_between(1, 80)`. It stands alone or is joined to a length with
# `and`, in either order: `len_between(1, 80) and not_blank`.
# `at_most_places(n)` is a `Decimal` with no more than `n` digits after
# the point, counted as written, so `1.500` has three; `n` is a whole
# number from 0 to 28. It stands alone or is joined to a range with
# `and`, in either order: `between(0.01, 100000) and at_most_places(2)`.
# Those are the two pairs of rules that can be joined today; any other
# is refused.
# A calc that takes the value and returns `Bool` refines a field too:
# `sku: String where valid_sku else "Use the format SKU-123456"`.
# `else` and a text may follow any rule, built-in or a calc, joined or
# not: `quantity: Int where between(1, 99) else "Order between 1 and 99"`.
# The text is what a person or a model is told when a value is refused,
# in place of the rule's own sentence; it does not change what the rule
# admits. An empty text, or one of only white space, is refused.
refinement        ::= 'where' field_rule ('else' STRING)?
field_rule        ::= range ('and' places)?
                    | places ('and' range)?
                    | length ('and' 'not_blank')?
                    | 'not_blank' ('and' length)?
                    | IDENT
range             ::= 'between' '(' range_bound ',' range_bound ')'
places            ::= 'at_most_places' '(' INT ')'
length            ::= 'len_between' '(' INT ',' INT ')'
range_bound       ::= '-'? (INT | FLOAT)

# Aliases are TRANSPARENT: `type CustomerId = String` makes
# `CustomerId` the same type as `String` everywhere (no newtype
# semantics). Alias cycles are a compile error; an alias is not a
# constructor.
type_alias_body   ::= type_ref

store_decl        ::= ('session' | 'memory') IDENT ':' INDENT type_field+ DEDENT

# A stored record type and the database that holds it.
# `table`, `database`, `key`, `engine`, `location`, `tls`, `connections`,
# `env`, `renamed`, `from`, `retired`, `unique`, `searched`,
# `approximately`, `numbered` and `grounded` are contextual: they
# stay ordinary identifiers elsewhere, and a field may be named `retired`
# or `unique`. `in` names the database a table lives in; without it, the
# table lives in its module's one `database` block. `grounded` declares
# the table holds retrieved knowledge, so a search of it returns
# grounded results; it comes before `in`.
table_decl        ::= 'table' IDENT 'grounded'? ('in' IDENT)? ':' INDENT (table_field | table_retired | table_unique)+ DEDENT
table_field       ::= 'key'? IDENT ':' type_ref ('shown' 'as' STRING)? 'numbered'? ('searched' 'approximately')? ('renamed' 'from' IDENT)? NEWLINE
table_retired     ::= 'retired' IDENT (',' IDENT)* NEWLINE
table_unique      ::= 'unique' IDENT (',' IDENT)* NEWLINE
# Lineage L3: a program with a `server` block declares whether its
# requests are recorded, once, at the top level, across every file it
# loads (a module it imports that declares one too is refused, E0723).
# `traces` is contextual.
# The block form records each request as its own run under `location:`,
# deleted after `keep:` (1 to 8784 hours; both required, no default).
# Lineage L4: `export: otlp(env("NAME"))` sends each finished run's
# redacted lineage to the OTLP/HTTP collector whose base address the
# variable holds; leaving it out exports nothing. The address always comes
# from the environment.
# Connector credentials: `, auth:` takes a connector's credential
# forms (`connector_auth`), each value a named secret read from the secret
# store at startup; leaving it out sends no credential.
traces_decl       ::= 'traces' ':' 'none' NEWLINE
                    | 'traces' ':' INDENT traces_item+ DEDENT
traces_item       ::= 'location' ':' (STRING | 'env' '(' STRING ')') NEWLINE
                    | 'keep' ':' INT IDENT NEWLINE
                    | 'export' ':' 'otlp' '(' 'env' '(' STRING ')' [',' 'auth' ':' connector_auth] ')' NEWLINE
database_decl     ::= 'database' IDENT ':' INDENT database_setting+ DEDENT
database_setting  ::= 'engine' ':' IDENT NEWLINE
                    | 'location' ':' (STRING | 'env' '(' STRING ')') NEWLINE
                    | 'tls' ':' IDENT NEWLINE                       # `required` or `disabled`; Postgres only
                    | 'connections' ':' INT NEWLINE                 # 1 to 1000; Postgres only
                    | 'encryption' ':' 'key' '(' 'secret' '(' STRING ')' [',' 'previous' ':' 'secret' '(' STRING ')'] ')' NEWLINE
# Encryption at rest (K2): the database's data key, read from the secret
# store by name. A `Secret` or `Option<Secret>` column is allowed only
# under it, and is stored sealed to its table, column and row.
# While rotating (K4), `previous:` names the key being replaced: rows
# sealed under it still open, and every write seals under the current key.
```

## Type references

```ebnf
# `(Int, Int) -> Int` is a function type — the type of
# lambdas and of function-typed locals. Parameters are checked
# contravariantly, the return type covariantly.
type_ref          ::= function_type
                    | tensor_type
                    | IDENT ('.' IDENT)? type_args?

# A shape list is admitted only as Tensor's second argument, so it is
# never read as a list value. `Tensor<Float32, []>` is a scalar.
tensor_type       ::= 'Tensor' '<' IDENT ',' '[' (tensor_dim (',' tensor_dim)*)? ']' '>'

tensor_dim        ::= INT_LITERAL | IDENT

function_type     ::= '(' (type_ref (',' type_ref)*)? ')' '->' type_ref

type_args         ::= '<' type_arg (',' type_arg)* '>'

type_arg          ::= type_ref
                    | weak_effect_row     # only inside Weak<T, {...}>

weak_effect_row   ::= '{' weak_effect (',' weak_effect)* '}'

weak_effect       ::= 'tool_call' | 'llm' | 'approve' | 'human'   # builtin effect classes only
```

## Tool declarations

Tools are signature-only: the implementation is provided by the host
through registered-tool dispatch (executing stdlib, Rust FFI cdylib,
or Python host tools) — there is no tool body form.

```ebnf
# Retired declarations: `@retired("why, and what to use instead")`
# keeps a declaration working and makes each call a warning (W0210). A
# tool or a prompt takes it alone; an agent or an action takes it among
# its annotations. `retired` stays an ordinary name elsewhere.
retired_annotation ::= '@' 'retired' '(' STRING ')' NEWLINE
tool_decl         ::= retired_annotation? 'tool' IDENT params '->' type_ref ownership? 'dangerous'? uses_clause? NEWLINE

params            ::= '(' (param (',' param)*)? ')'

param             ::= IDENT ':' type_ref refinement? ownership?

ownership         ::= '@owned' | '@borrowed'

uses_clause       ::= 'uses' effect_name (',' effect_name)*

effect_name       ::= IDENT
```

## Prompt declarations

The prompt body is a single template string; parameters interpolate
with `{param}` inside the string (any typed parameter renders as its
JSON form) — in the single template and in every role block. Any other
brace is text, except a brace whose contents are a near miss of a
parameter's name: name-shaped, and differing from it only in letter
case or by at most two edits (one for a name of three characters or
fewer). That is `E0262`, naming the parameter meant
(`corvid_ast::prompt_template::near_miss_placeholders`).

The JSON form is the public one, the form `T.to_json()` writes and HTTP
bodies carry: a `String` is quoted, an `Option` is its value or `null`,
a sum type is `{"tag": "variant", "type": …, "variant": …, "fields":
[...]}`, and a `Grounded<T>` argument shows its `T`. A structured reply
is described to the model in the same form, and read in it: an `Option`
field may be `null` or absent, and undeclared fields are ignored. A
`Stream<Partial<T>>` reply gives each field as `{"tag": "complete",
"value": …}` or `{"tag": "streaming"}`, with the value in the public form.
Any other `Stream<T>` reply, other than `Stream<String>`, lists its items
as `{"items": [T, ...]}`: the prompt yields each item, in order, held to
`T`, and an answer of another shape is refused
(`corvid_prompt_format::prompt_reply_schema`).
Each item is yielded when its text closes if the model streams and the
prompt needs nothing from the whole answer (no dispatch clause, repair,
strict citation, judge, calibration or grounding); otherwise when the
answer ends.

```ebnf
prompt_decl       ::= retired_annotation? 'prompt' IDENT params '->' type_ref uses_clause? ':' INDENT prompt_body DEDENT

# A prompt body is EITHER one or more role blocks OR a single
# template line — mixing them is a parse error (give the final
# message a role instead). Role-block prompts need at least one
# non-`system` message. The single-template form renders as one
# user-role message.
prompt_body       ::= role_clause+ | template_line

role_clause       ::= ('system' | 'user' | 'assistant') ':' STRING_LITERAL NEWLINE

template_line     ::= STRING_LITERAL NEWLINE
```

Prompt bodies also accept structured clauses (`requires:`, `route:`,
`progressive:`, `rollout`, `ensemble`, `adversarial:`, `calibrated`,
`cacheable`, stream settings) before the template — documented in
the prompt chapters and the effect spec; their EBNF lands with a
future grammar-expansion pass rather than being half-specified here.

The `with` modifier lines include the sampling overrides
`with temperature F` (0..=2) and `with top_p F` (0..=1),
beside `with max_tokens N`, plus `with repair N`: when a structured response fails typed decode, the
runtime re-asks with the schema-violation feedback appended, up to
N extra attempts, each fully traced (replay reproduces the
sequence) and cost-accounted (failed attempts still cost). `with provider_cache`
lets the provider keep the prompt's fixed text, its `system:`
messages or the template before its first placeholder, in its prompt cache; a
prompt with no such text, or one routed to a local model, is `E0248`. `with batch`
sends the prompt to the provider's batch API from a durable
job, which waits for the answer, one batch per model turn when the prompt calls
functions; a prompt that streams, makes several model calls per call (`progressive`, `ensemble`, `adversarial`), or is
routed to a local model is `E0260`. Precedence at dispatch is
prompt override > model declaration field > provider default; the
resolved values are recorded in the trace's `llm_call` event.

## Effect declarations

```ebnf
effect_decl       ::= 'effect' IDENT ':' INDENT dimension_assign+ DEDENT

dimension_assign  ::= IDENT ':' dimension_value NEWLINE

dimension_value   ::= 'true' | 'false'
                    | '$' NUMBER          # cost
                    | NUMBER              # confidence (0..1) or count
                    | IDENT               # named symbol like 'fast', 'grounded'
                    | STRING_LITERAL      # a name with dashes or dots, such as
                                          # a provider's model id
```

## Model declarations

```ebnf
model_decl        ::= 'model' IDENT ':' INDENT model_field+ DEDENT

model_field       ::= IDENT ':' dimension_value NEWLINE

# Sampling fields: `temperature:` (0..=2), `top_p:`
# (0..=1), and `max_tokens:` (positive integer) are range-checked
# at the declaration and become the model's dispatch defaults.
# `context_window: N` drives deterministic oldest-first
# history truncation at dispatch.
```

## Agent declarations

```ebnf
component_decl    ::= 'component' IDENT ':' INDENT 'state' IDENT (':' 'Int')? '=' INT NEWLINE 'text' '(' STRING ')' NEWLINE component_button+ DEDENT
component_button  ::= 'button' '(' STRING ')' 'on' 'click' ':' INDENT IDENT '+=' INT NEWLINE DEDENT

agent_decl        ::= annotation* extern_abi? 'agent' IDENT params '->' type_ref uses_clause? ':' INDENT block DEDENT

# An action: an operation people, assistants and the program share. Corvid code
# calls it as an agent. `requires` is mandatory: it says who may call it
# from outside, and `requires anyone` must stand alone. `action` is
# contextual: an ordinary name unless followed by a name and `(`. It takes
# an agent's annotations, and an `@approval(...)` in any position among
# them, required when the body can reach an `approve`.
action_decl       ::= (annotation NEWLINE | approval_annotation NEWLINE)* 'action' IDENT params '->' type_ref uses_clause? action_policy ':' INDENT action_header_line* block DEDENT
action_policy     ::= route_policy

# Only as an action's first line, so `assistants` is an ordinary name
# elsewhere. Without it no assistant is offered the action. `confirm`:
# each call waits for the person to confirm. `allow`: the assistant
# may run it without asking, in the person's own session or through a
# grant that names it with `allow`; an `approve` inside still applies.
assistants_line   ::= 'assistants' ':' ('confirm' | 'allow') STRING_LITERAL NEWLINE

# An action's first lines, in any order, each at most once.
# `runs at once:` on an action: at most that many of a
# durable action's runs are busy at once, within the server's own
# `runs at once:`; `corvid serve` refuses it on an action that does not
# run as a durable job. `runs`, `at` and `once` stay ordinary names elsewhere.
action_header_line ::= assistants_line | runs_at_once | request_timeout

# A calc: a function that only computes. The body is statically
# EFFECT-FREE: it may call other calcs and pure builtins, but no
# tools/prompts/agents/fixtures, no `approve`, no `ask`/`choose`, no
# `replay`, no `yield`. Always callable from `@deterministic` bodies.
# No effect row, annotations, or extern ABI — none of those apply to a
# pure function. `calc` is a keyword only here: a line that starts
# `calc IDENT (` after any visibility; elsewhere it is an ordinary name.
calc_decl         ::= 'calc' IDENT params '->' type_ref ':' INDENT block DEDENT

# Deprecated spellings, accepted with a warning until the next release.
# `fn` is the spelling before `calc` (W0211); `corvid fmt` rewrites it.
deprecated_fn_decl ::= 'fn' IDENT params '->' type_ref ':' INDENT block DEDENT

# Annotation arguments are dimensional constraint values, not general
# expressions: `@budget($0.50)`, `@trust(autonomous)`, `@max_steps(10)`.
# Two named-argument annotations exist: `@retry` and
# `@idempotency`. Their names may collide with reserved keywords
# (`retry`); the parser accepts the keyword token there. The checker
# validates max_attempts >= 1 and that `key` names a String/Int
# parameter of the annotated agent. Both are durable-job policies:
# the agent-side defaults for `corvid jobs` enqueue (flag values win).
annotation        ::= '@' IDENT ('(' annotation_args ')')?
                    | '@retry' '(' 'max_attempts' ':' INT
                      (',' 'backoff' ':' ('linear' | 'exponential') INT)? ')'
                    | '@idempotency' '(' 'key' ':' IDENT ')'

annotation_args   ::= dimension_value

extern_abi        ::= 'pub' 'extern' STRING_LITERAL    # e.g. pub extern "c"

block             ::= stmt+

arg_list          ::= expr (',' expr)*
```

## Extension blocks

```ebnf
extend_decl       ::= 'extend' IDENT ':' INDENT extend_method+ DEDENT

extend_method     ::= visibility? (agent_decl | prompt_decl | tool_decl)
```

## Server and schedule declarations

Routes carry an HTTP method, an optional typed query/body contract,
a `json Type` or `html` response, and a handler body block. HTML handlers return `String`, and can refuse a request with a status of their own and the page that says why: `return status 422 "<h1>Choose at most four seats</h1>"` (see `return_stmt`). A `json Result<T, E>` handler that returns `Err(...)` is answered `422`, or `409` when `E` is a `Conflict`, with the error as its body, as an action is. The handler reads both JSON and form payloads through `body`, and URL query fields through `query`.
A route can require a signed-in caller, a role, or a permission. Join requirements
with `and`, as in `requires authenticated and permission("status.read")`.
The `zone` clause
on schedules is mandatory.

```ebnf
server_decl       ::= 'server' IDENT ':' INDENT (route_decl | live_decl | runs_kept | runs_at_once | retries_answered | page_language | request_timeout)+ DEDENT

# Durable action runs: how long a finished durable run's result stays
# readable, at most once per server. A program with an action that can reach
# a `with batch` prompt must declare it to be served. `runs` and `kept` are
# contextual: ordinary names elsewhere.
# The duration is the language's duration literal, so a day (no fixed
# length) is refused (E0730).
runs_kept         ::= 'runs' 'kept' ':' INT duration_unit

# Durable run concurrency: how many durable runs may be busy at once,
# from 1 to 256 (E0731), at most once per server. Required beside
# `runs kept:` for a program with a durable action; there is no default.
# `at` and `once` are contextual, as `runs` and `kept` are.
runs_at_once      ::= 'runs' 'at' 'once' ':' INT

# Retried action calls: how long a call's answer is kept for a retry
# with the same `Idempotency-Key`, from 1 minute to 720 hours (E0733), at
# most once per server. Without it, a key on an action call is refused.
# `retries` and `answered` are contextual.
retries_answered  ::= 'retries' 'answered' 'for' ':' INT duration_unit

# The language the server's pages are written in, a BCP 47 tag read as a
# `Locale` is (E0743 for a tag that is not one), at most once per server.
# Each page the server sends whose `<html>` says no `lang` is given this
# one; a page that says its own keeps it. A server whose routes answer
# `html` and that says no language is warned about (W0702).
# `page` and `language` are contextual.
page_language     ::= 'page' 'language' ':' STRING

# How long a request may run, from once it is read until its answer
# starts: a whole number of seconds from 1 to 3600 (E0750), or `none` for
# no limit, at most once per server. A request past it is answered `504`.
# As a route's first line, or among an action's first lines, it replaces
# the server's for that one. An action with none of its own runs under
# the one every server declares (E0751 when they differ). A server that
# declares none is warned about (W0704), then refused in a later release;
# `corvid upgrade` writes `timeout: 30s`. `timeout` is contextual: a line
# such as `timeout: Int = 5` is an ordinary binding.
request_timeout   ::= 'timeout' ':' (INT 's' | 'none') NEWLINE

route_decl        ::= (upload_annotation NEWLINE (approval_annotation NEWLINE)?
                      | approval_annotation NEWLINE (upload_annotation NEWLINE)?)?
                      'route' http_method route_path
                      (route_query route_payload? | route_payload route_query?)? route_verified?
                      '->' ('json' type_ref | 'html' | media_response) uses_clause? route_policy? ':' INDENT request_timeout? block DEDENT

# Routes with media: the body returns `Bytes`, answered raw with the
# format's media type. The formats are those a model may declare.
# `audio` and `image` are contextual: ordinary names elsewhere.
media_response    ::= 'audio' ('mp3' | 'wav' | 'flac') | 'image' ('png' | 'jpeg' | 'webp')

# A `live` names one table query; a subscriber receives the rows it
# matches, then each committed change. `live` is contextual: an ordinary
# name everywhere but the start of a server-block declaration.
live_decl         ::= 'live' route_path '->' type_ref route_policy? ':' INDENT block DEDENT

# Inside either declaration's path string, {board} binds path.board as
# String and {board: Int} binds it as Int. An explicit String is also valid.
path_placeholder  ::= '{' IDENT (':' ('Int' | 'String'))? '}'

route_query       ::= 'query' type_ref
route_payload     ::= ('body' | 'form') type_ref
# `requires anyone` stands alone: an open caller policy is written, never
# an omission. A `live` must have a `route_policy`; a route may leave it out.
route_policy      ::= 'requires' 'anyone' | 'requires' route_requirement ('and' route_requirement)*
route_requirement ::= 'authenticated' | ('role' | 'permission') '(' STRING_LITERAL ')'
# Verified webhooks: a provider's signed call, checked over the raw
# body before it is decoded. The scheme is `stripe`, `standard_webhooks`,
# `slack`, `github` or `linear`. A scheme that signs a time takes `within`
# (30 seconds to 1 hour); one that signs none takes `replays: accepted`.
# `verified` is contextual, and a verified route takes no `route_policy`.
route_verified    ::= 'verified' IDENT '(' verified_arg (',' verified_arg)* ')'
verified_arg      ::= 'secret' ':' STRING_LITERAL | 'within' ':' INT IDENT | 'replays' ':' 'accepted'

upload_annotation ::= '@' 'upload' '(' (upload_arg (',' upload_arg)* ','?)? ')'
# `disk_over_mb` (U1): a route's file past N MB is held in a private
# temporary file instead of memory; it must be below `max_mb`, and a
# field's `@upload` refuses it.
upload_arg        ::= ('max_mb' | 'max_bytes' | 'retention_days' | 'disk_over_mb') ':' INT | 'mime' ':' STRING_LITERAL
approval_annotation ::= '@' 'approval' '(' approval_arg (',' approval_arg)* ','? ')'
# `reviewers` says whether one person may approve every step of a request
# that reaches more than one `approve`: `different` (each step by a
# person who approved no earlier one) or `may_repeat`. Optional; an entry
# point that can reach more than one `approve` without it is warned
# (`W0102`), and later refused. `different` and `may_repeat` are ordinary
# names elsewhere.
approval_arg      ::= ('role' | 'risk' | 'data') ':' STRING_LITERAL
                    | 'expires_ms' ':' INT | 'max_cost_usd' ':' '$' (FLOAT | INT)
                    | 'irreversible' ':' ('true' | 'false')
                    | 'reviewers' ':' ('different' | 'may_repeat')

http_method       ::= 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS'

# A route or live path is a string literal whose `{...}` parts are
# parameters, read as `path.board`: `{board}` is a String, and
# `{board: T}` a T, where T is Int, Float, Bool, Decimal, Duration,
# Instant, TimeZone, ZonedTime, Currency, Locale, Bytes or a type of
# plain variants (read by the variant's name). The router and the
# contract see the path as `{board}`; a segment that is not a T is
# refused with a 400 naming the parameter before the handler runs.
route_path        ::= '"' (PATH_TEXT | path_placeholder)* '"'
path_placeholder  ::= '{' IDENT (':' IDENT)? '}'

# Schedule policy: what happens to a missed run and a failed one is
# declared, each line once; a schedule without both is E0283. `missed`,
# `retries`, `skip`, `run`, `once`, `each`, `up` and `to` are contextual.
schedule_decl     ::= 'schedule' STRING_LITERAL 'zone' STRING_LITERAL
                      '->' IDENT '(' arg_list? ')' uses_clause? ':' NEWLINE
                      INDENT schedule_policy+ DEDENT
schedule_policy   ::= 'missed' ':' ('skip' | 'run' 'once' | 'run' 'each' ',' 'up' 'to' INT) NEWLINE
                    | 'retries' ':' INT NEWLINE
```

## Identity declarations

An identity block declares sign-in providers and can configure sessions,
account linking, provisioning and roles. Within a provisioning block,
`first_login` is required. Both `open` and `invited` require an explicit
tenant assignment. A role's quoted value lists its permissions separated by commas.
The parser recognizes `approval_required` for first login. The checker reports
it as a future feature. Use `open` or `invited` for a runnable application.

```ebnf
identity_decl     ::= 'identity' IDENT ':' INDENT identity_item+ DEDENT
identity_item     ::= 'provider' identity_provider NEWLINE
                    | 'provider' identity_provider ':' INDENT provider_item DEDENT   # user credentials C2
                    | 'session' ':' INDENT (session_setting NEWLINE)+ DEDENT
                    | 'linking' ':' INDENT (linking_setting NEWLINE)+ DEDENT
                    | 'provisioning' ':' INDENT (provisioning_setting NEWLINE)+ DEDENT
                    | 'roles' ':' INDENT (IDENT ':' STRING_LITERAL NEWLINE)+ DEDENT
                    | 'delegation' ':' 'up_to' INT duration_unit NEWLINE   # a grant's longest life, 1 minute to 720 hours
                    | 'encryption' ':' 'key' '(' 'secret' '(' STRING ')' [',' 'previous' ':' 'secret' '(' STRING ')'] ')' NEWLINE   # C3a: the key kept tokens are sealed under; required with `keep_token:`
identity_provider ::= 'google' | 'github' | 'microsoft' | 'apple' | 'discord' | 'slack'
                    | 'oidc' STRING_LITERAL 'as' IDENT
# Sign-in asks for these scopes and keeps the person's access token, for
# `by.token("<provider>")`. Without the item, sign-in keeps nothing.
provider_item     ::= 'keep_token' ':' 'scopes' '(' STRING_LITERAL (',' STRING_LITERAL)* ')' [',' 'refreshed'] NEWLINE   # C3b: renew the kept token when it expires
session_setting   ::= 'lifetime' ':' INT ('s' | 'm' | 'h' | 'd')
                    | 'same_site' ':' ('strict' | 'lax' | 'none')
                    | ('secure' | 'http_only' | 'rotate_on_privilege_change' | 'insecure_opt_out') ':' ('true' | 'false')
linking_setting   ::= 'email_match' ':' ('never' | 'verified_domain')
                    | 'verified_domains' ':' STRING_LITERAL
provisioning_setting ::= 'first_login' ':' ('open' | 'invited' | 'approval_required')
                    | 'tenant' ':' tenant_assignment
                    | 'default_role' ':' IDENT
tenant_assignment ::= 'fixed' '(' STRING_LITERAL ')' | 'from_invitation'
                    | 'from_claim' '(' STRING_LITERAL ')' 'allow' STRING_LITERAL
```

## Connector declarations

A connector groups HTTP operations under a base URL. Declare the modes
callers may use in `modes`. Credentials refer to named secrets. A request
can send one operation parameter as a JSON body or a form.

Every connector declares `timeout:` (1 to 3600 seconds, from connecting to
the last byte of the response) and `redirects:`; omitting either is a
compile error. `never` treats a 3xx as the answer, `same_host` follows only
to the same scheme, host and port, and `allowed_hosts` follows to any host
in `[http] allow`. Every policy stops after 10 hops, never sends the
credential to another origin, and refuses a 301, 302 or 303 that would turn
a request other than `GET` or `HEAD` into a `GET`. An operation may declare
its own `timeout:`, which replaces the connector's for that operation.

Every connector also declares `published: yes` or `published: no`, and
omitting it is a compile error. `published: yes` lists the connector (its
name, URL, operation paths and provider protocol) in the published
Application Contract at `/.well-known/corvid`, and the generated
TypeScript client gets its protocol types. `published: no` keeps it out of
both: the backend still runs, checks and traces it as before.

`query <param>` names a record parameter whose fields become the query
string, through the public JSON mapping: a scalar field is one
`name=value` pair, an `Option` field is left out when it is `None`, and a
`List` field repeats its name. A query field has the types a route's
`query` record has: a number, text, `Bool`, a decimal, time, zone,
currency, locale, `Bytes` (base64url) or a type of plain variants (sent
by the variant's name), or an `Option` or `List` of one. Each value is
written exactly as a route reads it in.
`header "Name": value` sends a `String` parameter or a fixed string. An
operation cannot set `Authorization`, `Proxy-Authorization`, `Cookie`,
`Host`, `Content-Type`, `Content-Length` or `Transfer-Encoding`, the
header its connector's `auth:` uses, or its protocol's idempotency
header, and sets each header at most once.

`auth: bearer(token)` on an operation makes the call with a credential the
program passes, such as the signed-in person's own token, in place of the
connector's `auth:`. `token` names one of the operation's parameters, which
must be a `Secret`: the only `Secret` an operation may take. Only `auth:`
sends it, never the path, query, body or a header. The trace records it as
`<redacted>`, replay matches the call without it, and a redirect to another
origin drops it. An operation with an `async:` protocol cannot take one,
because a protocol's arguments are kept so it can be polled later, and a
person's token is never stored. [User credentials](../proposals/user-credentials.md)

A connector declares exactly one of `base_url` (one API, each operation
a path) and `hosts: allowed_hosts` (each operation's request line names a
`String` URL parameter, as in `GET url`, and any host `[http] allow`
permits may be called; no `async:` protocol). `response: text` reads the
body as text into a `String`, for pages. `on failure -> Variant` turns
every failure without a mapped answer (a refused URL, a timeout, a
network error, an unmapped status, a body that does not match the
declared type) into that variant of the `Result`'s error type, which has
no fields or one `String` field for the reason; without it a failure
stops the program. It maps the failures of the request itself: building
it (a missing credential or argument), the client rate limit, the SSRF
block and allowlist, the timeout, a transport error, a refused redirect,
an unmapped status and decoding, and an open `circuit_breaker`, which
means the dependency is known to be down. A connector's breaker counts
each failure, an `on failure` value included, and a success resets it.
`on failure` does not map what governs the call around the request,
which still stops the program: a denied approval, an exceeded budget,
and a replay that diverges from its trace. An operation with an `async:` protocol cannot declare it,
because a protocol fails through its deadline target and circuit breaker.

`body file` sends a `Bytes` or `Upload` parameter as the body itself (an
upload with its own content type, `Bytes` as `application/octet-stream`);
any other `body` is sent as JSON and must have a JSON form. `form` sends a
record of text fields. `multipart receipt` sends a record as
`multipart/form-data`: a text part per scalar field, a part per `List`
item, nothing for an absent `Option`, and a file part per `Upload` or
`Bytes` field. A file is recorded by its name, type, size and SHA-256,
never its content, and replay matches it by that digest.

An operation returning `Stream<T>` declares how its events arrive:
`streams: server_sent_events` (each event's `data:` lines are one JSON
value) or `streams: json_lines` (one value per line). Each event decodes
into `T` as it arrives, and the declared `timeout` bounds opening the
response and then the wait for each event. `until "[DONE]"` names the
event data that ends a server-sent stream cleanly, for providers that
close with a sentinel that is not JSON. A failure ends the stream with an
error, unless the operation returns `Stream<Result<T, E>>` and declares
`on failure -> Variant`: then each event arrives as `Ok(T)`, and an
outage (a failure to open, the per-event timeout, a broken connection, an
event that is not JSON or does not decode, an open circuit breaker)
arrives as one final `Err(Variant(reason))`, after which the stream
ends, so a `for` loop over it never raises for an outage. A replay that
diverges and a budget stop are still raised. The final `Err` is recorded
with the delivered events and replays with them. A streamed operation
declares no `response: text` or `async:`. Its mock is the `List<T>` of
its events. A stream the
program stops reading closes the upstream connection, and the trace
records the events delivered, marked `cancelled`.

`HEAD` and `OPTIONS` are connector methods; a route never declares them,
because `corvid serve` answers `HEAD` from the route's `GET` and
`OPTIONS` from its routes and CORS policy. An operation returning
`Response<Body>` also gets the status and response headers; a `HEAD`
operation returns `Response<Nothing>`. See [`Response`](functions.md#response).

```ebnf
connector_decl    ::= 'connector' IDENT ':' INDENT connector_item+ DEDENT
connector_item    ::= 'base_url' ':' STRING_LITERAL NEWLINE
                    | 'hosts' ':' 'allowed_hosts' NEWLINE
                    | 'auth' ':' connector_auth NEWLINE
                    | 'timeout' ':' INT 's' NEWLINE
                    | 'redirects' ':' redirect_policy NEWLINE
                    | 'published' ':' ('yes' | 'no') NEWLINE
                    | ('retry' | 'circuit_breaker') ':' INT NEWLINE
                    | 'rate_limit' ':' INT 'per' INT 's'? NEWLINE
                    | 'modes' ':' '[' (connector_mode (',' connector_mode)* ','?)? ']' NEWLINE
                    | operation_decl
connector_mode    ::= 'mock' | 'replay' | 'real'
redirect_policy   ::= 'never' | 'same_host' | 'allowed_hosts'
stream_format     ::= 'server_sent_events' | 'json_lines'
connector_auth    ::= 'bearer' '(' secret_ref ')'
                    | 'header' '(' STRING_LITERAL ',' secret_ref ')'
                    | 'basic' '(' secret_ref ',' secret_ref ')'
secret_ref        ::= 'secret' '(' STRING_LITERAL ')'
operation_decl    ::= 'operation' IDENT params '->' type_ref 'dangerous'? uses_clause? ':'
                      INDENT http_method (STRING_LITERAL | IDENT) ('query' IDENT)? (('body' | 'form' | 'multipart') IDENT)? NEWLINE
                      operation_item* DEDENT
operation_item    ::= 'on' 'status' INT '->' IDENT NEWLINE | 'mock' ':' expr NEWLINE
                    | 'timeout' ':' INT 's' NEWLINE
                    | 'header' STRING_LITERAL ':' (IDENT | STRING_LITERAL) NEWLINE
                    | 'response' ':' 'text' NEWLINE
                    | 'streams' ':' stream_format ('until' STRING_LITERAL)? NEWLINE
                    | 'on' 'failure' '->' IDENT NEWLINE
                    | 'auth' ':' 'bearer' '(' IDENT ')' NEWLINE
                    | 'async' ':' INDENT protocol_item+ DEDENT
protocol_item     ::= ('statuses' | 'terminal') ':' protocol_names NEWLINE
                    | ('initial' | 'deadline_target') ':' IDENT NEWLINE
                    | 'deadline' ':' INT 's'? NEWLINE
                    | 'idempotency' ':' 'intent' 'via' 'header' STRING_LITERAL NEWLINE
                    | ('poll' | 'cancel') http_method STRING_LITERAL NEWLINE
                    | 'every' ':' ('adaptive' | INT 's'?) NEWLINE
                    | 'on_protocol_change' ':' ('refuse' | 'resume') NEWLINE
                    | 'state' IDENT ':' INDENT ('on' IDENT '->' IDENT NEWLINE)+ DEDENT
protocol_names    ::= '[' (IDENT (',' IDENT)* ','?)? ']'
```

An `async` block requires statuses, initial and terminal states, a deadline
and its target, an idempotency header, a polling request and interval, and
an explicit policy for protocol changes. A cancel request is optional.

## Test surface

Fixtures and mocks are typed: both take a parameter list and a
return type; mocks name the tool/prompt they replace and may carry
an effect row. A mock names its target the way a call does: `mock lookup(...)`
for a name of the file or one imported with `use`, `mock ai.lookup(...)` for a
member of a module imported whole as `ai`. Tests may bind a recorded trace
with `from_trace`. Tests and mocks run on the interpreter, through
`corvid test`; a built program carries neither.

```ebnf
eval_decl         ::= 'eval' IDENT ':' INDENT eval_body DEDENT

test_decl         ::= 'test' IDENT ('from_trace' STRING_LITERAL)? ':' INDENT eval_body DEDENT

fixture_decl      ::= 'fixture' IDENT params '->' type_ref ':' INDENT block DEDENT

mock_decl         ::= 'mock' (IDENT '.')? IDENT params '->' type_ref uses_clause? ':' INDENT block DEDENT

eval_body         ::= check_header* (assertion | stmt)+

# The lines that head the body, each at most once, in either order,
# before any setup line or assertion.
check_header      ::= check_approvals | test_caller

# What the test or eval answers when its body reaches an `approve`.
# A check never asks a person: one that reaches an `approve` with no
# such line fails and says to write one. `approvals` is an ordinary
# name anywhere else.
check_approvals   ::= 'approvals' ':' ('approve' | 'deny') 'all' NEWLINE

# Who calls the actions a test calls directly: nobody signed in, or one
# person. A person needs `id`, `display_name` and `permissions`;
# `roles` and `tenant` are optional; a field is written once. A test
# with this line calls an action without its `Caller` arguments, and
# each such call is decided by the action's `requires` first. Tests
# only: in an `eval` the line is an error. `caller`, `signed_out` and
# the field names are ordinary names anywhere else.
test_caller       ::= 'caller' ':' 'signed_out' NEWLINE
                    | 'caller' ':' NEWLINE INDENT caller_field+ DEDENT

caller_field      ::= ('id' | 'display_name' | 'tenant') ':' STRING_LITERAL NEWLINE
                    | ('permissions' | 'roles') ':' '[' (STRING_LITERAL (',' STRING_LITERAL)* ','?)? ']' NEWLINE

# `assert similar` (deterministic word-set similarity, no LLM
# cost) and `assert judged` (LLM-judge score through the normal
# traced + cost-accounted LLM path); both
# take a `min` threshold in 0..=1.
# `assert <call> stops at <Label>`: the call asked for the approval
# `<Label>`, was told no, and stopped there.
# `assert refused <call> because <reason>`: the test's caller was
# refused the call, a direct call to an action, for that reason, before
# the action did anything. `refused` is read so only when a name follows.
assertion         ::= 'assert' expr NEWLINE
                    | 'assert' expr 'stops' 'at' IDENT NEWLINE
                    | 'assert' 'refused' expr 'because' ('signed_out' | 'forbidden') NEWLINE
                    | 'assert' 'similar' expr ',' expr 'min' FLOAT NEWLINE
                    | 'assert' 'judged' expr ',' STRING_LITERAL 'min' FLOAT NEWLINE
                    | 'assert_snapshot' STRING_LITERAL NEWLINE
```

## Statements

```ebnf
stmt              ::= return_stmt
                    | yield_stmt
                    | if_stmt
                    | for_stmt
                    | while_stmt
                    | destructure_stmt
                    | parallel_stmt
                    | atomic_stmt
                    | approve_stmt
                    | break_stmt | continue_stmt | pass_stmt
                    | assign_stmt
                    | expr_stmt

# `return status 422 <page>`: a route that answers `html` refuses the
# request with that status, 400 through 499, and the page that says why
# (E0740 outside that range, E0741 outside such a route, E0742 for a page
# that is not a `String`, E0064 for a missing page, E0744 for a `std:ui`
# `redirect_page` call, which moves the browser on). `status` is
# contextual: read so only straight after `return` and before a whole
# number, so `return status` and `return status(x)` keep their meaning.
return_stmt       ::= 'return' ('status' INT expr | expr)? NEWLINE

yield_stmt        ::= 'yield' expr NEWLINE

# `elif` desugars in the parser to `else:` holding a nested `if`,
# so downstream stages see plain if/else trees.
if_stmt           ::= 'if' expr ':' INDENT block DEDENT
                      ('elif' expr ':' INDENT block DEDENT)*
                      ('else' ':' INDENT block DEDENT)?

for_stmt          ::= 'for' IDENT 'in' expr ':' INDENT block DEDENT

# The condition re-evaluates before every iteration and must be
# Bool. `break`/`continue` outside any loop is a COMPILE error.
# `@budget` cost analysis treats a non-zero-cost while body as
# unbounded (no static iteration count).
while_stmt        ::= 'while' expr ':' INDENT block DEDENT

# `by` names the role that decides this step on a server, in place of
# the entry point's `@approval` role; it must be declared and grant
# `approvals.decide`. `by` is an ordinary name elsewhere.
approve_stmt      ::= 'approve' IDENT ('.' IDENT)? '(' arg_list? ')' ('by' STRING_LITERAL)? NEWLINE

break_stmt        ::= 'break' NEWLINE
continue_stmt     ::= 'continue' NEWLINE
pass_stmt         ::= 'pass' NEWLINE

# Bindings are bare (`x = expr`, type inferred) or annotated
# (`x: Int = expr` — the same `name: Type` shape fields and params
# use; the checker verifies initializer agreement). There is
# deliberately NO `let` keyword: one binding form, coherent with the
# Python-flavored surface.
#
# A name lives for the whole body, so `x = expr` on a name already bound
# binds it again. Outside every block it may take another type, and so may
# a name first bound inside a block, in that block's straight-line code.
# Inside an `if`, an `else` or a loop body, a name bound
# before the block keeps the type it holds
# (E0271): when the block is skipped, left part way or run again, the
# name still holds its earlier value. A read after a loop whose `break` or
# `continue` left a name first bound in its body with another type is
# refused (E0273). A name is read only where every path
# to the read gave it a value (E0275): one bound in only one side of an
# `if` or in a loop body that may run zero times is
# refused after it; a side that ends with `return`, `break` or `continue`
# does not count. So a name both sides of an `if ... else` bind is read
# after it. The names a `match` pattern binds are not names of the body:
# see `match_expr`.
#
# Place assignment writes through a path rooted at a local:
# `w.balance = v`, `xs[i] = v`, nested `acct.wallet.scores[0] = v`,
# and compound `+= -= *= /= %=`. Reference semantics: structs and
# lists are shared heap cells, so mutation through one binding is
# visible through every alias. The compound operator is NOT
# desugared — the place (including index expressions) evaluates
# exactly once.
assign_stmt       ::= IDENT (':' type_ref)? '=' expr NEWLINE
                    | place assign_op expr NEWLINE

place             ::= IDENT (('.' IDENT) | ('[' expr ']'))+
                    | IDENT                                  # compound only

assign_op         ::= '=' | '+=' | '-=' | '*=' | '/=' | '%='

expr_stmt         ::= expr NEWLINE
```

## Expressions

Pratt-style precedence climbing, lowest-to-highest:

```ebnf
# A value chosen by a condition: `"finished" if done else "to read"`.
# Only the chosen side is evaluated. The condition is a `Bool` and both
# sides have one type. `else` is required, and its side may itself be
# chosen by a condition, which chains without brackets. It is read as a
# `match` on the condition with a `true` arm and a `false` arm.
expr              ::= or_expr ('if' or_expr 'else' expr)?

or_expr           ::= and_expr ('or' and_expr)*
and_expr          ::= not_expr ('and' not_expr)*
not_expr          ::= 'not' not_expr | cmp_expr
cmp_expr          ::= add_expr (cmp_op add_expr)?         # no chaining
cmp_op            ::= '==' | '!=' | '<' | '<=' | '>' | '>='
add_expr          ::= mul_expr (('+' | '-') mul_expr)*
mul_expr          ::= unary_expr (('*' | '/' | '%') unary_expr)*
# Unary `+` is numeric identity — type-checked like `-` (Int/Float
# only), then elided at IR lowering.
unary_expr        ::= ('-' | '+')* postfix_expr
postfix_expr      ::= primary_expr postfix_op*
postfix_op        ::= '(' arg_list? ')'                    # call
                    | '.' IDENT                            # field/method
                    | '[' expr ']'                         # index
                    | '?'                                  # try-propagate

primary_expr      ::= literal
                    | IDENT
                    | '(' expr ')'
                    | list_literal
                    | map_literal
                    | struct_literal
                    | match_expr
                    | parallel_for
                    | lambda_expr
                    | deprecated_lambda_expr
                    | bounded_ask
                    | retry_expr

bounded_ask       ::= 'ask' IDENT '(' expr ')' NEWLINE INDENT 'allow' IDENT 'once' NEWLINE 'within' INT 'seconds' NEWLINE DEDENT

literal           ::= INT | FLOAT | STRING | 'true' | 'false' | 'Nothing' | duration_literal

# A duration: an exact length of time, `30 seconds`, `1.5 hours`,
# `attempts * 30 seconds`. The count is read from its digits exactly and
# must be a whole number of nanoseconds. The unit words are contextual,
# singular or plural. `days`, `weeks`, `months` and `years` parse, and
# are a compile error that says why: a day in a time zone is 23, 24 or
# 25 hours, so write `24 hours` for an exact length or move a
# `ZonedTime` with `add_days`, `add_months` or `add_years`.
duration_literal  ::= (INT | FLOAT) duration_unit
duration_unit     ::= 'nanosecond' 's'? | 'microsecond' 's'? | 'millisecond' 's'? | 'second' 's'?
                    | 'minute' 's'? | 'hour' 's'? | 'day' 's'? | 'week' 's'? | 'month' 's'? | 'year' 's'?

list_literal      ::= '[' (expr (',' expr)*)? ']'

# Duplicate keys in a literal: the LAST occurrence wins (Python).
# Trailing comma allowed. `{}` is the empty map.
map_literal       ::= '{' (map_entry (',' map_entry)* ','?)? '}'
map_entry         ::= expr ':' expr

# Named-field construction: every declared field must be provided
# (in any order) unless a `..base` spread fills the rest. The
# spread must be LAST and must be the same struct type. A field
# without a value is shorthand for `field: field`. A bare `..`
# (no expression) is only valid when the whole literal is
# reinterpreted as a DESTRUCTURING pattern in statement position.
struct_literal    ::= IDENT '{' field_init (',' field_init)*
                      (',' ('..' expr | '..'))? '}'
field_init        ::= IDENT (':' expr)?

# Statement-position destructuring (irrefutable): shorthand fields
# bind the field name, `field: name` renames, `..` ignores the
# rest. Refutable shapes (literals, nested patterns) belong in
# `match`.
destructure_stmt  ::= struct_literal '=' expr NEWLINE

# `parallel:` — two or more named arms run
# CONCURRENTLY and join when all complete; arm names bind after
# the block. Each arm's RHS must be a call (wrap richer logic in
# an agent). Effects compose with the parallel operator (cost Sum,
# latency Max, trust Max, confidence Min); arm trace buffers flush
# in ARM ORDER at the join, so replay is deterministic and the
# error rule is arm-ordered. `parallel` is contextual, not
# reserved.
parallel_stmt     ::= 'parallel' ':' INDENT (IDENT '=' expr NEWLINE)+ DEDENT

# `parallel for` — the body, one expression, for every item of a
# `List`, at most the limit at a time; the value is a `List` of the
# results in the input's order. The limit is required, an `Int` from 1
# to 256. The body is one expression so that items running at once share
# no local they could assign; an item's steps go in an agent, as a
# `parallel:` arm's do. The first failure in input order is the
# fan-out's, and no item starts after it. Under `@budget` its worst case
# is its most items times one item's. `parallel`, `at` and `most` are
# contextual, not reserved.
parallel_for      ::= 'parallel' 'for' IDENT 'in' expr ',' 'at' 'most' expr ':'
                      INDENT expr NEWLINE DEDENT

# `atomic:` — the block's table writes commit together when it
# reaches its end, or are all undone when it is left through an error.
# The checker refuses anything the database cannot undo inside it, any
# `return`, `break` or `continue` that would leave it, nesting, and
# tables in more than one database. `atomic` is contextual, not reserved.
atomic_stmt       ::= 'atomic' ':' NEWLINE INDENT stmt+ DEDENT

# `match` is exhaustiveness-checked: sum scrutinees must cover every
# variant irrefutably (or carry a catch-all), Option needs Some+None,
# Result needs Ok+Err, Bool needs true+false, and every other type
# needs a catch-all. Guarded arms never count toward coverage. A bare
# IDENT pattern is a unit-variant test when the name resolves to a
# variant (or None), otherwise it BINDS the scrutinee. `x @ pattern`
# binds and narrows.
#
# A name a pattern binds belongs to its arm: the arm's guard and result
# read it, and it ends with the arm. Two arms may bind one name, each its
# own, of its own type (`Ok(v) -> v + 1` beside `Err(v) -> v.length()`).
# A read of it after the `match` or in another arm is refused (E0346):
# the value wanted after a `match` is the `match`'s own, `n = match r:`
# with each arm ending in what it gives. A pattern may not bind a name
# that already has a value where the `match` is written: a name of the
# body, a parameter, a loop variable, a lambda's parameter, a name an
# enclosing arm's pattern binds, or the same name twice in one pattern
# (E0347). This is unlike `if`, whose branches bind names of the body.
# A destructuring statement (`destructure_stmt`) binds names of the body
# too, as `name = ...` does.
match_expr        ::= 'match' expr ':' INDENT match_arm+ DEDENT
match_arm         ::= pattern ('if' expr)? '->' expr NEWLINE

pattern           ::= literal_pattern
                    | '_'                                    # wildcard
                    | IDENT                                  # binding or unit variant
                    | IDENT '@' pattern                      # bind + narrow
                    | IDENT '(' pattern (',' pattern)* ')'   # variant / Some / Ok / Err
                    | IDENT '.' IDENT                        # unit variant through a module: lib.Red
                    | IDENT '.' IDENT '(' pattern (',' pattern)* ')'   # lib.Shade(n)
                    | IDENT '{' field_pattern (',' field_pattern)* (',' '..')? '}'

literal_pattern   ::= literal | '-' INT | '-' FLOAT

field_pattern     ::= IDENT (':' pattern)?      # bare field name binds it

# A lambda is an EXPRESSION-BODIED anonymous function value.
# Captured outer locals are snapshotted BY VALUE when the lambda
# expression evaluates (heap cells share — the capture copies
# handles, not cells). Unannotated parameter types come from the
# expected function type at the use site (e.g. `map`'s parameter);
# annotations win when both exist. Lambda parameters shadow outer
# locals inside the body.
#
# A lambda starts an expression. Three places already put `->` after an
# expression, and there the existing meaning wins: in a match arm's
# guard and in a prompt route's guard the arrow ends the guard (`Low if
# ready -> 1`, `urgent -> fast_model`), and after `try ... else` a name
# and an arrow bind the failure. A lambda as a
# match arm's result or as the `else` value must be parenthesised
# (`Low -> (x -> x + 1)`); inside any brackets a lambda is free.
lambda_expr       ::= IDENT '->' expr
                    | '(' (lambda_param (',' lambda_param)*)? ')' '->' expr

lambda_param      ::= IDENT (':' type_ref)?

# Deprecated spelling, accepted with a warning until the next release
# (W0212); `corvid fmt` rewrites it.
deprecated_lambda_expr ::= 'fn' '(' (lambda_param (',' lambda_param)*)? ')' '->' expr

# `try` retries and catches outages only: a tool, model, database or
# provider that failed or answered unusably, and an expired `timeout`.
# A bug or a decision (a denied approval, a budget) is raised past it.
# At least one clause is present. `else` gives the value when the last
# attempt failed with an outage; it has the expression's type.
# `else failure -> expr` binds the caught outage, a built-in `Failure`
# (`kind: FailureKind`, `call: String`, `message: String`), in that
# fallback alone. `FailureKind`'s cases `Tool`, `Model`, `Database`,
# `Timeout` and `Unusable` are `match` patterns; a program's own variant
# of the same name keeps its meaning.
retry_expr        ::= 'try' expr ('timeout' INT)?
                      ('on' 'error' 'retry' INT 'times'
                       'backoff' ('linear' | 'exponential') INT)?   # base delay in ms; backoff is mandatory
                      ('else' (IDENT '->')? expr)?
```

## Lexical tokens

Keywords (reserved): `agent`, `tool`, `prompt`, `eval`, `test`,
`fixture`, `mock`, `server`, `schedule`, `zone`, `type`, `session`,
`identity`, `connector`, `memory`, `import`, `as`, `pub`, `extern`,
`extend`, `public`, `package`, `try`, `on`, `error`, `retry`, `times`,
`backoff`, `linear`, `exponential`, `approve`, `dangerous`, `effect`,
`uses`, `assert`, `assert_snapshot`, `model`, `requires`, `route`,
`progressive`, `below`, `rollout`, `ensemble`, `vote`, `adversarial`,
`propose`, `challenge`, `adjudicate`, `if`, `else`, `elif`, `for`,
`while`, `in`, `return`, `yield`, `break`, `continue`, `pass`,
`replay`, `match`, `fn`, `when`, `true`, `false`, `nothing`, `and`,
`or`, `not`.

A reserved word cannot be a name. Written where a name goes (a field, a
parameter, a local), it is one error that names the word and offers
another name, such as `tool_name` for `tool`. A test holds this list to
the lexer's keyword table.

Contextual words (parsed positionally, NOT reserved — they are valid
identifiers elsewhere): `use` (import lists), `Nothing` (the unit
literal/type), `system`/`user`/`assistant` (planned role clauses),
`python` (import source). There is no `let` keyword: bindings are
bare or annotated assignments. You can use `let` as an identifier.

Identifiers: `[A-Za-z_][A-Za-z0-9_]*` excluding keywords.

Decimal digits alone produce an `Int`. A fractional part or an exponent
produces a `Float`, as in `4.5`, `3e-4`, and `1.25E+2`. A fractional
part requires digits after the decimal point. An exponent takes an optional
sign and at least one decimal digit. Float literals must fit in a finite
64-bit floating-point value.

String literals: `"..."` (on one line) or `"""..."""` (over several). In
both, `\n`, `\t`, `\r`, `\"`, `\\` and `\0` are read as the character they
name, and `\u{a0}` as the character with that Unicode number, one to six
hexadecimal digits.

## Authoritative source

The parser at `crates/corvid-syntax/src/parser/` is the source of
truth. This grammar was extracted from it; if a future parser change
diverges, the drift gates fail and one of the two must change. The
per-production parse-evidence snippets live in
[`crates/corvid-syntax/tests/grammar_drift.rs`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/crates/corvid-syntax/tests/grammar_drift.rs).

### Component drag handlers

After the integer state declaration and interpolated text, a component can declare one drag surface followed by one handler.

```text
canvas(width, height)
on drag(parameter: Stroke):
    line(parameter.start, parameter.end)
    state_name += expression
```

For a resizable region use `panel(state_name, minimum, maximum, children)`, where children has type `List<ui.View>`. Sizes and bounds are integer literals from 1 to 8192. Panel bounds must contain the initial width. The optional line statement is available on a canvas. End the handler with an assignment using `=` or `+=`. The expression accepts integer literals, the state name, point coordinates, parentheses, and the arithmetic operators `+`, `-`, and `*`.

The types in `std:ui` are `Point(x: Int, y: Int)` and `Stroke(start: Point, end: Point)`. The compiler renders surfaces with `ui.drag_canvas(label, initial, width, height, handler, draw)` and `ui.drag_panel(label, initial, minimum, maximum, handler, content)`. Both return a `View`. Use `ui.assistant_drag(component, name, description)` to expose the mounted component's action. See [Drawing and resizing with a Stroke](../book/19-browser-views.md#drawing-and-resizing-with-a-stroke).

### Browser callbacks and lifecycle

```ebnf
browser_callback_decl  ::= 'browser' 'callback' IDENT '(' IDENT ':' callback_type ')' '->' callback_type ':' INDENT block DEDENT
callback_type          ::= 'Int' | 'String'
browser_lifecycle_decl ::= 'browser' 'lifecycle' IDENT '(' ')' '->' 'Nothing' uses_clause? ':' INDENT block DEDENT
```

Two top-level declarations in `src/events.cor` create typed component bindings.

The parameter and result of a browser callback must have the same type. A string callback has a pure function body. Import its name into the view and call `name()` to obtain a `ui.TextCallback` for `ui.module_field`. [Typed module fields](../book/19-browser-views.md#read-a-compressed-note-with-a-typed-javascript-package)

```text
browser callback name(parameter: Int) -> Int:
    function_body

browser lifecycle name() -> Nothing:
    lifecycle_body
```

An integer callback has a pure function body and returns the next state. A lifecycle body runs synchronously and may call declared tools. Reaching the end of a lifecycle body completes the hook. In a rendering module, import the declaration and call `name()` to obtain its binding. Use the integer binding with `ui.callback_button` and the lifecycle bindings with `ui.owned_element`. [Typed callbacks and resource ownership](../book/19-browser-views.md#pass-a-browser-callback-and-release-a-resource)

### Browser state bindings

```corvid interp
import "std:ui" as ui

public type Dimensions:
    width: Int where between(1, 800)
    height: Int where between(1, 600)

calc size_editor(size: Dimensions) -> ui.View:
    browser state selected = size
    controls = ui.row([ui.local_slider("Width", bind selected.width), ui.local_slider("Height", bind selected.height)])
    return ui.local_selection(selected, controls, ui.record_text("{width} x {height}"))
```

Inside a function, write `browser state name = expression`. The initializer is evaluated once. Its record type supplies the field names and bounds. A field can be a `String` (optionally refined with `len_between`), a `Bool`, a named choice whose variants have no payload, or an `Int` with inclusive ordered bounds in the browser safe integer range (-9007199254740991 through 9007199254740991). Any of these can be an `Option` of it, with the same rule, which holds the value when there is one: its control may be left empty, which is `None`. A field can also contain another nonempty record of supported fields. Recursive record types are unsupported. Pass the resulting `ui.RecordState` to an editor. A list of these records can initialize a keyed row layout as described below. The compatibility spelling `local type T` and its generated `T_state` helper are still supported. See [browser-local record views](function-usage.md#browser-local-record-views-in-stdui).

### Browser field bindings

`bind state.field` and nested paths such as `bind settings.profile.name` check each field against the declared record type. The path must end at an editable leaf. The expression produces the dot-separated path as a string for view construction. Direct bindings passed to standard checkbox, slider, swatch and segmented-choice controls are also checked for compatible field types. Ordinary string arguments and text preview templates resolve at mount time. A bind expression selects a field name and does not read its current browser value.

### Keyed rows in view layouts

Inside an indented child list, `for item in records by item.id:` builds one editable row per record in the input list, in source order. The key must be a unique nonempty string field. The loop variable is in scope inside the block, including in `bind item.field` expressions. A row accepts the same editable record fields as a browser record editor. Moving a row preserves its browser-local edits and input focus. Declare `browser state members = workspace.agents` to initialize a typed list of editable records. A typed list expression can also appear directly after `in`. The list is initialized when the page renders.

### Live rows in view layouts

Inside an indented child list, write `for row in ui.live(server.subscription, arguments...):`.
The subscription belongs to a server declared in the module. Its path
parameters determine the number, order and types of the arguments. The table
supplies the complete key. In the child template, `ui.value(bind row.field)`
projects a checked field into text. Nested field paths traverse records.
The subscription belongs to the mounted list and is released on disconnect.
[Browser guide](../book/19-browser-views.md#display-a-live-board-in-corvid)

### Conditions in view layouts

Use `if state.field:` to show child views when a boolean field is true. The compiler checks the field type, including nested paths such as `settings.tools.web_search`.

Inside an indented child list, `if state.field == Variant:` takes one or more indented view expressions. The field can be a nested path rooted in a named browser state. The right-hand name must belong to that field?s payload-free choice type. The browser shows the group while the choice matches and retains its controls and values when hidden. The condition controls visibility only. All fields are still validated on assistant submission. This form supports equality with one named choice variant.

### Indented child blocks

At a line boundary, a function name followed by a colon takes an indented block of one or more child expressions. Corvid evaluates the children in source order and passes them as a single list argument. Each child occupies its own logical line. A child can itself be a block call. The ordinary function signature determines the element and result types.

```corvid-fragment
controls = ui.grid:
    ui.field("Agent name", bind settings.name)
    ui.checkbox("Enabled", bind settings.enabled)
```

This is equivalent to `ui.grid([ui.field("Agent name", bind settings.name), ui.checkbox("Enabled", bind settings.enabled)])`. The same syntax works with a developer-defined function, in an assignment, after `return` or `yield`, and as a standalone expression statement. Use an ordinary call for an empty or dynamically assembled list.
