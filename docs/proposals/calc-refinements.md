# A calc as a refinement: one rule, every tier

Phase 2 of [pure functions as a headline feature](pure-functions-as-a-headline.md). Status: slice 1 built, and the first half of slice 2 (a route's and an action's input) (2026-12-10); the rest of slice 2 and slices 3 to 6 to build.

## The problem

A field can be refined today by a range: `where between(1, 50)`, `where len_between(1, 80)`. Any other rule lives in code, and in every stack that means it lives in several places:

- the form checks it in the browser, in JavaScript;
- the API checks it again on the server;
- the assistant's tool description says it in English, and the tool handler checks it a third time;
- the database has a constraint, or does not.

The copies drift. The form accepts what the server refuses; the model is told one rule and held to another.

Corvid already has what is needed to say a rule once: a `calc`, which only computes, and so can run anywhere, at any time, with the same answer.

## The design

A calc that takes one value and returns `Bool` can refine a field or a parameter, with a message for people:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    quantity: Int where between(1, 99) else "Order between 1 and 99"
```

- `where <calc>`: every value of the field satisfies the calc. The calc takes the field's type and returns `Bool`.
- `else "<message>"`: what a person is told when a value is refused. It is optional, and works on the range forms too. Without it the message names the rule: "`Order.sku` must satisfy `valid_sku`".

That is all the syntax. `where` and `else` are both already words of the language.

### What it guarantees

A value of `Order` always has a valid `sku`. The rule is enforced wherever a value of the type is made, by the one calc, with the one message:

| Where the value comes from | What happens to a refused value |
|---|---|
| Built in code: `Order("x", 1)` | With constants, a compile error (the compiler runs the calc, [calcs at compile time](calcs-at-compile-time.md)); otherwise the run stops with the field and the message. |
| A request body, a form, an action's input | `400` naming the field, with the message. A browser form gets the failure page with it. |
| An assistant's tool call | A tool error naming the field, with the message, so the model can correct itself. The tool's description states the message. |
| A model's structured reply | Refused and re-asked, as a range refinement is today. |
| A table write, and a row read back | Refused, as a range refinement is today. |
| The browser, before submit | The same calc, compiled for the web, refuses the value in the page. |

A program cannot have a tier where the rule is not checked. Where a tier cannot run the calc yet, the compiler refuses the program for that tier and names it. It never skips the rule.

### What a rule calc may be

- One parameter, of the refined field's type; returns `Bool`.
- A calc, so it may call only calcs and pure builtins. That is the existing rule, and it is what lets every tier run it.
- It may be declared in another module and imported.

## Why this form

- **Shortest for the common case.** A range stays `where between(1, 50)`. A rule is its name. The message is one clause.
- **One way.** The rule is a calc like any other: tested with `test`, called from code, shown by `corvid callers`. There is no validator object, annotation language or schema dialect.
- **Reads without the docs.** "`sku` is a `String` where `valid_sku`, else *this message*."

Considered and not chosen:

- **An inline expression** (`where s.starts_with("SKU-")`). It needs a name for the value and gives the rule no name to test, reuse or show in an error.
- **Several rules on one field** (`where a and b`). A calc that calls both says the same, and one rule gives one message. Left out until a program needs separate messages.
- **Validation annotations** (`@pattern(...)`, `@email`). A second, weaker language beside the one that already computes. A calc can use a regex builtin.
- **Messages keyed by code, for translation.** The message is text for now; a calc returning the message, so it can depend on the value and the locale, is a later slice.

## How the tiers get the rule

One design constraint drives this: the places that check a refinement today do it with a small value (`Refinement`) and no interpreter at hand, the JSON decoder among them. A calc has to be *run*.

- **Interpreter.** A value is checked where the interpreter already holds refinements (`hold_refinement`): when a record or variant is built, a field assigned, a parameter bound. Decoded values (request bodies, forms, tool arguments, model replies, table rows) are checked by the interpreter after the decoder returns them, by a walk over the declared type. The decoder keeps checking ranges itself. A rule is run under a step budget and a call-depth limit, as the compiler's own evaluations are, so a rule that loops or recurses on a crafted value ends that request with an error and cannot hang or crash the server.
- **Native code.** The calc is compiled like any calc. Construction sites call it directly. The runtime's typed decoder is handed the compiled calc's address in the decode plan and calls it per value.
- **The contract and generated clients.** The application contract carries each field's rule name and message. A generated client shows the message from the server's answer. It does not re-implement the rule.
- **The browser.** The calc is compiled for the web target and shipped with the page; `form_for` wires it to the field. Until that slice lands, a form is checked by the server and answers with the failure page, which is already correct, one round trip later.
- **The browser, before the calc is compiled for it: empty text.** A text field whose rule refuses `""` is drawn `required`, from the compiler running the rule once (`docs/proposals/a-forms-labels-and-required-fields.md`, Part 2).

## Slices

1. **Syntax, checking and the interpreter.** `where <calc>` and `else "<message>"` on a calc rule; the checker's rules; enforcement on construction, assignment and parameters; messages in the run's errors. The compiler evaluates constants against the rule for free, through Phase 3. Two refusals keep the guarantee whole until the later slices: a native build of a program with a calc refinement is refused by name, and **decoding a value of a type with a calc rule is refused**, naming the field and the rule, because the decoders check with no interpreter at hand. Nothing is ever decoded unchecked. `else` on the range forms arrives with slice 2. *Built 2026-12-21: `else "<message>"` follows every built-in rule, joined or not (`between`, a decimal `between`, `len_between`, `not_blank`, `at_most_places`), on the interpreter and in native code, on `corvid serve` and a built server; see `dev-log/2026-12-21-a-built-in-rule-says-the-authors-words.md`.*
2. **Everything decoded, on the interpreter.** Request bodies, forms, action inputs, tool arguments, model replies and table rows, with the message in the `400`, the tool error and the failure page.
3. **The contract and the assistant.** Rule name and message in the application contract, OpenAPI, the tool description and the generated clients.
4. **Native code.** Construction, and the typed decoder calling the compiled calc. The refusal from slice 1 goes.
5. **The browser.** The calc compiled for the web, wired by `form_for`.
6. **The proof.** A tour demo in which changing `valid_sku` changes the form, the API, the assistant's tool and the table at once, with a test for each tier, and the catalog entries the invention contract asks for.

Each slice is a pull request with its tests. After each one the reference states which tiers enforce a calc refinement and which refuse it.

## Native code, in detail (slice 4, planned 2026-12-18)

A native build must refuse exactly the values the interpreter refuses, with the same words, and must stop a rule that loops or recurses where the interpreter stops it. Otherwise a crafted value would hang a built server that `corvid serve` answers.

- **The rule runs as compiled code.** A rule calc is compiled like any calc. Where a record or variant is built, or a field assigned, the code calls it on the value and, when it answers `false`, stops with the interpreter's `RuleRefused` sentence: `` `Order.sku`: Use the format SKU-123456 (this value is "x", which `valid_sku` refuses) ``, or `` `Order.sku` must satisfy `valid_sku`, and this value does not: "x" `` without a message. The value is shown as its public JSON, as the interpreter shows it.
- **The same budget, counted the same way: rounds.** A rule gets 1,000,000 rounds and 16 nested calls on both engines. A round is one function body entered (a calc, a lambda, a calc passed as a value) or one pass of a loop (each item of a `for`, each entry into a `while` body). A call to a calc also counts toward the nesting. Functions the compiler makes for itself (a lifted match arm, a generated loop for `map`) are not the program's and count nothing, so both engines count the program as written. A rule that runs out stops with the interpreter's sentence: `` `Order.sku`: the rule `valid_sku` did not finish for this value: it needs more than 1000000 steps, or nests more than 16 calls ``. Code outside every rule tests one word and goes on.
  - *Why rounds, decided by the owner 2026-12-18.* The interpreter used to count one step per expression. Native code rewrites a calc's expressions before it compiles them (`?` split into temporaries, lambdas and list helpers lifted into functions, `+=` on a decimal rewritten), so an expression count could only match by compensating for every rewrite, and would drift with each change to the compiler. Rounds are what both engines run alike. The one answer this changes under `corvid serve`: a rule that evaluated more than 1,000,000 expressions in fewer than 1,000,000 rounds was stopped and now finishes. The compiler's own evaluation of constants keeps counting expressions; only a rule's budget changes.
  - *Alternatives.* Counting expressions exactly (above). Refusing at build any rule the compiler cannot prove finishes quickly: it keeps serve's answers but makes the native build accept fewer programs than the interpreter.
- **Decoding.** The decode plan names each calc-refined field's rule by its position in a table of compiled rules the program carries. The runtime's typed decoder calls the compiled rule on each decoded value, inside the same budget, and a refusal is the same `400` entry the interpreter's walk gives: `path`, `message`, `found`, `rule`.
- **Alternatives.** Running the calc through an interpreter inside the built program would carry the interpreter into every native binary, which a built program does not do. Counting time instead of steps would make the answer depend on the machine. Leaving the budget out would let one request hang a built server.

Steps, each its own pull request: (a) construction and assignment, with the budget, and a parity test over slice 1's cases; (b) decoding, with the parity test over slice 2's cases; then the native refusal goes.

- [x] (a) Done 2026-12-18. A built program runs a rule where a record or variant is built and where a field is assigned, counting rounds as the interpreter now does (`crates/corvid-driver/tests/calc_rules_native.rs`). The native refusal narrowed to what step (b) builds: a program that decodes a type holding a calc rule (an agent's parameter, a tool's or a prompt's answer, a table row, `json.decode`) is refused by the rule's name (`crates/corvid-driver/src/native_decoded_rules.rs`). The decode plan now carries a calc rule by name and message, so encoding such a value needs nothing, and the runtime's decoder still refuses every value of the field. Two things changed to make both engines agree: native code checks every field once all of a constructor's arguments have their values, as the interpreter does; and the interpreter no longer reruns rules on the fields a spread copies, which already hold them, as native code never did.
- [ ] (b) The typed decoder calls the compiled rule, and the narrowing above goes. In detail, planned 2026-12-18:
  - **The program carries its rules.** For each rule calc the compiler writes a small entry, `(value bits) -> 0 or 1`, which takes the value as the runtime holds it (a pointer, an integer, a float's bits), gives the calc the reference it takes (a parameter it owns gets one of its own), and returns the answer. A table of `(definition, entry)` pairs is handed to the runtime when the program starts, as its tables and models are. The decode plan already names each rule's definition (`"def"`), so the runtime finds the entry from the plan alone.
  - **One walk finds the fields.** `corvid_public_json::for_each_calc_field` walks a decoded value by its type, through records, variants, lists, maps, options, results and grounded values, and gives each calc-refined field with its place named as the decoder names places (`lines[1].sku`, `fields[0]`, `ok`). It reads the value through `ValueReader`, which both engines already implement for encoding. The interpreter's own walk reads values without their types, so it stays for now. A test runs both walks on the same values and holds their places and order equal, so neither can drift. Moving the interpreter onto the shared walk is a follow-up: it needs each caller to pass the value's type.
  - **Each place answers as the interpreter does.** The runtime decodes, leaving rules to itself (`leaving_calc_rules_to_the_caller`), then runs each rule under the budget. A refused value gives that place's own answer, the one `corvid serve` gives: the `400` with `refused` entries (`path`, `message`, `found`, `rule`) for a route's body, query and form, and an action's input; `Err(JsonError)` for `json.decode`; the failure a tool's result or a model's reply gives; the stop for a table row.
  - [x] (b1) Done 2026-12-18. A built server's route runner decodes a route's query, form and body, and an action's input, with the rules left to it, walks the value by its type (`corvid_public_json::for_each_calc_field`) and runs each rule through the program's compiled entry under the rule's budget. The refusal body is one function both servers call (`corvid_public_json::calc_rule_answers`). A rule that does not finish is answered as `corvid serve` answers it: `500 rule_not_checked` on a route, the action's own `400` on an action. The narrowing lifts for route handlers and actions; a job's argument stays refused by both engines' decoders alike. `crates/corvid-cli/tests/native_route_calc_rules.rs` compares 22 requests on both servers.
  - [x] (b2, first part) Done 2026-12-19. Found while building it: no engine runs a calc rule where `from_json` or a table's read decodes a value; both refuse every value of such a field. Running the rule there would change what a program gets under `corvid serve`, which this work may not do, so it is filed on the backend roadmap. What this part does instead: where both engines already refuse alike, native code is no longer refused. `from_json` matched word for word; a stored row did not (native code left out "which the calc has not checked here"), and now takes the same sentence from `corvid_public_json::calc_rule_unchecked`. A tool's or a model's answer and a job's argument remain to compare.
  - [x] (b2, second part) Done 2026-12-19. A tool's and a model's answer are refused alike on both engines, with the decoder's one sentence, so they no longer stop a native build (`crates/corvid-driver/tests/a_calc_checked_answer_is_refused_alike.rs`). Running the rule there would change what a program gets under `corvid serve`; it is on the backend roadmap with `from_json` and a table's row.
  - [x] (b2, third part) Done 2026-12-19. A job's argument is refused alike by the interpreter's job executor and a built job runner (`crates/corvid-driver/tests/a_jobs_calc_checked_argument_is_refused_alike.rs`), so the native refusal for a decoded calc rule is gone, with `native_decoded_rules.rs`. A tester's server build of `agent issue(new: NewPermit)`, a helper the route calls, was refused by it, pointing at the file's first line. What remains of step (b) is running the rule on those decoded values, on both engines.
  - **Pull requests.** (b1) the entries, the table, the walk and its sync test, with a route's and an action's input in a built server, compared with `corvid serve` in `native_routes`; the narrowing lifts for agent parameters. (b2) `json.decode`, a tool's result, a model's reply, a table row and a job's arguments, each with its comparison; then the narrowing goes.

## Composition with the guarantees

- **Effects and cost.** A rule calc has none.
- **Replay.** A rule's result follows from recorded values, so nothing new is recorded.
- **Provenance.** A check reads a value and does not change it.
- **Approval and budgets.** Unaffected: a refused value never reaches the action.
- **No hidden default.** A tier that cannot run a rule refuses the program. The message is the author's or the stated default, never silence.

## Three tiers

This slice is the three-tier principle in one line of source: the backend's rule is the form's rule and the assistant's rule, from one definition, and the compiler can show every place a change to `valid_sku` reaches.

## Tests, by slice

1. The grammar forms; a calc of the wrong shape refused (wrong parameter type, not `Bool`, not a calc, more than one parameter); a refused value in construction, assignment and a parameter, with the author's message and with the default; a constant refused at compile time; the native refusal.
2. A refused value in a JSON body, a form, an action input, a tool call and a model reply, each naming the field with the message; an accepted one passes; a nested record and a list of records are walked.
3. The contract, OpenAPI and tool description carry the message; a generated client surfaces it.
4. The interpreter's tests of slices 1 and 2 as parity tests on native code.
5. A page refuses a value before submit with the same message, and the server still refuses it when the page is bypassed.
6. The tour demo's test per tier.
