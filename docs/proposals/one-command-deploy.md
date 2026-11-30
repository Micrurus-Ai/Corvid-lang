# One-command deployment: `corvid ship` (B43, launch track step 3)

**Status:** proposal, 2026-11-28. A CLI command, no shared grammar. The owner decided the target on 2026-11-28: a provider-neutral core, Fly.io first.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** [launch track](../backend-ai-roadmap.md#v020-the-launch-launch-track-decided-by-the-owner-2026-11-28) step 3.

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
  - whether it has an `identity` block;
  - whether its evaluations have a committed baseline (`.corvid-evals/`, B49), so the plan shows whether `corvid test` guards the app's AI against regressions.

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

## SH-1 design: one list of what a program needs

Today no one place says what a program needs to run. Each consumer reads its own part, from IR or AST. Mapped 2026-11-28:

| Need | Where it is declared | Read today by |
| --- | --- | --- |
| `secret("NAME")`, `secret_read("NAME")` | a std tool call; the name is `args[0]` when it is a literal | the runtime, at the call |
| Connector credentials | `IrConnector.auth` | `connector_secret_names`; a second copy on AST in the checker |
| Webhook secrets | `IrRoute.verified.secret` | `RouteWebhook::load`, at serve start |
| Database encryption keys | `IrDatabase.encryption_key_secret`, but only reachable through a table that uses it | serve's private `declared_data_keys`, **root module only** |
| Database locations from the environment | `DatabaseLocation::Env` | `declared_databases` (AST, includes imports) |
| `traces:` location from the environment | AST only | `RequestTraces::from_source` |
| OAuth client id and secret | AST only (`identity`) | `client_id_var` and `client_secret_var` in the CLI crate |
| Model provider keys | model names in `IrFile.models` and prompt routes, plus `CORVID_MODEL`; the key comes from each adapter's name prefix | each adapter's `handles()`; the prefix list is copied in `corvid doctor` and again in native wiring |

**The design.** `corvid_driver::program_requirements(path) -> ProgramRequirements` builds one typed list from the module graph, imports included. The graph is used because three of the needs exist only in the AST. Each entry has:
- a name;
- what reads it (`secret call`, `connector github`, `webhook POST /hooks/stripe`, `database notes encryption`, …);
- when it is needed (`at start`, `at first use`, `when answers are live`);
- whether it is required.

A secret name computed at run time (`secret(name)` with a non-literal argument) is listed as **unknown**. `corvid ship` refuses such a program until the name is a literal or declared, because a deploy cannot set a secret nobody can name. The list also carries:
- each database's engine and location;
- the `traces:` choice;
- the identity providers;
- the health routes;
- the answers mode (recorded or live);
- whether `.corvid-evals/` has a committed baseline.

**Every consumer reads that one list.** These all move onto it:
- `corvid ship --plan`;
- serve's startup checks: encryption keys, webhook secrets and OAuth variables;
- the generated env schema and PaaS secret templates, which today list `CORVID_DATABASE_URL`, a variable nothing reads;
- `corvid doctor`, for the provider key a configured model needs.

The model-to-key mapping becomes one public function beside the adapters, so doctor, the interpreter's wiring and native wiring stop keeping three lists.

**What the three tiers get.** The backend checks a program's needs at compile time, not at first request. The frontend's dev console can show the same list ("this app needs 3 secrets; 1 is not set"). An assistant asked to deploy the app reads typed requirements instead of guessing from the source.

## SH-2 design: the Fly.io adapter

```text
$ corvid ship --to fly --name notes-7f3a --access public
<the plan, as --plan prints it>
This publishes `notes` to Fly.io as `notes-7f3a`, reachable by anyone with the URL. Continue? [y/N] y
  create app notes-7f3a        fly apps create notes-7f3a
  set 2 secrets                fly secrets import --stage   (values read from this shell, sent on stdin)
  deploy                       fly deploy --remote-only --config target/ship/fly.toml
Deployed: https://notes-7f3a.fly.dev
```

- **The host is a stated choice.** `--to fly` names the host. A second host is another `--to` value, never a default.
- **Who may reach it is asked, never assumed.** `--access public` deploys with Fly's public IPs. `--access private` passes `--no-public-ips`, so the app is reachable only on the organization's private network. The first deploy refuses without it, naming both values. Later deploys reuse the recorded choice unless it is stated again.
- **The name is the developer's.** `--name` is required on the first deploy and recorded in `target/ship/fly.json` with the access choice, so later deploys reuse both.
- **Publishing is confirmed.** The command asks before anything is created or uploaded; `--yes` answers for scripts and CI.
- **The plan's refusals stop it first.** Every refusal `--plan` would print stops the deploy before any `fly` command runs.
- **Secrets never leave as arguments.** Their values go to `fly secrets import --stage` on stdin, as `NAME=VALUE` lines, so they never appear in a process list, the output or a log.
- **The files are the deploy package's.** The Dockerfile and `fly.toml` come from the same renderers `corvid deploy paas` uses, written to `target/ship/`.
- **`flyctl` is found on `PATH`, or at `CORVID_FLYCTL`.** Tests point that variable at a stand-in that records each call and its stdin, so no test touches a real account.

### SH-2b in detail: where the data lives

```text
$ LIBRARY_DATABASE=/data/library.sqlite corvid ship --to fly --name shelf-7f3a --access public --region ams --volume-size 1
  ...
This publishes `shelf` to Fly.io as `shelf-7f3a` in `ams`, reachable by anyone with the URL,
with a 1 GB volume `data` at /data for the database `library`. Continue? [y/N] y
  create app shelf-7f3a        fly apps create shelf-7f3a
  create volume data (1 GB)    fly volumes create data --region ams --size 1
  set 1 secret(s)              fly secrets import --stage   (values from this shell, sent on stdin)
  deploy (one machine)         fly deploy --remote-only --ha=false
```

- **Every file the program keeps lives on the volume.** A SQLite database and a `traces:` folder are files. In the container the working directory is the image's `/app`, which every deploy replaces, so a file kept there is lost. Each file location must point under `/data`, where the volume is mounted. A relative path, or a variable whose value is outside `/data`, is refused before any `fly` command runs, naming the fix (`location: env("LIBRARY_DATABASE")`, then `LIBRARY_DATABASE=/data/library.sqlite`).
- **The region is the developer's.** Where the app and its data run is a privacy choice, so `--region` is required on the first deploy and recorded, never `iad` by default. This also corrects SH-2a, which wrote `primary_region = "iad"` into every `fly.toml`.
- **The volume's size is the developer's.** A volume is billed by size, so `--volume-size <GB>` is required when the program keeps files and no volume is recorded. An app that already exists with its own volume says so with `--volume-size existing`. A program that keeps no files gets no volume and no `[[mounts]]`. SH-2a mounted one for every app, and `flyctl` creates a missing mounted volume on deploy, so an app without databases was given a billed volume it never asked for.
- **One machine.** A volume belongs to one machine, and two machines would each hold a different copy of the database, so a deploy with a volume runs `fly deploy --ha=false`. The plan says so.
- **Postgres is the developer's database.** Its location is always `env("NAME")` (the checker requires it, since a connection string holds a password), so its URL is one of the variables the deploy already requires. `corvid ship` does not create a database: Fly's Postgres offerings are billed products with different guarantees, and which one to use is the developer's choice. The plan names the variable and says the database is theirs.
- **The volume is named `data`.** Fly volume names allow only lowercase letters, digits and underscores, so SH-2a's `{app}_data` was invalid for any app name with a hyphen. Volume names are per app, so `data` never collides.

Alternatives considered for SH-2b:

| Alternative | Why not |
| --- | --- |
| Rewrite a relative location to `/data/...` in the container | The deployed program would keep its data somewhere its source does not say, and the local and deployed programs would differ silently. |
| A default region and volume size | Both are consequential (where data lives, what is billed), so each is stated. |
| Create a Fly Postgres for a Postgres database | A billed product chosen for the developer. A later slice can add it as an explicit, confirmed step once the choice between Fly's offerings is made. |
| Let `fly deploy` create the mounted volume | It would pick the size and region itself, without the confirmation. |

**Narrowed, each refused by name:**
- (SH-2b, built.) A program with databases was refused until SH-2b. SQLite needs a Fly volume, or a redeploy loses the data, and Postgres creates a billed database; each needs its own confirmed step.
- `--rollback` is refused until SH-2c. Fly's docs do not document the JSON shape of `fly releases`, so rollback is built after one real call confirms it.

## Slices

- [x] SH-1a. `program_requirements`: the one list above, with tests for each source, imported modules included, and computed secret names reported by agent. Serve's encryption-key check moved onto it, which fixes an imported module's key not being required at start. The OAuth variable rule moved to `corvid_ast` (`ProviderKind::client_id_var`), with a test that every preset reads under its wire name. Model keys are SH-1b.
- [x] SH-1c. **Generated deploy files from the requirements, not invented variables.** Found while building SH-1a:
  - `corvid deploy compose | paas | k8s | systemd` and the env schema set `CORVID_APP_ENV`, `CORVID_TRACE_DIR`, `CORVID_REQUIRE_APPROVALS` and `CORVID_DATABASE_URL`, which nothing reads.
  - The startup-check document tells operators these are required.
  - Every production manifest sets `CORVID_CONNECTOR_MODE=mock`, which the native runtime does read, so a native server deployed from them calls connector mocks in production.
  - Each file instead lists the program's own requirements: its secrets go to the host's secret store, its database locations and its traces location. Connector mode is a value the developer states, never a template's.
  - `deploy_cmd.rs` (2,000 lines: five renderers, the plan and `tailor`) is split by renderer first, per the file-responsibility rule. It fails criteria 1 and 2: unrelated outputs (container package, Compose, PaaS, Kubernetes, systemd) and an unrelated analyzer (`tailor`) in one file. The decomposition, one pure-move commit each, becomes `deploy_cmd/`:
    - `mod.rs`: the facade, the shared `DeploymentPlan`, `relative_path` and `path_for_manifest`;
    - `package.rs`: `run_package`, the Dockerfile, the OCI labels, the env schema, health, migration runner, startup checks, SBOM, attestation and verify docs;
    - `compose.rs`, `paas.rs` (Fly and Render), `k8s.rs` and `systemd.rs`: one renderer each;
    - `tailor.rs`: the recommendation analyzer;
    - `tests.rs`: the 785 lines of tests, past the 300-line limit for inline tests.
- [x] SH-1b. One public model-to-provider-key function beside the adapters, used by doctor, the interpreter's wiring and native wiring. Native's `GOOGLE_API_KEY` and `GEMINI_API_KEY` become the same rule on both tiers.
- [x] SH-1d. Model keys in the requirements. Done 2026-11-30, on the Mac's E1b, which lets a `model` declaration name its provider (`provider: openai`, `name: "gpt-4o-mini"`).
  - Each hosted declared model in a program that calls a model adds its provider's key to the requirements (`VariableReader::ModelProviderKey`), noticed at the first model call. The provider comes from `corvid_runtime::llm::providers::provider_named`, the table the runtime registers adapters from, so the deploy and the runtime agree.
  - The deploy names the provider's first key variable, the one the runtime reads first (`GOOGLE_API_KEY` for Gemini, though `GEMINI_API_KEY` also works when run by hand), so each deploy file names one variable per key.
  - A provider that needs no key (Ollama, a local model file) adds nothing, and nor does a program that calls no model. An `embed()` call counts as calling its model (added 2026-11-30, with the Mac's E1c), so a program that only embeds needs the embedding model's key.
  - So `corvid ship --plan` lists the key, says which model needs it, and refuses an unset key by name, through the same check as every other secret.
  - Not covered: a prompt that reaches a provider by a model id with no declaration (`CORVID_MODEL`, or a `model:` id), which is chosen at run time. Its key is the developer's to set, as before.
  - Proof: `tests/program_requirements.rs` (keys per hosted model, none for Ollama or for a program that calls no model) and `tests/ship_plan.rs` (unset is refused naming the model, set is ready and never printed).
- [x] SH-1. `corvid ship --plan`: the deployment the program needs (its variables, each set or not in this shell, with values never printed; databases, traces, sign-in, connector mode, model answers, evaluation baseline, health) and every refusal before publishing: a variable not set, recorded answers, a computed secret name, an unstated connector mode. `corvid ship` without `--plan` is refused by name until SH-2. Planned at first: derive the deployment from the program (secrets, databases, traces, health, identity), print it, ask who may reach the app, refuse a missing secret, and build the signed image. `--image-only` and a dry run (`--plan`).
- [x] SH-1e. Built 2026-11-29. `corvid ship --image-only [--tag <ref>]` writes the deploy package to `target/ship/package`, builds its Dockerfile with `docker` (or the tool `CORVID_CONTAINER` names, such as `podman`), and signs `image-attestation.dsse.json` with the deploy key. That statement binds the image ID to the SHA-256 of the package's own attestation, so the image can be checked against the package it came from. Nothing is pushed; the developer pushes to their registry. The default tag is the app and the start of its source's SHA-256. Planned at first: build the signed image the deploy package describes, and print its digest, for a host Corvid has no adapter for. The question "who may reach the app" moves to SH-2, where it is asked before publishing.
- [x] SH-2a. The Fly.io adapter for programs without databases: create the app, stage secrets on stdin, deploy with the stated access, record the name and access, print the URL.
- [x] SH-2b. Built 2026-11-29 as [designed above](#sh-2b-in-detail-where-the-data-lives): a stated region and volume size, file locations under `/data`, one machine with a volume, Postgres as the developer's own. Planned at first as: Databases on Fly: a volume for SQLite, mounted where the program's location points, and Fly Postgres for a Postgres database, each listed in the plan and confirmed before it is created.
- [ ] SH-ship-proof. The invention-catalog entry, README row and `corvid tour` demo for `corvid ship`, once a typical app deploys end to end on a real Fly account (the owner's).
- [ ] SH-2c. `corvid ship --rollback`: redeploy the previous release's image, after one real `fly releases --json` call confirms its fields. Planned at first as one slice: The Fly.io adapter through `flyctl`: create or update the app, set secrets in Fly's store, create the Postgres a program declares, deploy the image, and print the URL. Record each deploy, and support `--rollback`.
- [ ] SH-3. Render and Cloud Run adapters.

## Non-scope

- A Corvid-run hosting service.
- Multi-region and autoscaling settings beyond each host's defaults.
