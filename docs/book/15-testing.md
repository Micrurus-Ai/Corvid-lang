# Testing

Every `corvid`-tagged block compiles through the real driver in CI.

## Test surfaces

Corvid ships four declaration forms:

- **`test`** — unit tests. Run via `corvid test`.
- **`eval`** — model-quality checks; trace-aware assertion support.
  Run via `corvid eval`.
- **`fixture`** — typed, reusable test helpers (params + return type).
- **`mock`** — tool/prompt replacement for tests.

## Writing a unit test

A test body is statements plus `assert` lines:

```corvid
agent refund_allowed(amount: Float) -> Bool:
    if amount > 100.0:
        return false
    return true

test refund_within_policy:
    result = refund_allowed(50.0)
    assert result == true

test refund_over_policy_limit:
    result = refund_allowed(5000.0)
    assert result == false
```

Run:

```sh
corvid test
```

To run some of the tests, name them: `corvid test --only refund` runs the tests with `refund` in their name and says how many it left out. A text no test has fails the run and lists the tests the file declares. Evals are chosen the same way: those with the text in their name run, and are compared with the baseline for those alone. `--update-baseline` writes every eval's score, so it is not taken with `--only`.

A failed comparison prints both sides under the assertion (`left:` and `right:`), for `==`, `!=` and the orderings. Write one `assert` per comparison: a combined `assert a == b and c` reports only that it was false.

**Setup comes before the first `assert`.** Once a test has asserted something, every line after it must be an assertion too. This test is refused:

```corvid-fragment
test doubles:
    first = double(2)
    assert first == 4
    second = double(3)      # refused: a line of setup after an assertion
    assert second == 6
```

```text
[E0060] error: every line after the first `assert` of this test must be an assertion, and setup between assertions is not supported yet; move this line above the first `assert`, or start another test
```

Do either of the two things it says: move `second = double(3)` above the first `assert`, or put the second check in a test of its own. The same holds for an `eval`. Setup between assertions is not built yet; it is listed in [what works today](../reference/what-works-today.md).

## Fixtures

Fixtures are typed: a parameter list and a return type, called like
a function from test bodies:

```corvid
fixture sample_amount() -> Float:
    return 50.0

agent refund_allowed(amount: Float) -> Bool:
    if amount > 100.0:
        return false
    return true

test handles_sample_amount:
    amount = sample_amount()
    assert refund_allowed(amount) == true
```

## Files and the outside world

A test runs with the project's `corvid.toml`, as `corvid run` does: the file root (`[io] root`), the HTTP allowlist, the embedder and the MCP servers are the same. Tests are not sandboxed, so a test that calls `io_write_text` writes under the project's file root. A project with no `[io] root` refuses file calls in a test as in a run, and the call answers an `Err` that names the setting.

Tables are the exception: **a test has a database of its own.** A test never opens the application's database. Each test finds the tables the program declares, with no rows, and what it adds is gone when it ends, so tests do not see each other's rows and a numbered key starts at 1 in each. It needs no migration: the tables are made from the declarations. Test the part of a program that writes without a second thought:

```corvid-fragment
test lending_adds_a_loan:
    assert lend("Tent") == 1
```

Not yet: a table in a Postgres database. A test that reaches one is refused and says so; it is never run against the application's database. A database opened by hand with `std.db`'s `db_open` is a file like any other, and a test writes to it.

## Prompts in a test

`corvid test` answers each prompt from the project's `answers/` folder, so tests are exact and cost nothing; `--live` asks a model instead. [Recorded answers](../reference/recorded-answers.md) says how a line is written and how each parameter is written into the question a line must match: a `String` and a `Decimal` in quotes, an `Int` bare.

A question with no recorded answer fails the test with the question and the line to paste, unless the call sits in a `try ... else`. Then the fallback answers, and the test is told on standard error, with the question as it was asked and the line to paste, as `corvid run` tells it:

```text
corvid: answered by a `try ... else` fallback: prompt `triage` has no recorded answer for what it asked. It asked:
    Label this ticket Low, Normal or Urgent: "Printer"
To answer it offline, add this line to `answers/triage.jsonl` after changing its answer. The answer shown is a placeholder, the first of Low, Normal, Urgent:
    {"asked":"Label this ticket Low, Normal or Urgent: \"Printer\"","answer":"Low"}
Or record a model's answer once with `corvid run --live --record`.
```

