# 2026-12-01: `corvid auth` and `corvid approvals` act on serve's own stores (operator role grants OG-3)

**What was wrong.** Every `corvid auth` and `corvid approvals` command defaulted to `target/auth.db` or `target/approvals.db`. `corvid serve` keeps its stores in `CORVID_SERVE_DATA_DIR` as `auth.sqlite` and `approvals.sqlite`. With the defaults:
- `corvid approvals queue` showed an empty queue while real approvals waited;
- an API key issued with `corvid auth keys issue` landed in a file serve never opens.

The defaults were a silent wrong choice on the path an operator uses to decide approvals.

**What shipped.**
- **`auth_cmd::store::store_path`** decides which file each command opens. A file named with `--auth-state` or `--approvals-state` wins. Otherwise the command uses serve's store in `CORVID_SERVE_DATA_DIR`, through the same path functions serve uses (`serve_auth::context::auth_store_in`, `serve_cmd::approval_store_in`). With neither, the command refuses and names both, and creates nothing.
- **All fifteen store flags** across `auth migrate`, `auth keys` and the ten `approvals` commands are now optional, and dispatch resolves them through that one function. `corvid auth grant` and its siblings share the data-directory lookup.
- **Docs:** the `corvid auth` help text, the CLI reference and the personal knowledge runbook no longer describe the `target/` defaults.
- **Test:** `auth_cmd::the_commands_use_serves_stores_or_refuse`. With nothing named, `approvals queue` refuses and creates no `target/`. With `CORVID_SERVE_DATA_DIR` set, `auth migrate` creates serve's own two stores.

**Decision.** Refuse rather than keep a default. A default path that serve never reads is a hidden policy: the operator believes they saw the queue. Naming a file stays possible for an operator who keeps stores elsewhere.
