# Approve

## What approve is

`approve` is a compile-time token. The compiler refuses to emit a
binary unless every reachable call site of a protected tool is
preceded by an `approve` of the matching shape. A tool is protected
in either of two ways:

1. **Declared**: the `dangerous` marker on the tool declaration.
2. **Derived**: the tool's effect row composes `trust:
   supervisor_required` or `trust: human_required`. High-trust
   semantics imply the approve requirement — an author who declares
   supervisor-required trust but forgets the `dangerous` marker still
   gets compile-time protection, and the diagnostic names the effect
   and tier that created the obligation.

`autonomous` (and the confidence-gated
`autonomous_if_confident(...)`, which typechecks as autonomous and
escalates at runtime) derives no requirement. The `trust:` dimension
additionally feeds `@trust(...)` constraints and runtime approval
routing.

When you run a program, with `corvid run` or as a built program, the prompt
shows the active action's `@approval` risk, including when a helper asks
for approval. Outside that policy it says `risk: not declared`. The
prompt never infers a risk from the label or the size of an argument.

## The shape

```corvid-fragment
approve <PascalCaseAction>(<args matching the call>)
```

By convention the action name matches the tool name in PascalCase, but
the compiler's rule is purely structural: the arguments to `approve`
must match the arguments to the protected call.

## Example

```corvid-fragment
agent main() -> String:
    approve Refund(50.0, "cust_123")
    return refund(50.0, "cust_123")
```

If you remove the `approve` line, the compiler fails:

```text
[E0101] error: dangerous tool `refund` called without a prior `approve`
    │ Help: add `approve Refund(arg1, arg2)` on the line before this call

1 error found.
```

The derived form fails the same way, naming the declaration that
created the obligation:

```text
error: tool `submit_payment` composes `trust: human_required` (from
effect `payment_write`) and was called without a prior `approve` —
high-trust tools require approval exactly like `dangerous` ones
    │ Help: add `approve SubmitPayment(arg1)` on the line before this
    │ call, or lower `trust:` on effect `payment_write` if
    │ `human_required` overstates the tool's real authority requirement
```

## Lexical scope

`approve` is lexically scoped. An `approve` inside an `if` branch
authorizes only the calls in that branch. An `approve` inside a loop
authorizes only the calls in that iteration of the loop body.

```corvid-fragment
agent main() -> String:
    if needs_refund:
        approve Refund(50.0, "cust_123")
        return refund(50.0, "cust_123")     # ok
    return refund(50.0, "cust_123")          # error: no approve in scope
```

## Why lexical, not body-wide

A body-wide approve would mean "any call to this tool anywhere in the
agent body is fine," which defeats the purpose. The lexical rule means
your audit log shows exactly which control-flow path produced each
authorized call.

There is one body-wide token concept used internally
(`approval.token_lexical_only`) that lets the typechecker discriminate
between "you forgot the approve" (no approve seen anywhere in this
body) and "you put the approve in the wrong scope" (approve seen
elsewhere but not in scope here). The two diagnostics fire with
different `guarantee_id`s so you can tell at a glance which mistake
you made.

## Injection defense: untrusted content can't reach dangerous calls

Approve gates *whether* a consequential action runs. Taint gates
*what data* can parameterize one. An effect declared `data:
untrusted` marks its results as attacker-influenceable — retrieved
documents, inbound user messages, untrusted MCP output:

```corvid
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content
```

A value from such a source has type `Tainted<String>`, and taint is
CONTAGIOUS: concatenating it keeps the taint, and — the rule that
models prompt injection — a prompt that reads tainted content
produces tainted output (the LLM read attacker-controlled text, so
its answer is attacker-influenced). `Tainted<T>` is never assignable
to `T`, and passing it to an approval-requiring call (a `dangerous`
tool, or one whose trust tier is `supervisor_required` /
`human_required`) is a **compile error**:

```corvid-error E0115
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect llm_call:
    cost: $0.01

