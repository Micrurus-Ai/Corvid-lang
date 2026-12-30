//! Slice `33J6-grammar-drift-gate` — the drift gate that keeps
//! `docs/reference/grammar.md` consistent with the parser.
//!
//! ## What this gate enforces
//!
//! `docs/reference/grammar.md` is a hand-written EBNF derived from the
//! parser. Hand-written derivations drift: a contributor changes the
//! parser, the docs stay frozen, and the published grammar quietly
//! misrepresents what the language accepts. This gate enforces two
//! structural invariants that a drift would violate:
//!
//! 1. **Every RHS reference resolves.** Every lowercase identifier on
//!    the RHS of an EBNF production must either be (a) declared as the
//!    LHS of some other production in the same file or (b) appear on
//!    the explicit terminal-token allow-list below. A reference that
//!    matches neither is a typo or a stale reference — the gate names
//!    it and points the contributor at the file to fix.
//!
//! 2. **Every production is reachable from `program`.** The grammar
//!    root is `program`. Any production whose name never transitively
//!    appears on a reachable RHS is either dead documentation (delete
//!    it) or a missing reference site (add it). The gate names which
//!    productions are orphaned so the contributor can decide.
//!
//! 3. **Parse-evidence correspondence (slice 44c).** Every production
//!    NOT marked `# PLANNED(<slice>)` on its LHS line must be mapped
//!    to a curated Corvid source snippet in `EVIDENCE` below, and that
//!    snippet must parse through the real `parse_file`. This is the
//!    check the original 33J6 gate deliberately skipped (and its doc
//!    header admitted skipping) — the 2026-07-09 language gap audit
//!    found seven-plus productions documented as shipped with no
//!    parser behind them, which is exactly the failure mode this
//!    closes. Adding a production without evidence, leaving a stale
//!    evidence key, or shipping evidence that fails to parse all
//!    fail CI. PLANNED productions are design documentation; when
//!    their slice ships, the marker comes off and this gate demands
//!    the snippet.
//!
//! ## What this gate deliberately does NOT enforce
//!
//! - **Production names matching `parse_<name>` fns in the parser.** The
//!   parser uses Pratt-style precedence climbing, so its expression
//!   fns are named after the operator level rather than the EBNF
//!   production (`parse_add` for `add_expr`, `parse_cmp` for
//!   `cmp_expr`). A naming-substring drift gate would be flaky against
//!   this convention. The evidence table below is the non-flaky
//!   replacement: it proves each production's syntax parses without
//!   constraining parser-fn naming.
//!
//! - **Which productions a snippet exercises.** Evidence snippets are
//!   curated by hand — the gate proves they parse, not that they
//!   touch the exact production they're keyed to. Mechanically
//!   verifying coverage would need parser instrumentation; curation
//!   plus parse-success is the honest achievable bar, and review
//!   catches a snippet keyed to the wrong production.
//!
//! - **Lexical keyword set matching `TokKind::keyword_from`.** The
//!   grammar.md "Lexical tokens" paragraph now documents the
//!   contextual-vs-reserved split prose-side (44c); asserting
//!   set-equality remains future work.
//!
//! ## Failure mode
//!
//! If a contributor adds a production reference without declaring it,
//! this gate fails with a message like:
//!
//! ```text
//! grammar.md references undeclared production `if_expr` on these
//! lines: 214, 219. Either declare `if_expr ::= ...` or fix the typo.
//! ```
//!
//! If a contributor adds a declaration but no use of it, the gate
//! fails with a message naming the orphan:
//!
//! ```text
//! grammar.md declares `unused_thing` but no other production
//! references it transitively from `program`. Add a reference or
//! remove the orphan.
//! ```

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;

/// Terminal tokens the grammar may reference without declaration.
/// These are lexer surfaces (uppercase tokens) or contextually-
/// parsed keywords that the grammar lists with PascalCase / lowercase
/// names but that don't have an EBNF production. The list is small,
/// stable, and curated — anything outside this set must be declared
/// as a production.
const TERMINAL_ALLOW_LIST: &[&str] = &[
    // Lexer-emitted tokens.
    "IDENT",
    "INT",
    "FLOAT",
    "STRING",
    "STRING_LITERAL",
    "NUMBER",
    "INDENT",
    "DEDENT",
    "NEWLINE",
    "EOF",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn grammar_md_path() -> PathBuf {
    repo_root().join("docs").join("reference").join("grammar.md")
}

/// Read grammar.md and return:
///   - the ordered set of EBNF code blocks (between fenced `\`\`\`ebnf`
///     blocks), each carrying its starting line number for diagnostics.
fn read_ebnf_blocks(src: &str) -> Vec<(usize, String)> {
    let mut blocks: Vec<(usize, String)> = Vec::new();
    let mut current: Option<(usize, Vec<String>)> = None;
    for (i, line) in src.lines().enumerate() {
        let lineno = i + 1; // 1-indexed for diagnostics
        let trimmed = line.trim_start();
        if trimmed == "```ebnf" {
            current = Some((lineno + 1, Vec::new()));
            continue;
        }
        if trimmed == "```" {
            if let Some((start, buf)) = current.take() {
                blocks.push((start, buf.join("\n")));
            }
            continue;
        }
        if let Some((_, buf)) = current.as_mut() {
            buf.push(line.to_string());
        }
    }
    blocks
}

/// Extract LHS declarations and RHS references from an EBNF block.
/// Returns a Vec of `(name, line_no, kind)` where kind is either
/// `Lhs` (declaration) or `Rhs` (reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SiteKind {
    Lhs,
    Rhs,
}

