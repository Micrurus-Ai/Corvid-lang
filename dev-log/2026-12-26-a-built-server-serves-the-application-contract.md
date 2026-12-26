# A built server serves the Application Contract

Readiness item 348, found with 342. The design and the alternatives are in [the proposal](../docs/proposals/a-built-server-serves-the-application-contract.md), the first commit.

## What changed

- **One pricing, in the runtime.** `corvid serve` priced its contract with a closure in `serve_cmd.rs`. It is now `Runtime::price_contract`, which `corvid serve` calls and a built program calls too. Moved without a change, in a commit of its own.
- **A cost plan a built program can carry.** A cost tree holds source spans and names a built program cannot read back. `corvid_types::effects::CostPlan` is the part pricing reads: each step's name, file, kind (branch, loop and its count, tool and its declared cost), model calls and children, and whether the whole is bounded. `CostPlan::of` names every field of the tree and every step kind, so a new one must be decided on there. `cost_bound` now prices a plan, so there is one pricing walk.
- **One place sets a contract's costs.** `corvid_abi::contract_cost::reprice` sets each callable's cost from its plan and the models from the pricing. The compiler's emission records the plans and goes through it, so the contract `corvid serve` emits and the one a built program prices come from one function. `ContractPricing` and `ModelPrices` gained a JSON form, with prices as exact decimal text.
- **A built server prices its contract when it starts.** The build embeds the contract at the source's declared prices with its plan. When the server starts, it runs its runner with `CORVID_CONTRACT_CHECK=1` and the plan on its input, as it already does for each startup check. The runner prices it with its runtime, which holds the program's declared prices, the `corvid.toml` beside it and `CORVID_MODEL`. The server serves what the runner writes. A runner that cannot price it says why, and the server does not start.
- **`generated_at`** is when the contract was made, from `corvid_driver::contract_generated_at` (#1400): at the build for a built server, at the start for `corvid serve`, `SOURCE_DATE_EPOCH` when it is set. #1400 merged first, so this pull request took up its part as agreed with Desktop: the build passes that time, the runner keeps it when it prices the contract, and the two-server test compares the contracts without it and checks each is an RFC 3339 time.

## Decided

Pricing at build time was rejected: a built program started with another `CORVID_MODEL` would charge one price and advertise another. Linking the runtime into the server process was rejected because the runner already has it.

## Found

- **A served contract says it was generated at `"unknown"`.** `corvid serve` reads `CORVID_BUILD_DATE` from its environment, which only the compiler's own build sets. Fixing it changes what `corvid serve` answers, so it is item 354, which Desktop took.
- **A server whose runner cannot run at all no longer starts.** Before, it started and answered each request `500`; now its contract check fails first and it says why. `build_server`'s test that swaps the runner for a script that always fails, to check what a failed request's body leaks, now has that script answer the contract check. I missed this before pushing: that test was not in the set I ran, and CI's built-programs run caught it.
- Desktop's finding from its replay work, that a replay divergence over a changed record type shows its schema and not its name, is filed as item 352 with the next readiness change.

## Tested

- `corvid-cli --test a_built_server_serves_the_application_contract` (1): one program with two priced models, a `corvid.toml` price for one, a prompt that names its model and one that names none. Both servers are started with `CORVID_MODEL=haiku`, then with `sonnet`, and their contracts are compared byte for byte. It also checks that the `corvid.toml` price is the one listed, that the prompt with no model is priced at each default, and that the two defaults give different bounds. With the route taken out of the built server, the test fails on its `404`.
- `corvid-driver --lib cost_plan` (1): the plan of every agent in the 25 examples that declare a budget (278 agents) reads back from its JSON and prices the same under the declared and the measured prices (518 known bounds). This holds the round trip. The values are held by `corvid-types`' cost tests: with the projection's loop count broken, one of them failed.
- `corvid-types` (749), `corvid-abi` (319), `corvid-driver --lib` (319), `corvid-runtime --lib` (1080), the driver's `contract_cost`, `connector_contract_sync` and `exact_money_ir`, `serve_smoke` (35), `a_built_server_serves_its_openapi_document`, `a_built_server_starts_as_corvid_serve_does` (2), `build_server` (5), `cargo check --workspace --all-targets`.

## Not tested

- The refusal to start when the runner cannot price the contract. A build always writes a plan the runner reads, so no program reaches it; it is read, not run.
- A program with imported modules. Their cost plans come from the same tree and carry the module's path, but no test serves one.
- Windows. The startup check writes the plan to the runner's input, as no earlier check did; the cli tests' Windows run will be the first to run it there.