prompt extract_recipient(page: String) -> String uses llm_call:
    "Who should be paid, according to {page}?"

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent assistant(url: String) -> String:
    page = fetch_page(url)
    recipient = extract_recipient(page)   # tainted: the model read the page
    approve Pay(recipient, 100.0)
    return pay(recipient, 100.0)          # error: untrusted content
                                          # cannot parameterize pay
```

The only way through is the explicit `trusted(expr)` boundary — one
greppable, reviewable place where a human asserts the value has been
constrained (a `with judged` guard scored it, a refinement forced
its shape, an allowlist checked it):

```corvid-fragment
    recipient = trusted(validate(extract_recipient(page)))
    approve Pay(recipient, 100.0)
    return pay(recipient, 100.0)
```

So prompt injection — OWASP's #1 LLM risk — is caught by the
compiler, not left to runtime hope. Taint is compile-time only:
at runtime a `Tainted<String>` is just a `String`.

### Working with untrusted values

Untrusted text is still text. A built-in method on a tainted value
runs on the value, and its result is tainted; a tainted argument
taints the result too. An untrusted `Bool` decides an ordinary branch
with no ceremony:

```corvid
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

agent label(url: String) -> String:
    page = fetch_page(url)
    title = page.trim().to_upper()      # Tainted<String>
    if title.length() > 2000:           # an untrusted Bool picks a branch
        return "long"
    return "short"
```

What untrusted content may not do is decide **whether** a dangerous
call runs. Every argument below is trusted, yet whoever writes the page
chooses whether the payment happens, so the compiler refuses it:

```corvid-error E0119
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent assistant(url: String) -> String:
    page = fetch_page(url)
    if page.contains("urgent"):
        approve Pay("boss", 5000.0)
        return pay("boss", 5000.0)      # error: untrusted content decides
    return "done"                       # whether `pay` runs
```

The same holds after a branch that leaves early (`if
page.contains("wait"): return ...` guards everything below it), and
for an agent called from such a branch that can reach a dangerous
call. The way through is the same one boundary, on the condition:
`if trusted(page.contains("urgent")):`.

A `for` over an untrusted list follows the same rule: each item is
untrusted, and the body may not hold a dangerous call, because the
list decides how many times it runs.

A field of an untrusted record and an item read by index
(`pages[0]`, `scores["home"]`) are untrusted too. So is an item an
untrusted index or key chose: in `payees[choice]` every payee may be
trusted, but the page picked which one, so the result is untrusted until
`trusted(...)` vouches for the choice.

A `match` on an untrusted value follows it too: each part a pattern
binds is untrusted, and no arm may hold a dangerous call.

One form is narrowed for now: methods that change a list in place
(`append`, `sort`, `reverse`) are refused on an untrusted list.

## At runtime

The compiler's check leaves nothing to switch off when the program runs:
a program in which a dangerous call has no `approve` before it does not
compile. Whether a person is asked is decided when the program runs, and
the next section is about that.

## A person approves it: approval on a route

Everything above is checked when the program is compiled. This section is about the moment it runs: a request arrives, it reaches an `approve`, and it must wait until a person says yes.

An `approve` does not need a tool. It can guard a write of your own. Here a help desk closes a ticket as refunded, and that must not happen until a manager approves it:

```corvid
database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket in desk:
    key id: Int
    customer: String
    message: String
    priority: String
    status: String

type CloseRequest:
    id: Int

agent open_one() -> String:
    return match Ticket.insert(Ticket(1, "Ada", "Charged twice", "Urgent", "open")):
        Ok(saved) -> "opened"
        Err(_) -> "exists"

agent close_as_refunded(id: Int) -> String:
    approve CloseAsRefunded(id)
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> match Ticket.save(Ticket { status: "refunded", ..ticket }):
            Ok(saved) -> "Ticket " + saved.id.to_string() + " refunded"
            Err(_) -> "Could not close the ticket"

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("helpdesk")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

traces: none