fn extract_sites(blocks: &[(usize, String)]) -> Vec<(String, usize, SiteKind)> {
    let mut sites: Vec<(String, usize, SiteKind)> = Vec::new();
    for (start, block) in blocks {
        for (offset, raw_line) in block.lines().enumerate() {
            let lineno = start + offset;
            // Strip the inline comment introducer `#` (EBNF comment).
            let line = match raw_line.find('#') {
                Some(idx) => &raw_line[..idx],
                None => raw_line,
            };
            // LHS detection: `name<spaces>::=` at the start of the
            // logical line. Continuation lines (with whitespace before
            // the identifier) are NOT declarations.
            if let Some(eq_pos) = line.find("::=") {
                let before = &line[..eq_pos];
                if let Some(name) = leading_ident(before) {
                    if line.starts_with(name) {
                        sites.push((name.to_string(), lineno, SiteKind::Lhs));
                    }
                }
                // The RHS portion of this line still contains references.
                for ident in extract_lowercase_idents(&line[eq_pos + 3..]) {
                    sites.push((ident, lineno, SiteKind::Rhs));
                }
            } else {
                // Continuation line — every lowercase identifier is a
                // reference.
                for ident in extract_lowercase_idents(line) {
                    sites.push((ident, lineno, SiteKind::Rhs));
                }
            }
        }
    }
    sites
}

/// Return the leading identifier of `s` (sequence of `[a-z_]+` at
/// the start, after stripping any leading whitespace).
fn leading_ident(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if !(bytes[0] == b'_' || bytes[0].is_ascii_lowercase()) {
        return None;
    }
    let mut end = 0;
    while end < bytes.len() {
        let b = bytes[end];
        if b == b'_' || b.is_ascii_lowercase() {
            end += 1;
        } else {
            break;
        }
    }
    if end == 0 {
        None
    } else {
        Some(&trimmed[..end])
    }
}

