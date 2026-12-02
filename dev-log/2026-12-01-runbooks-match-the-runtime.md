# 2026-12-01: The reference apps' runbooks say only what the runtime does

**What shipped.**
- **Five runbooks audited and rewritten:** customer support, code maintenance, finance operations, personal executive and personal knowledge, each about 1,460 lines before. Every concrete claim was checked against the code: commands, flags, environment variables, endpoints, exit behavior, counts, retries, event kinds and file names.
  - A kept claim an operator acts on now cites the code or test that makes it true.
  - Invented content was corrected to what the runtime does, or removed.
  - Across the five runbooks, roughly 170 claims were kept with a citation, 250 rewritten and 215 removed.
- **The template runbook,** corrected by hand. `/healthz` and `/readyz` answer a bare `200`; `/routes` does not exist; freezing writes is `corvid serve --mode mock`, not `CORVID_CONNECTOR_MODE`.
- **A guard test:** `deploy_manifests::runbooks_name_only_variables_the_runtime_reads_and_commands_that_exist` fails on a runbook that names a `CORVID_*` variable no runtime reads, or a `corvid` command that is not one (each is checked with `corvid <command> --help`).
- **`corvid serve --listen` help** no longer claims serve honours `CORVID_HOST`/`CORVID_PORT`; only a `--target=server` binary reads them.

**The most common false claims:**
- A boot sequence `corvid serve` does not run: a malformed-variable exit, a five-attempt database backoff, migrations at start, OTLP and `/metrics`.
- About a dozen `CORVID_*` variables nothing reads.
- Commands that do not exist: `seeds load`, `tenants`, `connectors token`, `auth role grant`, `approvals list`.
- Prometheus metrics and alert tables Corvid does not ship.
- Five retries with jitter; the scheduler retries three times, with a delay that grows linearly.
- Migration file and table names that did not match the app.
- Approval roles and ceilings taken from data the program returns, not from the `@approval` the server enforces.

**Found and fixed:** a held request ran before its approval's expiry and delegation were checked. Fixed in its own pull request ("Check an approval before its held request runs").

**Found and filed on the roadmap:**
- Nobody can decide a reference app's approvals as shipped.
- The write tools have no implementation.
- Held requests and, by default, the approval queue live only in process memory.
- Generated deploy names contain `_`, and the generated Dockerfile copies a `corvid.toml` that may not exist.
- Adversarial fixtures are only counted, never run.
- The CLI reference documents flags that do not exist.

**Decision.** The guard checks names, not prose: a runbook names only variables and commands that exist.
- A variable some other runtime reads, such as `CORVID_CONNECTOR_MODE` (native builds) or `CORVID_HOST` (a `--target=server` binary), passes, and the runbook says that `serve` does not read it.
- A name that exists nowhere is rewritten in other words, even in a sentence saying it does not exist.