server helpdesk:
    timeout: 30s
    route POST "/open" -> json String:
        return open_one()

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refund" body CloseRequest -> json String requires authenticated:
        return close_as_refunded(body.id)

    route GET "/status" -> json String:
        return match Ticket.get(1):
            None -> "none"
            Some(ticket) -> ticket.status
```

Four things make the wait possible, and the compiler asks for each one by name if it is missing.

- **`approve CloseAsRefunded(id)`** marks the point that needs a person. The lines after it do not run until the request is approved.
- **`requires authenticated`** on the route. An approval records who asked, so the caller must be signed in.
- **The `identity` block** says how people sign in and which roles exist. A role that may decide approvals grants `approvals.decide`.
- **`@approval(...)`** on the route is the policy. Each value is a decision, so none has a default:

| Value | What it decides |
| --- | --- |
| `role:` | Who may approve. The role must be declared and grant `approvals.decide`. |
| `expires_ms:` | How long a request waits before it expires unapproved. `900000` is fifteen minutes. |
| `risk:` | A label of your own for what kind of action this is, recorded with each request. |
| `data:` | A label of your own for the kind of data it touches, recorded with each request. |
| `max_cost_usd:` | The cost limit recorded with each request and shown to the reviewer. `$0.0` for an action that spends nothing; the reviewer is then shown no limit. |
| `irreversible:` | Whether the action can be undone, recorded with each request. |

### Try it on your own computer

Signing in normally needs an account with a provider. To try the program without one, start it with `--dev-sign-in`, which adds a page where you sign in as any name with any declared role. It works only on this computer.

```sh
corvid migrate plan main.cor
corvid migrate up --program main.cor
corvid serve main.cor --dev-sign-in
```

The server lists what it serves, with the route marked:

```text
  POST   /refund  (approval-gated -> 202 + queued)
  GET    /auth/dev                   -> development sign-in page
```

Open `/auth/dev` and sign in as `hana` with the role `helper`. Then ask for the refund. A request that changes something carries the CSRF token from the `corvid_csrf` cookie in an `X-CSRF-Token` header; a form made with `form_for` sends it for you.

The answer is not the result. It is a receipt:

```text
HTTP/1.1 202 Accepted

{"approval_id":"serve-1796927831960681615-0","status":"pending","poll":"/__approvals/serve-1796927831960681615-0", ...}
```

The ticket is still open. Hana can read where her request stands at the `poll` address, and nothing else about it:

```text
HTTP/1.1 200 OK

{"id":"serve-1796927831960681615-0","action":"CloseAsRefunded","status":"pending", ...}
```

`status` becomes `approved`, `denied`, `expired` or `not_needed` once it is decided; `not_needed` is a request that ran without reaching its `approve`, described below. Only the person who made the request and a reviewer can read it; a reviewer also sees the arguments. Hana cannot approve her own request, because she is not a manager:

```text
HTTP/1.1 403 Forbidden

{"error":"reviewer lacks the approvals.decide permission"}
```

Sign in again in another browser as `mo` with the role `manager`, and open `/__approvals`. The page lists what is waiting: `CloseAsRefunded(1)`, who asked and how long ago, when it expires, and the policy's labels, with **Approve** and **Deny**. Approve it, and the held request runs to its end. The page says what it returned: "Ticket 1 refunded". Deny refuses it instead, and the ticket stays open.

A program uses the same addresses and gets JSON. `GET /__approvals` lists what is waiting with each request's `arguments`, and `POST /__approvals/<id>/approve` answers:

```text
HTTP/1.1 200 OK

{"result":"Ticket 1 refunded","status":"approved"}
```

### On an action, behind a button

The policy goes on an action the same way, and then a page can offer it as a button. The action says who may ask, and `@approval` says who decides:

```corvid-fragment
@approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action refund_ticket(id: Int) -> String requires permission("tickets.use"):
    return close_as_refunded(id)

calc ticket_row(ticket: Ticket) -> View:
    return ui.section("ticket", ticket.customer, [View(button_for(refund_ticket, ticket.id, "Close as refunded"))])