/// Extract every lowercase EBNF identifier from a line. Strips
/// single-quoted literals (`'foo'` — those are terminal keywords),
/// then collects every `[a-z_]+` token. Skips bare quotes.
fn extract_lowercase_idents(line: &str) -> Vec<String> {
    // Strip single-quoted literals.
    let mut cleaned = String::with_capacity(line.len());
    let mut in_quote = false;
    for ch in line.chars() {
        if ch == '\'' {
            in_quote = !in_quote;
            continue;
        }
        if in_quote {
            continue;
        }
        cleaned.push(ch);
    }

    // EBNF identifiers must START with a lowercase ASCII letter and
    // may CONTINUE with lowercase letters, underscores, or digits.
    // Starting on `_` would falsely match the `_` inside uppercase
    // terminal tokens like `STRING_LITERAL` (the `_` is a tokenizer
    // boundary, not an ident).
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        let is_start = ch.is_ascii_lowercase();
        let is_continue = ch.is_ascii_lowercase() || ch == '_' || ch.is_ascii_digit();
        if cur.is_empty() {
            if is_start {
                cur.push(ch);
            }
        } else if is_continue {
            cur.push(ch);
        } else {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Productions whose LHS line carries a `# PLANNED(<slice>)` marker.
/// These are designed-but-unimplemented; they're exempt from the
/// evidence requirement.
fn planned_productions(blocks: &[(usize, String)]) -> BTreeSet<String> {
    let mut planned = BTreeSet::new();
    for (_, block) in blocks {
        for raw_line in block.lines() {
            if !raw_line.contains("PLANNED(") {
                continue;
            }
            let code = match raw_line.find('#') {
                Some(idx) => &raw_line[..idx],
                None => raw_line,
            };
            if let Some(eq_pos) = code.find("::=") {
                if let Some(name) = leading_ident(&code[..eq_pos]) {
                    if code.starts_with(name) {
                        planned.insert(name.to_string());
                    }
                }
            }
        }
    }
    planned
}

/// Curated parse-evidence snippets. Each must parse through
/// `corvid_syntax::parse_file`. Keys are snippet names referenced by
/// the `EVIDENCE` table.
const SNIPPETS: &[(&str, &str)] = &[
    (
        "imports",
        r#"import "./util"
import "./util" requires @deterministic as u
import "https://example.org/util.cor" hash:sha256:"1111111111111111111111111111111111111111111111111111111111111111" as pinned
import "./std/io" use io_read_text, io_write_text as write
import python "mylib" as ml effects: network:
    fn lookup(key: String) -> List<String>
import model "models/sentiment.onnx" hash:sha256:"1111111111111111111111111111111111111111111111111111111111111111" as sentiment effects: local_inference
import model "models/detector.onnx" as detector effects: local_inference:
    output "onnx::Gemm_12" as boxes
"#,
    ),
    (
        "tensors",
        "agent score(features: Tensor<Float32, [batch, 8]>, scale: Tensor<Float32, []>, many: List<Tensor<Int64, [n]>>) -> Tensor<Float32, [1, 2]>:\n    return features\n",
    ),
    ("native_counter", include_str!("../../../examples/reading_counter/src/main.cor")),
    ("packing_callbacks", include_str!("../../../examples/packing_actions/src/events.cor")),
    ("note_callback", include_str!("../../../examples/compressed_note/src/events.cor")),
    ("native_ask", include_str!("../../../examples/book_suggestions/src/main.cor")),
    ("choice_declaration", "public choice Action:\n    Lookup(shelf: Int)\n    Stop\n"),
    (
        "record_types_and_stores",
        r#"type User:
    id: Int
    email: String

session cart:
    items: List<String>

memory prefs:
    theme: String
"#,
    ),
    (
        "duration_literals",
        r#"agent wait(attempts: Int) -> Duration:
    return attempts * 30 seconds + 1.5 minutes + 1 hour
"#,
    ),
    (
        "refinements",
        r#"type Search:
    limit: Int where between(1, 50)

type BoardError:
    | ColumnFull(limit: Int where between(1, 50), note: String where len_between(0, 80))

calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-")

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    code: String where valid_sku

type Ticket:
    subject: String where len_between(1, 80) and not_blank
    note: String where not_blank
    reason: String where not_blank and len_between(1, 200)

type Invoice:
    amount: Decimal where between(0.01, 100000)
    change: Decimal where between(-0.50, 0.50)
    offset: Int where between(-5, 5)
    price: Decimal where between(0.01, 100000) and at_most_places(2)
    weight: Decimal where at_most_places(3) and between(0, 500)
    count: Decimal where at_most_places(0)

type Basket:
    quantity: Int where between(1, 99) else "Order between 1 and 99"
    name: String where len_between(1, 80) and not_blank else "Give your name"
    total: Decimal where between(0.01, 100000) and at_most_places(2) else "Write an amount up to 100000, to the cent"
"#,
    ),
    (
        "json_keys",
        r#"@json(case: camel)
type Order:
    order_id: Int
    @json(key: "ID")
    legacy_id: String
"#,
    ),
    (
        "tables_and_databases",
        r#"database library:
    engine: sqlite
    location: env("LIBRARY_DATABASE")
    encryption: key(secret("LIBRARY_DATA_KEY"), previous: secret("LIBRARY_DATA_KEY_2025"))

table Shelf:
    key shelf: Int
    title: String renamed from name
    owner: String
    summary: String searched approximately renamed from blurb
    retired legacy, old_note
    unique owner, title

agent rename(shelf: Shelf) -> String:
    atomic:
        saved = Shelf.save(shelf)
    return "ok"
"#,
    ),
    (
        "weak_type_refs",
        r#"effect io_eff:
    reversible: true

type Node:
    label: String
    parent: Weak<Node, {tool_call}>
"#,
    ),
    (
        "tools_and_ownership",
        r#"effect fs_eff:
    reversible: false
    trust: human_required

tool wipe_dir(path: String @borrowed) -> Nothing dangerous uses fs_eff

tool read_config(path: String) -> String @owned uses fs_eff

@retired("call `read_config` instead, which owns the text it reads")
public tool load_config(path: String) -> String uses fs_eff

@retired("call `summarize` instead")
prompt describe(text: String) -> String:
    "Describe {text}"
"#,
    ),
    (
        "prompts",
        r#"effect llm_eff:
    cost: $0.01
    latency: medium
    confidence: 0.9

prompt summarize(text: String) -> String uses llm_eff:
    with temperature 0.2
    with top_p 0.95
    with max_tokens 256
    "Summarize in one sentence: {text}"

prompt roled(question: String) -> String uses llm_eff:
    system: "You are terse."
    assistant: "Understood."
    user: "{question}"

type AiMessage:
    role: String
    content: String

prompt chat(history: List<AiMessage>, question: String) -> String uses llm_eff:
    system: "You are a careful assistant."
    user: "{question}"
"#,
    ),
    (
        "effects_and_models",
        r#"effect pay_eff:
    cost: $50.00
    trust: supervisor_required
    reversible: false
    confidence: 0.9

model fast_model:
    provider: anthropic
    cost: $0.001
"#,
    ),
    (
        "agents_annotations_extern",
        r#"@replayable
@budget($0.50)
agent main(input: String) -> String:
    return input

@trust(autonomous)
agent stubborn(x: Int) -> Int:
    return x

pub extern "c" agent embed_entry(x: Int) -> Int:
    return x

public agent helper() -> Int:
    return 1
"#,
    ),
    (
        "extend_blocks",
        r#"type Customer:
    email: String

extend Customer:
    agent describe(self: Customer) -> String:
        return self.email
"#,
    ),
    (
        "connector_settings",
        r#"connector reports:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://example.org"
    auth: bearer(secret("REPORTS_TOKEN"))
    modes: [real]
    operation attach(file: Upload<Pdf>) -> String:
        POST "/files" multipart file
    operation deltas(input: String) -> Stream<String>:
        POST "/stream" body input
        streams: server_sent_events until "[DONE]"
    operation generate(input: String, request_id: String) -> String dangerous:
        POST "/reports" body input
        header "X-Request-Id": request_id
        on failure -> Failed
        timeout: 30s
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 60s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/reports/{id}"
            every: 2s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#,
    ),
    (
        "identity_settings",
        r#"identity users:
    encryption: key(secret("IDENTITY_DATA_KEY"), previous: secret("IDENTITY_DATA_KEY_2025"))
    provider github
    provider google:
        keep_token: scopes("openid", "https://www.googleapis.com/auth/calendar.readonly"), refreshed
    provider oidc "https://example.org/.well-known/openid-configuration" as workplace
    session:
        lifetime: 8h
        same_site: lax
        secure: true
    linking:
        email_match: never
    provisioning:
        first_login: invited
        tenant: from_invitation
        default_role: reader
    roles:
        reader: "status.read"
    delegation: up_to 8 hours
"#,
    ),
    (
        "traces_recording",
        r#"traces:
    location: env("TRACE_DIR")
    keep: 720 hours
    export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"), auth: header("x-honeycomb-team", secret("HONEYCOMB_API_KEY")))
"#,
    ),
    (
        "server_and_schedule",
        r#"type HealthStatus:
    healthy: Bool

traces: none

server api:
    runs kept: 168 hours
    retries answered for: 24 hours
    page language: "en"
    timeout: 30s
    route GET "/health" -> json HealthStatus:
        timeout: none
        return HealthStatus(true)
    @approval(role: "reviewer", risk: "status_update", data: "internal", expires_ms: 600000, max_cost_usd: $0, irreversible: false, reviewers: different)
    route POST "/review" body HealthStatus query HealthStatus -> json HealthStatus requires authenticated and role("reviewer") and permission("status.read"):
        return body
    route POST "/form" query HealthStatus form HealthStatus -> json HealthStatus:
        return body

    route GET "/badge" -> image png:
        return "".utf8()

    route GET "/chime" -> audio mp3:
        return "".utf8()
    @upload(max_mb: 2, retention_days: 1, mime: "text/csv", disk_over_mb: 1)
    route POST "/import" body Upload<Csv> -> json HealthStatus:
        return HealthStatus(true)
    live "/boards/{board: Int}/cards" -> HealthStatus requires permission("status.read"):
        return HealthStatus.all()
    route GET "/boards/{board}" -> json HealthStatus:
        return HealthStatus(true)
    route POST "/book" form HealthStatus -> html:
        if body.healthy:
            return "<h1>Booked</h1>"
        return status 422 "<h1>Choose at most four seats</h1>"
    route POST "/webhooks/stripe" body HealthStatus verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json HealthStatus:
        return body
    route POST "/webhooks/github" body Bytes verified github(secret: "GITHUB_WEBHOOK_SECRET", replays: accepted) -> json HealthStatus:
        return HealthStatus(true)

schedule "0 9 * * *" zone "UTC" -> daily_summary():
    missed: run once
    retries: 3
"#,
    ),
    (
        "test_surface",
        r#"eval checks:
    assert 1 == 1
    assert similar "hello world", "hello there world" min 0.5
    assert judged "a polite reply", "is polite and helpful" min 0.7
    assert_snapshot "golden"

test smoke:
    x = 1
    assert x == 1

test approved:
    approvals: approve all
    assert 1 == 1

test denied:
    approvals: deny all
    assert 1 == 1

test refused:
    approvals: deny all
    assert refund("o1") stops at IssueRefund

test editor_takes_credit:
    caller:
        id: "ana"
        display_name: "Ana"
        permissions: ["board.edit"]
        roles: ["editor"]
        tenant: "acme"
    approvals: approve all
    assert owner() == "Ana"

test visitor_must_sign_in:
    caller: signed_out
    assert refused owner() because signed_out

test replayed from_trace "traces/golden.trace":
    assert 1 == 1

fixture seed_count() -> Int:
    return 3

mock summarize(text: String) -> String:
    return "mocked summary"

mock ai.lookup(id: String) -> String:
    return "doc " + id
"#,
    ),
    (
        "statements",
        r#"public effect pay_eff:
    cost: $10.00
    trust: supervisor_required
    reversible: false

public model exported_model:
    capability: expert
    temperature: 0.1
    top_p: 0.9
    max_tokens: 512

tool refund(amount: Float) -> Nothing uses pay_eff

calc doubled(n: Int) -> Int:
    return n * 2

public calc tripled(n: Int) -> Int:
    return n * 3

type Wallet:
    balance: Float

type Status:
    | Pending
    | Approved(approver: String)
    | Denied(reason: String, code: Int)

agent sum_demo() -> Bool:
    a = Approved("alice")
    return a == Pending

type Claim:
    urgent: Bool
    amount: Float

agent match_demo(s: Status, c: Claim, o: Option<Int>) -> String:
    label = match s:
        Pending -> "waiting"
        v @ Approved(_) -> "approved"
        Denied(reason, code) if code > 3 -> reason
        Denied(reason, _) -> "minor: " + reason
    claim = match c:
        Claim { urgent: true, amount } -> amount.to_string()
        Claim { .. } -> "routine"
    n = match o:
        Some(x) -> x
        None -> 0
    bucket = match n:
        0 -> "zero"
        -1 -> "negative one"
        _ -> "other"
    return label + claim + bucket

agent map_demo() -> Int:
    m = {"a": 1, "b": 2}
    m["c"] = 3
    return m.length()

agent lambda_demo(xs: List<Int>) -> Int:
    doubled = xs.map(fn (x) -> x * 2)
    evens = xs.filter(fn (x) -> x % 2 == 0)
    total = xs.fold(0, fn (acc, x) -> acc + x)
    base = 10
    add_base = fn (n: Int) -> n + base
    scale: (Int) -> Int = fn (m) -> m * 2
    tripled = xs.map(x -> x * 3)
    summed = xs.fold(0, (acc, x) -> acc + x)
    constant = () -> 42
    annotated = (n: Int) -> n + base
    return total + add_base(doubled.length()) + scale(evens.length())

agent mutate(w: Wallet, xs: List<Int>) -> Float:
    w.balance = 250.0
    w.balance += 50.0
    xs[0] = 9
    xs[1] *= 2
    n = 5
    n += 37
    return w.balance

type CustomerId = String

type Claim2:
    urgent: Bool
    amount: Float

agent literal_demo(base: Claim2) -> Float:
    amount = 12.5
    c = Claim2 { urgent: true, amount }
    c2 = Claim2 { amount: 99.0, ..base }
    Claim2 { urgent, amount: final_amount, .. } = c2
    cid: CustomerId = "c-1"
    if urgent:
        return final_amount + c.amount
    return c2.amount

fn pure_add(a: Int, b: Int) -> Int:
    return a + b

public fn pure_clamp(x: Int, lo: Int, hi: Int) -> Int:
    if x < lo:
        return lo
    return x.min(hi)

@retry(max_attempts: 3, backoff: exponential 250)
@idempotency(key: order_id)
agent chained(order_id: String, n: Int) -> Int:
    if n > 8:
        return +9
    elif n > 5:
        return 6
    elif n > 2:
        return 3
    else:
        return -0

agent side_a(x: Int) -> Int:
    return x + 1

agent side_b(x: Int) -> Int:
    return x * 2

agent parallel_demo(x: Int) -> Int:
    parallel:
        a = side_a(x)
        b = side_b(x)
    return a + b

agent fan_out_demo(xs: List<Int>) -> List<Int>:
    doubled = parallel for x in xs, at most 4:
        side_b(x)
    return doubled

agent while_demo(limit: Int) -> Int:
    n = 0
    total = 0
    while n < limit:
        n += 1
        if n % 2 == 0:
            continue
        if n > 7:
            break
        total += n
    return total

agent flow(xs: List<Int>) -> Result<Int, String>:
    total: Int = 0
    for x in xs:
        if x > 3:
            break
        else:
            total = total + x
        continue
    approve Refund(50.0)
    approve Refund(50.0) by "finance"
    refund(50.0)
    return Ok(total)

agent counter(n: Int) -> Stream<Int>:
    yield n

agent idle() -> Int:
    pass
    return 0
"#,
    ),
    (
        "expressions",
        r#"type Wallet:
    balance: Float

agent calc(a: Int, b: Float, name: String) -> Bool:
    c = -a * 2 + 3 % 2 - 1
    d = (a < 3) and not (b >= 2.0) or (name == "x")
    e = [1, 2, 3]
    f = e[0]
    flag = true
    return d

agent postfixes(w: Wallet) -> Result<Float, String>:
    v = try compute() on error retry 3 times backoff exponential 250
    u = try compute() timeout 2000 on error retry 2 times backoff linear 10 else 0
    x = helper()?
    total = w.balance + x
    return Ok(total)

agent compute() -> Int:
    return 1

agent helper() -> Result<Float, String>:
    return Ok(2.5)
"#,
    ),
    (
        "shared_actions",
        r#"type MoveCard:
    card: Int
    position: Int

action move_card(move: MoveCard) -> Int requires permission("board.edit") and authenticated:
    return move.position

action ping() -> String requires anyone:
    assistants: confirm "Check that the board answers."
    runs at once: 1
    return "pong"


@budget($0.10)
@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe(column: Int) -> Int requires authenticated:
    approve Wipe(column)
    return column
"#,
    ),
];

/// production name -> snippet name that exercises it. Every declared,
/// non-PLANNED production MUST appear here exactly once; the gate
/// fails on missing or stale keys.
const EVIDENCE: &[(&str, &str)] = &[
    ("program", "imports"),
    ("decl", "imports"),
    ("visibility", "agents_annotations_extern"),
    ("import_decl", "imports"),
    ("import_constraint", "imports"),
    ("python_signature", "imports"),
    ("model_output", "imports"),
    ("import_target", "imports"),
    ("import_list", "imports"),
    ("import_item", "imports"),
    ("type_decl", "record_types_and_stores"),
    ("type_field", "record_types_and_stores"),
    ("refinement", "refinements"),
    ("field_rule", "refinements"),
    ("length", "refinements"),
    ("range", "refinements"),
    ("places", "refinements"),
    ("range_bound", "refinements"),
    ("duration_literal", "duration_literals"),
    ("duration_unit", "duration_literals"),
    ("json_case_attr", "json_keys"),
    ("json_key_attr", "json_keys"),
    ("choice_variant", "choice_declaration"),
    ("store_decl", "record_types_and_stores"),
    ("table_decl", "tables_and_databases"),
    ("table_field", "tables_and_databases"),
    ("table_retired", "tables_and_databases"),
    ("table_unique", "tables_and_databases"),
    ("atomic_stmt", "tables_and_databases"),
    ("database_decl", "tables_and_databases"),
    ("traces_decl", "server_and_schedule"),
    ("traces_item", "traces_recording"),
    ("database_setting", "tables_and_databases"),
    ("type_ref", "record_types_and_stores"),
    ("type_args", "record_types_and_stores"),
    ("type_arg", "weak_type_refs"),
    ("weak_effect_row", "weak_type_refs"),
    ("weak_effect", "weak_type_refs"),
    ("tool_decl", "tools_and_ownership"),
    ("retired_annotation", "tools_and_ownership"),
    ("params", "tools_and_ownership"),
    ("param", "tools_and_ownership"),
    ("ownership", "tools_and_ownership"),
    ("uses_clause", "tools_and_ownership"),
    ("effect_name", "tools_and_ownership"),
    ("prompt_decl", "prompts"),
    ("prompt_body", "prompts"),
    ("template_line", "prompts"),
    ("effect_decl", "effects_and_models"),
    ("dimension_assign", "effects_and_models"),
    ("dimension_value", "effects_and_models"),
    ("model_decl", "effects_and_models"),
    ("model_field", "effects_and_models"),
    ("component_decl", "native_counter"),
    ("component_button", "native_counter"),
    ("browser_callback_decl", "packing_callbacks"),
    ("callback_type", "note_callback"),
    ("browser_lifecycle_decl", "packing_callbacks"),
    ("bounded_ask", "native_ask"),
    ("agent_decl", "agents_annotations_extern"),
    ("action_decl", "shared_actions"),
    ("action_policy", "shared_actions"),
    ("assistants_line", "shared_actions"),
    ("action_header_line", "shared_actions"),
    ("annotation", "agents_annotations_extern"),
    ("annotation_args", "agents_annotations_extern"),
    ("extern_abi", "agents_annotations_extern"),
    ("block", "agents_annotations_extern"),
    ("arg_list", "statements"),
    ("extend_decl", "extend_blocks"),
    ("extend_method", "extend_blocks"),
    ("server_decl", "server_and_schedule"),
    ("route_decl", "server_and_schedule"),
    ("media_response", "server_and_schedule"),
    ("runs_kept", "server_and_schedule"),
    ("runs_at_once", "server_and_schedule"),
    ("retries_answered", "server_and_schedule"),
    ("page_language", "server_and_schedule"),
    ("request_timeout", "server_and_schedule"),
    ("route_query", "server_and_schedule"),
    ("live_decl", "server_and_schedule"),
    ("approval_arg", "server_and_schedule"),
    ("approval_annotation", "server_and_schedule"),
    ("upload_arg", "server_and_schedule"),
    ("upload_annotation", "server_and_schedule"),
    ("route_payload", "server_and_schedule"),
    ("route_policy", "server_and_schedule"),
    ("route_verified", "server_and_schedule"),
    ("verified_arg", "server_and_schedule"),
    ("route_path", "server_and_schedule"),
    ("path_placeholder", "server_and_schedule"),
    ("identity_decl", "identity_settings"),
    ("connector_decl", "connector_settings"),
    ("connector_item", "connector_settings"),
    ("connector_mode", "connector_settings"),
    ("redirect_policy", "connector_settings"),
    ("stream_format", "connector_settings"),
    ("connector_auth", "connector_settings"),
    ("secret_ref", "connector_settings"),
    ("operation_decl", "connector_settings"),
    ("operation_item", "connector_settings"),
    ("protocol_item", "connector_settings"),
    ("protocol_names", "connector_settings"),
    ("identity_item", "identity_settings"),
    ("identity_provider", "identity_settings"),
    ("provider_item", "identity_settings"),
    ("session_setting", "identity_settings"),
    ("linking_setting", "identity_settings"),
    ("provisioning_setting", "identity_settings"),
    ("tenant_assignment", "identity_settings"),
    ("route_requirement", "server_and_schedule"),
    ("schedule_decl", "server_and_schedule"),
    ("schedule_policy", "server_and_schedule"),
    ("eval_decl", "test_surface"),
    ("test_decl", "test_surface"),
    ("fixture_decl", "test_surface"),
    ("mock_decl", "test_surface"),
    ("eval_body", "test_surface"),
    ("check_header", "test_surface"),
    ("check_approvals", "test_surface"),
    ("test_caller", "test_surface"),
    ("caller_field", "test_surface"),
    ("assertion", "test_surface"),
    ("http_method", "server_and_schedule"),
    ("stmt", "statements"),
    ("return_stmt", "statements"),
    ("yield_stmt", "statements"),
    ("if_stmt", "statements"),
    ("for_stmt", "statements"),
    ("approve_stmt", "statements"),
    ("break_stmt", "statements"),
    ("continue_stmt", "statements"),
    ("pass_stmt", "statements"),
    ("assign_stmt", "statements"),
    ("place", "statements"),
    ("assign_op", "statements"),
    ("expr_stmt", "statements"),
    ("expr", "expressions"),
    ("or_expr", "expressions"),
    ("and_expr", "expressions"),
    ("not_expr", "expressions"),
    ("cmp_expr", "expressions"),
    ("cmp_op", "expressions"),
    ("add_expr", "expressions"),
    ("mul_expr", "expressions"),
    ("unary_expr", "expressions"),
    ("postfix_expr", "expressions"),
    ("postfix_op", "expressions"),
    ("primary_expr", "expressions"),
    ("literal", "expressions"),
    ("list_literal", "expressions"),
    ("map_literal", "statements"),
    ("field_list", "statements"),
    ("while_stmt", "statements"),
    ("type_alias_body", "statements"),
    ("struct_literal", "statements"),
    ("field_init", "statements"),
    ("destructure_stmt", "statements"),
    ("calc_decl", "statements"),
    ("deprecated_fn_decl", "statements"),
    ("parallel_stmt", "statements"),
    ("parallel_for", "statements"),
    ("role_clause", "prompts"),
    ("match_expr", "statements"),
    ("match_arm", "statements"),
    ("pattern", "statements"),
    ("literal_pattern", "statements"),
    ("field_pattern", "statements"),
    ("map_entry", "statements"),
    ("lambda_expr", "statements"),
    ("deprecated_lambda_expr", "statements"),
    ("lambda_param", "statements"),
    ("function_type", "statements"),
    ("retry_expr", "expressions"),
    ("tensor_type", "tensors"),
    ("tensor_dim", "tensors"),
];

#[test]
fn every_non_planned_production_has_parse_evidence() {
    let path = grammar_md_path();
    let src = fs::read_to_string(&path).expect("read grammar.md");
    let blocks = read_ebnf_blocks(&src);
    let sites = extract_sites(&blocks);
    let planned = planned_productions(&blocks);

    let declared: BTreeSet<String> = sites
        .iter()
        .filter(|(_, _, k)| *k == SiteKind::Lhs)
        .map(|(n, _, _)| n.clone())
        .collect();

    let snippet_map: BTreeMap<&str, &str> = SNIPPETS.iter().copied().collect();
    let evidence_map: BTreeMap<&str, &str> = EVIDENCE.iter().copied().collect();

    let mut problems: Vec<String> = Vec::new();

    // Every non-planned declared production needs an evidence entry.
    for name in &declared {
        if planned.contains(name) {
            if evidence_map.contains_key(name.as_str()) {
                problems.push(format!(
                    "`{name}` is marked PLANNED in grammar.md but has an \
                     EVIDENCE entry — if the feature shipped, remove the \
                     PLANNED marker; if not, remove the stale evidence."
                ));
            }
            continue;
        }
        if !evidence_map.contains_key(name.as_str()) {
            problems.push(format!(
                "`{name}` is declared in grammar.md without a PLANNED marker \
                 but has no EVIDENCE entry — add a parse-evidence snippet, \
                 or mark the production `# PLANNED(<slice>)` if it is not \
                 implemented."
            ));
        }
    }

    // No stale evidence keys for productions that no longer exist.
    for (name, snippet) in &evidence_map {
        if !declared.contains(*name) {
            problems.push(format!(
                "EVIDENCE maps `{name}` -> `{snippet}` but grammar.md no \
                 longer declares `{name}` — remove the stale entry."
            ));
        }
        if !snippet_map.contains_key(snippet) {
            problems.push(format!(
                "EVIDENCE maps `{name}` -> unknown snippet `{snippet}`."
            ));
        }
    }

    // Every referenced snippet must parse through the real parser.
    let referenced: BTreeSet<&str> = evidence_map.values().copied().collect();
    for name in referenced {
        let source = snippet_map
            .get(name)
            .unwrap_or_else(|| panic!("snippet `{name}` missing from SNIPPETS"));
        match corvid_syntax::lex(source) {
            Ok(tokens) => {
                let (_file, errors) = corvid_syntax::parse_file(&tokens);
                if !errors.is_empty() {
                    problems.push(format!(
                        "evidence snippet `{name}` fails to parse: {errors:?}\n--- source ---\n{source}"
                    ));
                }
            }
            Err(e) => problems.push(format!(
                "evidence snippet `{name}` fails to lex: {e:?}\n--- source ---\n{source}"
            )),
        }
    }

    assert!(
        problems.is_empty(),
        "grammar drift gate (slice 44c) — parse-evidence correspondence \
         failures:\n\n{}",
        problems.join("\n\n")
    );
}

#[test]
fn grammar_md_every_rhs_reference_resolves_to_a_declared_production() {
    let path = grammar_md_path();
    let src = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "grammar drift gate: cannot read `{}`: {e}. The drift gate \
             can't run without grammar.md.",
            path.display()
        )
    });
    let blocks = read_ebnf_blocks(&src);
    let sites = extract_sites(&blocks);

    let declared: BTreeSet<String> = sites
        .iter()
        .filter(|(_, _, k)| *k == SiteKind::Lhs)
        .map(|(n, _, _)| n.clone())
        .collect();

    let allow: BTreeSet<&'static str> = TERMINAL_ALLOW_LIST.iter().copied().collect();

    // (production -> sorted list of lines where it's referenced)
    let mut unresolved: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (name, line, kind) in &sites {
        if *kind != SiteKind::Rhs {
            continue;
        }
        if declared.contains(name) {
            continue;
        }
        if allow.contains(name.as_str()) {
            continue;
        }
        unresolved.entry(name.clone()).or_default().push(*line);
    }

    if !unresolved.is_empty() {
        let mut lines = Vec::new();
        lines.push(format!(
            "grammar drift gate (slice 33J6): {} undeclared RHS reference(s) in `docs/reference/grammar.md`:",
            unresolved.len()
        ));
        for (name, refs) in &unresolved {
            lines.push(format!(
                "  - `{name}` referenced on lines {refs:?}. Either declare `{name} ::= ...` in grammar.md, fix the typo, or add `{name}` to TERMINAL_ALLOW_LIST in this test if it's a new lexer-emitted token."
            ));
        }
        panic!("{}", lines.join("\n"));
    }
}