Nothing is printed when a `test` holds the fallback's answer equal to a value you wrote, with `==`, and the assertion passes: `assert label("Printer") == "not triaged yet"`. That covers the answer wrapped in `Some(...)`, a `match` on it, and what a `calc` returns for it: `assert kind_name(kind_of("something nobody recorded")) == "Not sorted yet"` is quiet when `kind_name` is a calc. A test that fails, an answer no assertion checks, and what an `agent` that is not a calc returns for the answer still print the notice. The [whole rule](../reference/recorded-answers.md#handling-a-question-nobody-recorded) is in the reference.

## Trace-bound tests

A test can bind a recorded trace with `from_trace` — the runner
replays the recorded LLM responses and tool results instead of
hitting providers:

```corvid
agent always_true() -> Bool:
    return true

test replayed_regression from_trace "traces/golden.trace":
    assert always_true() == true
```

## Eval tests

An `eval` is statements plus assertions; `corvid eval` runs them with
model-quality tooling on top (`--golden-traces`, `--swap-model`,
`--max-spend` are CLI flags, not language syntax). An eval has a
database of its own, as a test has, under `corvid eval` and `corvid test`
alike:

```corvid
agent always_refund() -> Bool:
    return true

eval refund_accuracy:
    result = always_refund()
    assert result == true
```

```sh
corvid eval
corvid eval --swap-model <model>   # diff behavior against the baseline
```

## Quality assertions

Two assertion forms for prompt-quality regressions:

```corvid-fragment
eval description_quality:
    d = describe()
    assert similar d, "an AI-native language with typed effects" min 0.7
    assert judged d, "is accurate and mentions the language name" min 0.8
```

`assert similar` is a deterministic word-set similarity — zero LLM
cost, the cheap regression gate. `assert judged` sends the value
and your criteria to an LLM judge scoring 0..1; the judge call
flows through the normal traced, cost-accounted LLM path, so eval
`--max-spend` sees it and failures print the score. Both take a
`min` threshold in 0..=1, compile-checked at parse.

## Snapshots

```corvid
agent double_it(x: Int) -> Int:
    return x * 2

test output_stable:
    r = double_it(21)
    assert_snapshot "double_21.snap"
```

The snapshot file is committed; subsequent runs diff against it.

## Approvals

A test never asks a person. When its body reaches an `approve`, the test
says what is decided, as its first line:

```corvid
tool issue_refund(id: String) -> String dangerous

mock issue_refund(id: String) -> String:
    return "refunded " + id

agent refund(id: String) -> String:
    approve IssueRefund(id)
    return issue_refund(id)

agent main() -> String:
    return refund("o1")

test refund_is_paid:
    approvals: approve all
    assert refund("o1") == "refunded o1"

test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") stops at IssueRefund
```

`approvals: deny all` answers no to every approval instead. A call told no
stops at its `approve` line, so the refund tool is never called.
`assert <call> stops at <Label>` holds exactly that: it passes when the call
asked for the approval `<Label>`, was told no, and stopped there. It fails,
and says which, when the call returned a value, stopped at another approval,
or stopped for another reason.

`<Label>` is the name written after `approve`. Any `approve` line in the
program can be named, whether or not a dangerous tool follows it: with
`approve CallContractor(id)` in an agent that calls no tool,
`assert call_out("c1") stops at CallContractor` holds the refusal the same
way. A name no `approve` line uses is refused when the file is checked.

A test that reaches an `approve` with neither line fails straight away and
names the approval and the line to add. An `eval` takes the same line.

## Who is calling

A test says who is calling with a `caller:` line, beside `approvals:` at the top of the test. Each call the test makes to an action is then decided as a server decides a signed-in request, before the action does anything, and the action's `Caller` is filled in with that person:

```corvid
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reader: "board.view"

action owner(by: Caller) -> String requires permission("board.edit"):
    return by.display_name

test editor_takes_credit:
    caller:
        id: "ana"
        display_name: "Ana"
        permissions: ["board.edit"]
    assert owner() == "Ana"

test editor_by_role:
    caller:
        id: "ana"
        display_name: "Ana"
        permissions: []
        roles: ["editor"]
    assert owner() == "Ana"

test reader_cannot:
    caller:
        id: "lee"
        display_name: "Lee"
        permissions: ["board.view"]
    assert refused owner() because forbidden

test visitor_must_sign_in:
    caller: signed_out
    assert refused owner() because signed_out
```

The test calls `owner()` without its `Caller`: the `caller:` line gives it, as a server gives the signed-in person. A person needs `id`, `display_name` and `permissions`. `roles` grant the permissions the program's `identity` block gives them, and must be roles it declares. `tenant` is optional and fills `by.tenant`; with none, `by.tenant` is empty. `caller: signed_out` is nobody signed in.

