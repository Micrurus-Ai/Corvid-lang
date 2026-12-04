### The example apps' deploy files come from the generator

Six example apps kept hand-written `deploy/` folders (Compose, Fly, Kubernetes, an `env.example`). SH-1c had removed the variables they set from the generator: `CORVID_DATABASE_URL` and `CORVID_REQUIRE_APPROVALS` are read by nothing, and the files put `CORVID_CONNECTOR_MODE=mock` into the production setup. A reader copying them got that old mock-mode setup. The runbooks described the same files, and one listed five secrets no runtime reads.

**Decided:** delete the folders rather than regenerate them. A committed copy goes stale on the next generator change, and the generator stamps its output with a version tied to the commit. The files a reader needs come from `corvid deploy compose|paas|k8s` for the program as it is, so the examples now say how to generate them.

**Now:**
- **The folders are gone.** Each README and runbook gives the commands and the one-line deploy for Fly, Kubernetes and Compose, and the environment excerpt is the generated `.env.example`.
- **The required "deploy manifests are well-formed" job** builds `corvid`, generates every app's files, and runs `docker compose config` (with a placeholder for each variable the file requires) and a `fly.toml` parse with its `/healthz` check, on what the generator emits.
- **`deploy_manifests.rs`** generates the files for each reference app and checks that the image and the Kubernetes deployment serve the app's entry point.
- **A guard:** `committed_examples_set_no_variable_the_runtime_does_not_read` refuses a `CORVID_` variable in any committed example's environment, Compose, Fly, Kubernetes or Docker file that no non-test source reads. It counts only code the runtime runs, since a test that names a variable to prove it absent is not reading it, and it checks itself against the two invented names.

**Found:**
- `CORVID_CONNECTOR_MODE` is read, by the native runtime (`ffi_bridge/tokio_handle.rs`), so the guard rightly allows it; the roadmap item had called it invented.
- The runbooks describe boot steps and checks that need checking against the runtime; filed.

**Proof:** `deploy_manifests.rs`'s four tests pass, including the generated-files check and the variable guard.
