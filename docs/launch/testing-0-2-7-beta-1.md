# Testing 0.2.7-beta.1

Thank you for testing Corvid. This page is for the developers and the AI testers who try the first test release of 0.2.7. It says how to install it, what is new to try, what behaves differently from 0.2.6, what is already known, and how to tell us what you find. You need no knowledge of how Corvid is built.

The full notes are [docs/releases/v0.2.7-beta.1.md](../releases/v0.2.7-beta.1.md).

## Install it

The installer gives a test release only to someone who names it. On Linux or macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.sh | CORVID_VERSION=v0.2.7-beta.1 sh
```

On Windows, in PowerShell:

```powershell
$env:CORVID_VERSION = "v0.2.7-beta.1"; irm https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.ps1 | iex
```

Then check:

```sh
corvid --version
```

It should print `0.2.7-beta.1`. Read the documentation at the release's own tag, `v0.2.7-beta.1`, so what you read matches what you run: on GitHub, choose the tag in the branch list. Everything else, `corvid new` included, works as the [quickstart](../book/02-quickstart.md) says.

## What is new to try

Build an application of your own, from the [first application chapter](../book/21-your-first-app.md) if you like, and try these on the way:

- **Rules in your own words.** Add `else "..."` after a built-in rule, such as `quantity: Int where between(1, 99) else "Order between 1 and 99"`, then send a wrong value from a form and as JSON. See [Field refinements](../book/05-types.md#field-refinements) and the [field rules reference](../reference/field-rules.md).
- **Amounts.** `amount: Decimal where between(0.01, 100000) and at_most_places(2)`. Try `0.009`, `1.005` and `1.50`.
- **A rule on an optional field.** `note: Option<String> where len_between(1, 80)`. Leave it blank in a form, fill it, and send 90 characters. See the [field rules reference](../reference/field-rules.md).
- **A page that refuses.** `return status 422 "<h1>...</h1>"` in a route that answers `html`. See [Refuse a request with its own status](../book/19-browser-views.md#refuse-a-request-with-its-own-status).
- **Two approvals in one request.** Two `approve` lines in one agent, approved one after the other. See [More than one approval in one request](../book/08-approve.md#more-than-one-approval-in-one-request).
- **A test as a signed-in person.** A `caller:` line at the top of a test, and `assert refused ... because forbidden`. See [Who is calling](../book/15-testing.md#who-is-calling).
- **A mock through an imported module.** `mock ai.lookup(...)` after `import "./ai" as ai`. See [Mock what a file imports](../book/15-testing.md#mock-what-a-file-imports).
- **A built server.** `corvid build --target=server` (it needs Rust), then send it the same requests you sent `corvid serve` and compare the answers. Any difference is a finding.

## What behaves differently from 0.2.6

If you used 0.2.6, three changes are the ones you are most likely to notice:

- **A refusal says one sentence that tells you what to write**, such as `Write a number between 1 and 6.`, whether the value came in JSON, a form, a query or a `corvid act` flag. Each entry in a refusal's `refused` list also has `in`, `missing`, `label` and `value`. Read `rule` and `path` in code, not the words.
- **A request that reaches a second `approve` waits for it**, where 0.2.6 refused it with `409 approval_changed`.
- **A server will not start on a database whose tables differ from what the program declares**, for example after a column was changed by hand, on SQLite and on PostgreSQL. It says what is stored and what is declared.

Also: a value outside a rule on an action's own parameter is now `400`, not `500`; an optional field left empty in a form or a query is now `None`, not empty text; and `corvid migrate down` prints one line unless you add `--details`.

## Already known

You do not need to report these. Each is in the notes' Known issues.

- A live page's form (`browser_fields`) refuses a record with an optional field; a form drawn with `form_for` takes one.
- A field cannot be a calendar date; a date is text with a rule of your own.
- A form posted to a route that waits for approval is shown its receipt as JSON.
- A route declared `-> json Result<T, E>` answers `200` for an `Err`.
- An index you wrote by hand under a name of your own is not recognised by the start check.
- Rarely, a stream left before its end is recorded in a trace after the run completes.

## How to report what you find

Open an issue at <https://github.com/Micrurus-Ai/Corvid-lang/issues/new/choose> and choose **Something does not work**. One finding per issue. Put `0.2.7-beta.1` at the start of the title. Include:

- **What you ran:** the program, as small as you can make it, and the exact command or request.
- **What you expected**, and **what happened instead**: the exact message, status code or page, copied, not described.
- **Your system:** operating system and version, and whether it was `corvid serve`, `corvid run`, `corvid test` or a built program.
- **Where you looked:** the page of the documentation you followed, if any.

A wrong result, meaning an answer that is false or a value stored that should have been refused, matters most: say so in the title. Never include an API key, a password or other secret.

If you were asked to report privately instead, send the same information to the person who invited you. AI testers write one report for the whole run, with each finding in the form above and the program in full.