```

A helper who presses the button is told the request is waiting for approval, and a manager decides it on `/__approvals` as above. The compiler asks for the policy by name on any action that can reach an `approve`.

Pending approvals are kept in memory unless `CORVID_SERVE_DATA_DIR` names a directory. Without it a restart loses them, and the server says so when it starts.

Write the `approve` with the values a reviewer needs to decide: which record, how much, why. They are what the page shows. A plain value is shown as you wrote it: `CloseAsRefunded(1, "charged twice")`. A record is shown as its fields, each by its label: `Refund(1, (Amount: "12.50", Reason: "charged twice"))`. A secret is shown as `hidden`; its text is never on the page. The page names who asked by the name they signed in with, and a request asked under a minute ago as asked "just now".

A browser that opens `/__approvals` with nobody signed in is sent to sign in, and comes back to the list afterwards.

An approved request runs once. While one approval is running it, a second decision on the same approval, at this server or at another one sharing the data directory, is answered `409 decision_in_progress`. If a server stops while it is deciding, nobody can tell whether the request ran. The approval is then not pending again: approving it is refused with `409 decision_interrupted`, and a denial closes it. Check whether the request ran, deny the approval, and send the request again if it did not.

This holds for servers on one computer. A data directory shared between computers over a network file system is not protected, because such a file system does not keep locks reliably; run those servers with a data directory each.

A person whose button or form sent a request for approval is shown **Sent for approval**, with **See where it stands**, whether an action or a route took it. A route's form is named by the words its `form_for` gave its button ("Ask for a refund is waiting for someone to approve it"), or by its record's name when the post does not say which form it is. That link opens a page that says, in words, whether the request is still waiting, was approved (and what it returned), was not approved, or expired; reload it to see a decision. A program reading the same address gets the JSON above.

A request that no longer reaches its `approve` when it is run on approval does its work, and nothing was approved. Its status is `not_needed`: the reviewer who pressed Approve is answered that, and the person who asked reads it, with what the request returned and a `detail` that says so in words. Its page says it has run and need not be sent again.

That JSON also says whether the request ran, in `ran`: `"yes"`, `"no"` or `"unknown"`. An `approved` or `not_needed` request ran, and an `expired` one did not. `denied` alone does not say it: a request a reviewer said no to has `ran: "no"`, and a request whose server stopped while deciding it is closed as `denied` too, with `ran: "unknown"`, and its page says to check before sending it again. An approval closed as not needed by Corvid 0.2.6, or by a test release of 0.2.7, is stored as `denied` and stays so, with `ran: "yes"`.

### More than one approval in one request

A request can reach more than one `approve`. Each is shown to a reviewer in turn, and the request waits between them:

```corvid-fragment
agent pay_out(id: Int) -> String:
    approve CheckAccount(id)
    approve SendMoney(id)
    return match Payout.insert(Payout(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"
```

The request waits at `CheckAccount(1)`. When a reviewer approves it, the request runs again from its start and reaches `SendMoney(1)`, which nobody has been shown yet. It stops there, and `SendMoney(1)` waits on `/__approvals` as an approval of its own. The reviewer is answered `202`:

```text
HTTP/1.1 202 Accepted

{"status":"approved","detail":"Approved `CheckAccount(1)`. The request now asks for `SendMoney(1)`, which waits for a reviewer.","next_approval":{"action":"SendMoney","arguments":[1],"poll":"/__approvals/...", ...}, ...}
```

When `SendMoney(1)` is approved, the request runs from its start once more. `CheckAccount(1)` is not asked again, because it was approved, and the request runs to its end. If `SendMoney(1)` is denied, nothing after it runs: no payout is written.

The person who asked keeps reading the address they were given. While a later step waits, it says where the whole request stands: the step it waits on, and `steps`, each step's action and status. Their page says "Check account was approved. Send money is waiting for someone to approve it."

Every step follows the same rules as one approval. Each takes the route's or action's `@approval` policy and waits as long as it allows, counted from when that step was asked. The person who asked can never approve any step of their own. If the data changed and the request now reaches an earlier step with other values than were approved, it does not run, and the reviewer is told which step changed.

### What comes before an approval is done once

What a request does before an `approve` is done once, however many approvals it waits for. On `corvid serve`, every read and write of your tables, every tool call and every model call is recorded as it finishes, beside the held request. Each approval runs the request again from its start, and everything up to the step just approved is served from that record instead of being done again. A read of a table the request never writes still runs fresh: it is the request's check, so if the data changed since the reviewer looked, the reviewer is told, as above. The same read after the `approve` is made then, so it gives the row as it is at that moment. So a row written before an `approve` is written once, a message is sent once, and a model is asked once and charged once. The answer a reviewer was shown is the one that is used. After the step just approved, the work runs, and it is recorded too: if it fails partway and the approval is approved again, only what did not finish runs again.

The record is kept in the data directory with the held request, so it survives a restart. It is deleted when the last step is decided, or when the request is denied or expires. A request that joins one already waiting keeps no record of its own.

If the program changed while a request waited, and the request would now do something different before a step that was approved, it is not run. The reviewer is answered `409 work_before_approval_changed`, naming the call: "before `CheckAccount`, this request now calls `Ledger.add` differently from when it was asked, so it would do it a second time. Nothing ran. Deny it, and ask again." The approval stays pending until someone denies it.

A server built with `corvid build --target=server` does the same.

A server built with `corvid build --target=server` answers every address here as `corvid serve` does, its pages and its JSON, steps and all.

### Who may approve each step

A payment over a limit can need a manager's sign-off and then finance's, by two different people. The program says both:

```corvid-fragment
agent pay_supplier(id: Int) -> String:
    approve ManagerSignOff(id)
    approve FinanceSignOff(id) by "finance"
    return "paid"
```

with `reviewers: different` in the route's or action's policy:

```text
@approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 86400000, max_cost_usd: $0.0, irreversible: true, reviewers: different)
```

- **`by "finance"`** sends that step to the reviewers of the role it names. A step with no `by` goes to the policy's `role:`. The role must be declared in the `identity` block and grant `approvals.decide`, as the policy's role must, or the program does not compile.
- **`reviewers: different`**: nobody approves two steps of one request. A reviewer who approved `ManagerSignOff` and tries to approve `FinanceSignOff` (someone can hold both roles) is answered `403 reviewer_decided_earlier_step`: "You approved an earlier step of this request (ManagerSignOff). It needs a different person." They may still deny it: a denial runs nothing.
- **`reviewers: may_repeat`**: one reviewer may approve every step. This is what a policy without `reviewers:` does today.

Who may approve the steps is a decision about access, so the program makes it. A route or action that can reach more than one `approve` (two in a row, one in a loop, or one in an agent it calls) and does not say is warned, `W0102`, naming the steps. It still compiles for now, with `may_repeat`; it will stop compiling in a later release. `corvid fmt` writes `reviewers: may_repeat` in for you, and `corvid upgrade check` lists the warning. A step the runtime asks for itself, such as a call to an MCP server that is not trusted, follows the same rule when the request reaches it; the warning counts only the `approve` statements in the source.

Two people for one step is the same `approve` written twice, with `reviewers: different`.

A server built with `corvid build --target=server` holds both rules as `corvid serve` does. `corvid run` asks the one person at the terminal for each step, whatever role it names.

Not yet: the approver is not told that something is waiting, and the list cannot be placed on a page of your own; they open `/__approvals` to see it. Both are planned.

## Adversarial coverage

The compiler's approval rule is tested against four classes of
attempted bypass:

1. `@approve` re-export through an aliased import.
2. Effect row downgrade via type erasure.
3. Reachability laundering through a higher-order function.
4. Body-wide approval inserted via macro or codegen.

The corpus that exercises these mutations lives in
`crates/corvid-types/tests/source_bypass_corpus.rs`. Each mutation is
caught with the matching `guarantee_id`.