The decision is the one `corvid serve` makes, by the same code: a person is refused the first role or permission the action's `requires` names that they do not hold, and nobody signed in is refused an action that requires sign-in or takes a `Caller`. Only calls the test writes itself are decided; an action that calls another action keeps the rules every call has.

`assert refused <call> because forbidden` passes when the person was refused for a missing role or permission, and `because signed_out` when nobody was signed in. It fails, and says what happened, when the call was let through, was refused for the other reason, or stopped for anything else. A refusal the test did not expect fails it with the reason: "`owner` was refused: Lee lacks permission `board.edit`".

A test with no `caller:` line calls an action as it calls any function: `archive(3)` runs the action with `3`, and its `requires` line is not checked. Such a test cannot call an action that takes a `Caller`; the error says to add a `caller:` line, and shows one.

Two things are narrower than they will be. A `caller:` line is for a `test`; an `eval` cannot say who is calling yet. And no `requires` names a tenant yet, so `tenant` only fills `by.tenant`. Tests run on the interpreter, as every `corvid test` does, so this runs there. Sign-in itself, cookies and CSRF are still tested through `corvid serve` (see [the authentication guide](../guides/auth.md#trying-it-on-your-own-computer---dev-sign-in)).

## Mocks

Use a mock to give a prompt a predictable result in an ordinary application
test. The checker verifies the mock against the prompt's signature.

```corvid
type Decision:
    label: String

prompt classify(text: String) -> Decision:
    "Classify {text}."

mock classify(text: String) -> Decision:
    return Decision("review " + text)

agent label(text: String) -> String:
    decision = classify(text)
    return decision.label

agent main() -> String:
    return label("ticket")

test classify_ticket:
    assert label("ticket") == "review ticket"
```

Run `corvid test main.cor` with no provider credentials. The agent executes
its own code, and its call to `classify` executes the mock body.

A mock for a prompt that streams its answer yields the items, as a streaming
agent does. The reader takes them one at a time and may stop early:

```corvid
type Finding:
    line: Int
    message: String

prompt review(code: String) -> Stream<Finding>:
    "List the problems in {code}"

mock review(code: String) -> Stream<Finding>:
    yield Finding(3, "unused variable")
    yield Finding(7, "shadowed name")

test a_review_is_read_item_by_item:
    lines = ""
    for finding in review("x = 1"):
        lines = lines + finding.line.to_string() + ";"
    assert lines == "3;7;"
```

The mock's body runs inside every `@budget` open at the call, as a
streaming agent's does. `yield` in a mock that does not return a `Stream` is
refused.

### Test a recorded provider conversation

A test declared with `from_trace` reads a JSONL fixture relative to the
source file. Its setup and assertions consume the recorded provider
responses, including multi-turn function calls. The recording takes
precedence over source mocks in that test. Each repetition of a statistical
assertion starts with a fresh replay cursor.

To record without credentials, set `CORVID_MODEL=offline` and
`CORVID_TEST_MOCK_LLM=1` for the recording process. Set
`CORVID_TEST_MOCK_LLM_REPLIES` to a JSON object keyed by prompt name.
For example, `{"classify":[{"label":"urgent"}]}` supplies one structured
reply. An array of replies for the same prompt is consumed in order.
Run `corvid run --target interp main.cor`. Copy the resulting JSONL
file from `target/trace` next to the test source as `recording.jsonl`.
`CORVID_TEST_MOCK_LLM` is a [test switch](#test-switches), so the run
says on standard error that it is on.
For the example above, add this test:

```corvid-fragment
test recorded_ticket from_trace "recording.jsonl":
    result = label("ticket")
    assert result == "urgent"
    assert called classify
```

Run `corvid test main.cor` in a fresh process
without the recording environment. A missing fixture or changed model
input fails the test.

### Mock what a file imports

A mock can replace a tool or prompt the test file imports. Write the mock the way you write the call: `mock lookup(...)` when the file imports it with `use lookup`, and `mock ai.lookup(...)` when the file imports the module whole as `ai` and calls `ai.lookup(...)`.

```corvid-fragment
import "./ai" as ai
import "./search" as search

agent answer(id: String) -> String:
    return ai.summarize(search.lookup(id) + ai.lookup(id))

mock ai.lookup(id: String) -> String:
    return "doc " + id

mock search.lookup(id: String) -> String:
    return "hit " + id

mock ai.summarize(text: String) -> String:
    return "short: " + text

test an_answer_reads_both_sources:
    assert answer("7") == "short: hit 7doc 7"
```

Two modules that both have a `lookup` are mocked side by side with no renaming. The mock must match the imported declaration's signature, and it answers every call to it, including calls made inside the module that declares it. The tool or prompt must be `public` in its module, as it must be for a call. A mock applies to the tests of the file it is written in.

A mock replaces only a tool or a prompt. A test runs an agent or a calc as written, so mock the tools and prompts it calls.

Tests run on the interpreter, through `corvid test`. A built program carries no tests and no mocks.

## Test switches

Five environment variables replace a part of a running program with a stand-in, or make something it does on a clock happen sooner. They are for tests, and a run that is not a test refuses them.

| Variable | What it does |
| --- | --- |
| `CORVID_TEST_MOCK_LLM=1` | a stand-in answers every model call, from `CORVID_TEST_MOCK_LLM_RESPONSE`, `CORVID_TEST_MOCK_LLM_REPLIES` and the other `CORVID_TEST_MOCK_LLM_*` values |
| `CORVID_TEST_MOCK_TOOLS` | the tools it names answer from a list: `{"lookup": {"found": true}, "next_id": [1, 2]}` |
| `CORVID_TEST_MOCK_INT_TOOLS` | the tools it names return a fixed number: `lookup:42;count:7` |
| `CORVID_APPROVE_AUTO=1` | every approval asked at the terminal is answered yes |
| `CORVID_TEST_STILL_RUNNING_EVERY_MS` | an action call sent with an `Idempotency-Key` that still runs says so to the server's store every so many milliseconds (`200`), in place of every minute, so a test can see that a running call keeps its key |

A switch is set when it holds the value that turns it on: `1` for `CORVID_TEST_MOCK_LLM` and `CORVID_APPROVE_AUTO`, any text for the others. `CORVID_TEST_MOCK_LLM=0` sets nothing. A `CORVID_TEST_STILL_RUNNING_EVERY_MS` that is not a whole number above zero is said on standard error, and a running call says so every minute.

Who honours a switch:

| Command | The model and tool stand-ins, and `CORVID_TEST_STILL_RUNNING_EVERY_MS` | `CORVID_APPROVE_AUTO` |
| --- | --- | --- |
| `corvid test`, `corvid eval` | honoured | not read: a test declares its approvals with `approvals:` |
| `corvid run`, `corvid act` | honoured | honoured only with `--for-tests`; without it, the command refuses to start |
| `corvid replay`, and every other replay (`corvid jobs replay`, `corvid test --from-traces`, `corvid trace-diff`) | honoured | never: the command refuses to start |
| `corvid serve`, `corvid jobs run`, `corvid schedule run` | honoured only with `--for-tests`; without it, the command refuses to start | the same. It answers nothing there: a request's approval goes to a reviewer, and a job's is refused |
| A program, server or library made with `corvid build` | honoured only when it was built with `corvid build --for-tests`; otherwise a program or server refuses to start, and a library refuses each call while one is set | the same |

A run that honours a switch says so on standard error as it starts, and nothing silences the line. `corvid test` and `corvid eval` are the exception: they are test runs by what they are, and say nothing.

```text
corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call). Not for production.
```

A refusal names each switch that is set, what it would have done and how to go on, and the command exits with status 1:

```text
$ CORVID_TEST_MOCK_LLM=1 corvid serve
error: this server cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a server started for tests reads it. Remove the setting, or start with `corvid serve --for-tests`.
```

The stand-ins need no flag on `corvid run`, because a stand-in's worst result at a developer's terminal is a wrong answer on the screen. An approval lets the next call happen, so it needs the flag on the command itself: `CORVID_APPROVE_AUTO=1 corvid run --for-tests src/main.cor`. Put `--for-tests` before the program's own arguments.

What a build is made for is in the code it makes, not in its environment or a file beside it, so nothing can turn a plain build into a test build after the fact. A program or server built with `--for-tests` says the line as it starts, as `corvid run` does. A program built without it, started with a switch set, refuses to start:

```text
$ CORVID_TEST_MOCK_LLM=1 ./target/bin/main
corvid: this program cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
```

`corvid run --target native` builds its own copy for tests when the run honours a switch, and keeps it apart from the plain copy, so neither is started in the other's place.

## CI integration

```yaml
# .github/workflows/ci.yml
- run: corvid check
- run: corvid test
- run: corvid eval
- run: corvid contract list --check-against=committed
```

The last command is the drift-gate that catches an unannounced
guarantee registry change.