#[test]
fn grammar_md_every_declared_production_is_reachable_from_program() {
    let path = grammar_md_path();
    let src = fs::read_to_string(&path).expect("read grammar.md");
    let blocks = read_ebnf_blocks(&src);
    let sites = extract_sites(&blocks);

    let declared: BTreeSet<String> = sites
        .iter()
        .filter(|(_, _, k)| *k == SiteKind::Lhs)
        .map(|(n, _, _)| n.clone())
        .collect();

    // Build (lhs -> rhs references) map.
    // For each LHS site, gather every RHS site that occurs AFTER it
    // until the next LHS site (or EOF). Simpler: bucket RHS sites by
    // the nearest preceding LHS line.
    let mut lhs_lines: Vec<(String, usize)> = sites
        .iter()
        .filter(|(_, _, k)| *k == SiteKind::Lhs)
        .map(|(n, l, _)| (n.clone(), *l))
        .collect();
    lhs_lines.sort_by_key(|(_, l)| *l);

    let mut productions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (n, _) in &lhs_lines {
        productions.entry(n.clone()).or_default();
    }
    for (name, line, kind) in &sites {
        if *kind != SiteKind::Rhs {
            continue;
        }
        // Find the nearest preceding LHS site.
        let owner = lhs_lines
            .iter()
            .rev()
            .find(|(_, l)| *l <= *line)
            .map(|(n, _)| n.clone());
        if let Some(owner) = owner {
            // Only include references to OTHER declared productions
            // (self-recursion is allowed; we just shouldn't crash on
            // it). Terminals and unresolved references are flagged by
            // the previous test, so here we ignore unknowns.
            if declared.contains(name) {
                productions.entry(owner).or_default().insert(name.clone());
            }
        }
    }

    // Reachability from `program` via BFS.
    assert!(
        declared.contains("program"),
        "grammar.md must declare a `program` production as the grammar root"
    );
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    queue.push_back("program".to_string());
    reached.insert("program".to_string());
    while let Some(name) = queue.pop_front() {
        if let Some(refs) = productions.get(&name) {
            for r in refs {
                if reached.insert(r.clone()) {
                    queue.push_back(r.clone());
                }
            }
        }
    }

    let orphans: BTreeSet<&String> = declared.difference(&reached).collect();
    if !orphans.is_empty() {
        let names: Vec<&String> = orphans.into_iter().collect();
        panic!(
            "grammar drift gate (slice 33J6): {} declared production(s) are unreachable from `program`: {:?}. \
             Either reference them transitively from `program` (you probably forgot to mention the new production in an `alt` \
             alternative somewhere) or delete the orphan declaration.",
            names.len(),
            names
        );
    }
}

