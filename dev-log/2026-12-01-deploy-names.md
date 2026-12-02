# 2026-12-01: A generated deployment builds and applies as written

**What was wrong:**
- **Names with `_` were refused.** `corvid deploy compose|paas|k8s|systemd|package` and `corvid ship` named the deployment after the app folder, verbatim. Kubernetes and Fly refuse `_` in names, so every reference app's generated manifests were refused as written (`customer_support_agent`).
- **`.` was not a name.** `corvid deploy compose .` named nothing, because it took the name from `.` itself.
- **A missing `corvid.toml` stopped the build.** The Dockerfile always copied `corvid.toml`, so an app that declares its models in source and has no such file, as every reference app does, failed `docker build` at that line.

Found 2026-12-01 by the runbook audits.

**What shipped:**
- **One derivation:** `deploy_cmd::app_name_of` replaces seven copies of the same five lines (compose, k8s, paas, systemd, package, tailor and ship's plan), extracted first in a pure refactor commit.
- **A DNS-1123 label:** it resolves `.` to the directory it names and writes the name as a label: lowercase letters, digits and `-`, at most 63 characters. A folder with no letter or digit is refused by name.
- **An optional `corvid.toml`:** the Dockerfile copies it only when the app has one, like `tools.py`, `migrations/`, `evals/` and `traces/`.

**Decision:** `_` and other characters become `-` instead of being refused. The folder name is the developer's own and is often a Rust- or Python-style identifier. Refusing it would make every such app rename its folder to deploy, and the mapping is plain to read in the output.

**Tests:** `deploy_cmd::app_name_tests`, the updated Dockerfile copy tests, and the reference-app deploy tests, which now expect `personal-executive-agent`.
