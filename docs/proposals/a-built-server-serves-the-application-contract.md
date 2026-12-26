# A built server serves the Application Contract at `/.well-known/corvid`

Status: built 2026-12-26. Market-readiness item 348. Both slices are built.

## What is missing

Under `corvid serve`, `GET /.well-known/corvid` answers the Application Contract: every action, route, prompt and type the program declares, with who may call each, what each can cost and which a person or an assistant may use. A coding assistant, a generated client or an outside AI reads a deployed app through it.

A built server answers `404` there. Since #1389 it serves `/openapi.json`, which is made from the same contract, but not the contract itself. So an assistant pointed at a deployed app finds the HTTP surface but not the facts that make it safe to use: the effects, the approvals, the cost bounds, which actions an assistant may call. The organizing principle, that the app and the AI can always see each other, stops at the built server.

## Why the two cannot simply share bytes today

`corvid serve` builds the contract when it starts, and two parts of it are the running server's, not the source's:

1. **Prices.** Each callable's `cost.bound_usd` is the compiler's token and call bounds (`corvid_types::effects::CostEstimate`) priced with the runtime's effective prices (`corvid_abi::contract_cost::ContractPricing`): `corvid.toml`'s override and the default model, which is `CORVID_MODEL` when the server starts. The `models` list shows those prices and where each came from. The pricing is a closure in `serve_cmd.rs`, so only `corvid serve` can do it.
2. **`generated_at`.** `corvid serve` reads `CORVID_BUILD_DATE` from its environment when it starts. That variable is set while the `corvid` binary itself is compiled (`corvid-cli/build.rs`, read there with `env!`) and is almost never set where a server runs, so the served contract says `"unknown"`. That is a weakness of its own, filed as market-readiness 354 for whoever owns `corvid serve`, because fixing it changes what `corvid serve` answers.

A built program reads the same `corvid.toml`, which the build puts beside it, and the same `CORVID_MODEL` when it starts. So a contract priced while building would be wrong as soon as the operator starts it with another default model.

## The design

The contract is priced where the prices are known: by the runtime, when the server starts, on both servers, through one function.

- **One pricing function, in the runtime.** The closure in `serve_cmd.rs` moves into `corvid-runtime` as `Runtime::price_contract(&self, &mut ContractPricing)`. `corvid serve` calls it. A built program calls it too, because it links the same runtime.
- **The build keeps what pricing needs.** `corvid build --target=server` writes, beside the program, the contract emitted with the source's declared prices, the declared `ContractPricing`, and each callable's cost plan, as one JSON document (`contract_plan.json`, embedded in the built server like the OpenAPI document). A cost plan (`corvid_types::effects::CostPlan`) is the part of the compiler's cost tree that pricing reads: each step's name, file, kind (branch, loop and its count, tool and its declared cost), model calls and children, and whether the whole is bounded. The full tree is not serializable (it holds spans and `&'static str` names) and carries what pricing never reads. `cost_bound` is rewritten to price a plan, and the plan is made from the tree, so there is one pricing walk, not two.
- **One function prices a contract.** `corvid_abi::contract_cost::reprice(contract, plans, pricing)` sets each callable's `cost` from its plan and sets `models` from the pricing. Emission itself fills costs through it, so `corvid serve`'s contract comes from the same function a built program calls, and the two cannot price differently.
- **The built server asks its program once, when it starts.** It already runs its program at start with an environment variable for each check it must make before taking a request (`CORVID_READY_CHECK`, `CORVID_WEBHOOKS_CHECK` and others). A new `CORVID_CONTRACT_CHECK` hands the program the plan. The program prices it with its runtime and writes the contract to standard output. The server keeps the bytes and answers `GET /.well-known/corvid` with them. If the program cannot price it, the server refuses to start and says why: it never serves a contract priced with prices it will not charge.
- **`generated_at` follows `corvid serve`'s rule**, read from one function both servers call. As first written that rule was `CORVID_BUILD_DATE`, else `"unknown"`; item 354 (#1400) made it when the contract was made from the source (`corvid_driver::contract_generated_at`), and a built server stamps it at its build.

A test builds a program with a priced prompt and a `corvid.toml` price, starts `corvid serve` and the built server with the same `CORVID_MODEL`, and compares the two contracts byte for byte. It then starts both with another `CORVID_MODEL` and checks that both changed alike.

## The three tiers

- **Backend:** the contract is the backend's own description of itself. Serving it from the built server means a deployed app describes itself as it does in development.
- **Interface:** a generated client reads its forms, validation and upload rules from the contract. Today it must be generated from `corvid serve`; afterwards it can be generated from the deployed app it will talk to.
- **AI:** an assistant reads which actions it may call, at what cost, and which need a person, from the deployed app. That is the defining advantage reaching production. Nothing new is exposed: the contract lists only what the source declares, as it does today.

## Alternatives considered

- **Price at build time.** Simplest, but a built program started with another `CORVID_MODEL` would charge one price and advertise another. Rejected: the contract would lie.
- **Serve the contract from the server process without asking the program.** The server is a small axum process that does not link the runtime, so it cannot price. Linking the runtime into it would duplicate what the program already has. Rejected.
- **Drop prices from the served contract.** Removes the mismatch by removing information an assistant uses to decide whether a call is affordable. Rejected: it narrows by degrading.
- **Put token bounds in the public contract and let clients price.** Moves a consequential computation to every client, each with its own copy. Rejected under single source of truth.

## Stability

The contract's shape does not change. `contract_plan.json` is a build artifact read only by the program built with it. No answer under `corvid serve` changes: its contract is emitted and priced through the shared functions with the same result, held by its existing contract tests. A built server answers a path that was `404`, which [stability](../stability.md) treats as an addition.

## Slices

1. Move the pricing closure into `Runtime::price_contract`; add `CostPlan` with `cost_bound` pricing it, and `contract_cost::reprice`, which emission uses. No answer under `corvid serve` changes; its contract tests and the cost tests hold that.
2. The build writes the plan; the program answers `CORVID_CONTRACT_CHECK`; the built server serves the contract and refuses to start when it cannot price it. The both-servers test above.

## Out of scope

- Signing the contract. Item for later if an outside AI needs to verify which deployment it reads.
- A contract that changes while the server runs. Prices are read once, when the server starts, as `corvid serve` does today.
