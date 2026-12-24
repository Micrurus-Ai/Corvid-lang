# Corvid documentation

Corvid is a general-purpose language for building a whole application,
interface, backend, database and AI, in one language. A person and an AI
assistant use the application through the same typed actions. Effects,
approval, replay and budgets are what make it safe to hand those actions
to an assistant.

New here? Start with the [README](../README.md), then the
[quickstart](book/02-quickstart.md) and
[your first application](book/21-your-first-app.md).

This page lists what a person building with Corvid reads first. The
project's own records, kept by the people who build Corvid, are under one
heading [at the end](#the-projects-own-records).

## Start here

- [Install](book/01-install.md)
- [Quickstart](book/02-quickstart.md): a first program in five minutes.
- [Your first application](book/21-your-first-app.md): a page with a form, sign-in, an approval and a test, in one file.
- [What works today](reference/what-works-today.md): what runs, where, and what is not built yet.
- [What may change, and how you will be told](stability.md)

## [The Corvid Book](book/): learn the language in order

1. [Why Corvid](book/00-why-corvid.md)
2. [Install](book/01-install.md)
3. [Quickstart](book/02-quickstart.md)
4. [Your first application](book/21-your-first-app.md)
5. [Tutorial: build a refund agent](book/03-tutorial-refund-agent.md)
6. [Syntax basics](book/04-syntax.md)
7. [Types](book/05-types.md)
8. [Modules and imports](book/06-modules.md)
9. [Effects](book/07-effects.md)
10. [Approve](book/08-approve.md)
11. [Grounded](book/09-grounded.md)
12. [Agents](book/10-agents.md)
13. [Prompts](book/11-prompts.md)
14. [Errors and Result](book/12-errors.md)
15. [Pattern matching](book/13-pattern-matching.md)
16. [Project layout](book/14-project-layout.md)
17. [Testing](book/15-testing.md)
18. [Building and targets](book/16-building.md)
19. [Replay](book/17-replay.md)
20. [Talking to the outside world](book/18-talking-to-the-outside-world.md)
21. [Browser views](book/19-browser-views.md)
22. [Tables](book/20-tables.md)

## [Guides](guides/): how to do one thing

- [Backend](guides/backend.md): a server, its routes and middleware.
- [Persistence](guides/persistence.md): stored data, migrations, the audit log.
- [Jobs and schedules](guides/jobs.md): work that runs later, retries, schedules.
- [Sign-in and approvals](guides/auth.md)
- [Observability](guides/observability.md): traces, lineage, redaction.
- [Connectors](guides/connectors.md): Gmail, Slack, Microsoft 365 and others.
- [Skills, MCP and connectors for an agent](guides/capabilities.md)
- [The WASM target](guides/wasm.md): the browser and the edge.
- [Python, TypeScript and AI assistants](guides/other-languages.md): call them from Corvid, and use your app from them.
- [Calling Python](guides/ffi-python.md)
- [Calling Corvid from C or Rust](guides/ffi-c-rust.md)
- [Editors](guides/editor-and-lsp.md): VS Code, Neovim, JetBrains.
- [Debugging](guides/debugging.md): common errors and how to fix them.
- [Performance](guides/performance.md)
- [Running Corvid in production](developer-production-guide.md), with the [production checklist](operations/production-checklist.md) and [signed builds and receipts](operations/receipts-and-signing.md).
- [Coming from Python](migration/from-python.md)

## [Recipes](recipes/): small patterns to copy

Answers with citations, a typed decision from a model, a dangerous
tool behind approval, a rule of your own on a field, and rows stored
without losing someone else's change. Each one is compiled by a test.

## [Reference](reference/): look something up

- [Functions](reference/functions.md), with [usage notes and examples](reference/function-usage.md).
- [Error codes](reference/errors.md)
- [Commands](reference/cli.md): every `corvid` command.
- [Standard library](reference/stdlib/), with its [connectors](reference/stdlib/connectors/).
- [Tables](reference/tables.md)
- [Exact decimals](reference/decimal.md)
- [Text and encoding](reference/text-and-encoding.md)
- [Cryptography](reference/cryptography.md)
- [Action runs](reference/action-runs.md)
- [Recorded answers](reference/recorded-answers.md)
- [Local models](reference/local-models.md)
- [Evaluations in the build](reference/evals.md)
- [The agent graph](reference/agent-graph.md): `corvid graph`.
- [Package imports](reference/package-imports.md)
- [Exported ABI](reference/exported-abi.md)
- [Grammar](reference/grammar.md) and [lexer rules](reference/lexer-rules.md)
- [Core semantics](reference/core-semantics.md)
- [What the compiler guarantees](reference/guarantees.md)
- [Feature catalog](reference/invention-catalog.md), its [proof matrix](reference/inventions.md) and a [short tour](reference/inventions-tour.md).
- [Reference applications](reference/reference-apps.md)

## What Corvid is for

- [Applications people and AI can operate together](ai-operated-apps.md)
- [Beyond LangChain, LangGraph, LangSmith and LlamaIndex](langchain-parity.md)
- [Machine learning, deep learning and vision](ml-ecosystem.md)

## Security and stability

- [Security model](security/model.md), with a [shorter overview](security/model-overview.md).
- [What may change, and how you will be told](stability.md)
- [Release notes](releases/)

## [Help](help/)

- [Questions people ask](help/faq.md)
- [Glossary](help/glossary.md)

## The project's own records

These pages are kept by and for the people who build Corvid. Nothing here
is needed to build an application with it.

- **Where the work stands:** the [roadmap](../ROADMAP.md), the [launch plan](launch/launch-plan.md), the [market-readiness list](launch/market-readiness.md), the [backend and AI roadmap](backend-ai-roadmap.md), the [frontend roadmap](frontend-roadmap.md), and the [detailed record](roadmap/detailed-record.md) of everything before 2026-12-15.
- **Design:** [proposals](proposals/), and [internals](internals/): the [effect specification](internals/effect-spec/), the [bundle format](internals/bundle-format.md), the [WASM ABI](internals/wasm-abi.md), [host compliance](internals/host-compliance.md), [testing primitives](internals/testing-primitives.md) and the [package manager's scope](internals/package-manager-scope.md).
- **Releasing and maintaining:** the [release policy](release-policy.md), the [maintainer runbooks](maintainer-runbooks.md), [CI](operations/ci.md), [observability conformance](operations/observability-conformance.md), the [stability contract](security/stability-contract.md) and [upgrade migrations](meta/upgrade-migrations.md).
- **Claims and their proof:** [front-page claims](launch/front-page-claims.md), the [claim inventory](claim-inventory.md) and the [claim audit's data](meta/launch-claim-audit.md).
- **Earlier launch work:** the [beta program](beta-program.md), the [launch rehearsal](launch-rehearsal.md), the [earlier market-readiness brief](phase-43-market-readiness.md), the [external trial packets](external-trials/), the [demo script](meta/v1.0-demo-script.md), [AI benchmarks](meta/ai-benchmarks.md) and the [reference applications' launch status](meta/reference-apps-launch-status.md).
- **Working notes:** [project conventions](meta/conventions.md), the rest of [meta](meta/), [development records by phase](phases/) and the [archive](archive/).