/// The words written in backticks in the paragraph of `text` that starts
/// with `opening`, up to the next blank line.
fn listed_words(text: &str, opening: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let start = text.find(opening).unwrap_or_else(|| panic!("no paragraph starts with `{opening}`"));
    let paragraph = text[start + opening.len()..].split("\n\n").next().unwrap_or_default();
    paragraph.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

/// The reserved words a reader is given, in the grammar reference and in
/// the book's syntax chapter, are the lexer's keywords: each one, once, in
/// the table's order. A keyword added to the lexer fails here until both
/// lists name it.
#[test]
fn the_reserved_words_a_reader_is_given_are_the_lexers_keywords() {
    let keywords: Vec<String> = corvid_syntax::TokKind::KEYWORDS.iter().map(|word| word.to_string()).collect();
    let grammar = fs::read_to_string(grammar_md_path()).expect("read grammar.md");
    assert_eq!(listed_words(&grammar, "Keywords (reserved):"), keywords, "docs/reference/grammar.md, `Keywords (reserved):`");
    let book = fs::read_to_string(repo_root().join("docs").join("book").join("04-syntax.md")).expect("read the book's syntax chapter");
    assert_eq!(listed_words(&book, "Reserved words:"), keywords, "docs/book/04-syntax.md, `Reserved words:`");
}
