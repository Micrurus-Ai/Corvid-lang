# One-command deployment: `corvid ship` (B43, launch track step 3)

**Status:** proposal, 2026-11-28. A CLI command, no shared grammar. The owner decided the target on 2026-11-28: a provider-neutral core, Fly.io first.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** [launch track](../backend-ai-roadmap.md#launch-track-decided-by-the-owner-2026-11-28) step 3.

## The problem

A developer who has built a Corvid app on their laptop has to learn Docker, a host's CLI, secrets management and database setup before anyone else can use it. Each is a place to stop. The pieces exist in Corvid already: `corvid deploy package | compose | paas | k8s | systemd` writes the files, all from one resolved deployment shape, and `corvid deploy tailor` reads the compiled program for recommendations. Nothing yet takes the developer from "it works here" to "it has a URL".

## The design

```text
$ corvid ship
Corvid will deploy `notes` to Fly.io as `notes-7f3a`:
  image      corvid-notes:1f7ae021 (built from this checkout, signed)
  database   one Postgres (the program declares `database notes: engine: postgres`)
  secrets    ANTHROPIC_API_KEY, NOTES_DATA_KEY  (read by the program; both set in this shell)
  traces     kept 720 hours at /data/traces  (the program's `traces:`)
  health     GET /healthz
Who may reach it?  [1] anyone with the URL  [2] only signed-in people (the program has `identity users`)
> 1
Deploy? This publishes the app. [y/N] y
...
Deployed: https://notes-7f3a.fly.dev  (deploy 3, `corvid ship --rollback` returns to deploy 2)
```

- **One image, any host.** `corvid ship` builds the same reproducible, signed container image `corvid deploy package` already produces. `--image-only` stops there and prints the image, for a host Corvid has no adapter for.
- **Derived, never configured by hand.** The compiled program already knows:
  - every secret it reads: `secret(...)`, a database's data key, a webhook's secret, a connector's credential;
  - its databases and their migrations;
  - its `traces:` location and retention;
  - its health routes;
  - whether it has an `identity` block.

  `corvid ship` reads these from the program through the same resolved deployment shape the existing deploy files use. The plan it prints is the program's own requirements, not a template.
- **Consequential choices are asked, never assumed.** Who may reach the app is a question with no default. So is the app's name on its first deploy. A database that holds data is created only after it is listed in the plan and confirmed.
- **Refusal before publishing.** A secret the program reads but the shell does not hold, a migration that would drop data, or a missing `traces:` stops the ship. So does a project that answers model calls from recorded answers (`[models] answers = "recorded"`, B21), unless the plan lists it and the developer confirms: a public app must never serve canned answers by accident. The error names what is missing, before anything is uploaded. Secrets are sent to the host's secret store, never baked into the image, and never printed.
- **Recorded and reversible.** Each ship is recorded locally in `target/ship/` as the image digest, the plan and the time. `corvid ship --rollback` redeploys the previous image.
- **Adapters.** The core is provider-neutral; a host is an adapter that turns the plan into that host's calls. Fly.io is first, through `flyctl`, and uses the Fly config `corvid deploy paas` already writes. Render and Cloud Run follow as further adapters. A host's account and its bill are the developer's own; Corvid hosts nothing.

## Three tiers

- **Backend:** the deployment is a projection of the compiled program, so it cannot drift from what the program needs.
- **Frontend:** a served app's pages and assets ship in the same image, and its browser bundle is built as part of it.
- **AI:** an app's assistants and declared actions are live at the URL, so outside assistants (B26) and the app's own reach it, with every guarantee the program declares.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Docker image only | Stops halfway: hosting, secrets, a database and a URL are still the developer's problem. Kept as `--image-only`. |
| Hard-code Fly.io | Every later host would be a rewrite, and the logic would tie Corvid to one company. |
| A Corvid-hosted cloud | A billed service and an owner decision; not needed to reach "it has a URL". |
| Configuration in `corvid.toml` | It would repeat what the program already declares, and the two would drift. |

## Slices

- [ ] SH-1. The plan: derive the deployment from the program (secrets, databases, traces, health, identity), print it, ask who may reach the app, refuse a missing secret, and build the signed image. `--image-only` and a dry run (`--plan`).
- [ ] SH-2. The Fly.io adapter through `flyctl`: create or update the app, set secrets in Fly's store, create the Postgres a program declares, deploy the image, and print the URL. Record each deploy, and support `--rollback`.
- [ ] SH-3. Render and Cloud Run adapters.

## Non-scope

- A Corvid-run hosting service.
- Multi-region and autoscaling settings beyond each host's defaults.
