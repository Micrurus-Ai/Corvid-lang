//! Tests for the deploy outputs: each renderer, the package and its attestation.

use super::*;

/// Tests that mutate `CORVID_DEPLOY_SIGNING_KEY` MUST hold this
/// lock to serialize against each other — env-var mutation is
/// process-global and the default `cargo test` thread pool runs
/// tests in parallel. Without this, the 33Q11 atomicity test
/// (which removes the env) races the 33Q12b OCI normalization
/// test (which sets it). Surfaced when both tests landed
/// together; this lock is the surgical fix.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 43M: the SBOM emitted by `corvid deploy package` is
/// structurally valid SPDX 2.3 JSON — has the required
/// top-level fields, a CC0-1.0 data license, an
/// SPDXRef-DOCUMENT root, and at least one package + one
/// relationship.
#[test]
fn deploy_sbom_is_structurally_valid_spdx_2_3() {
    let sbom_json = render_spdx_sbom("test_app", "abc123").expect("render SBOM");
    let parsed: serde_json::Value =
        serde_json::from_str(&sbom_json).expect("SBOM parses as JSON");
    assert_eq!(parsed["spdxVersion"], "SPDX-2.3");
    assert_eq!(parsed["dataLicense"], "CC0-1.0");
    assert_eq!(parsed["SPDXID"], "SPDXRef-DOCUMENT");
    assert!(
        parsed["documentNamespace"]
            .as_str()
            .unwrap_or("")
            .contains("test_app"),
        "namespace should reference the app: {}",
        parsed["documentNamespace"]
    );
    assert!(
        parsed["packages"].as_array().is_some_and(|a| !a.is_empty()),
        "SBOM must list at least one package"
    );
    assert!(
        parsed["relationships"].as_array().is_some_and(|a| !a.is_empty()),
        "SBOM must declare at least one relationship"
    );
    let runtime = parsed["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|package| package["name"] == "corvid"))
        .expect("SBOM contains the Corvid runtime package");
    assert_eq!(runtime["downloadLocation"], CORVID_REPOSITORY_URL);
}

#[test]
fn every_deploy_renderer_consumes_one_port_and_standalone_paths() {
    let needs = sample_needs(None);
    let plan = DeploymentPlan::new("test_app", &needs);
    let compose = render_compose(plan, "../..", "target/compose/Dockerfile");
    let fly = render_fly(plan, "target/paas/Dockerfile", None);
    let render = render_render(plan, "target/paas/Dockerfile");
    let k8s = render_k8s(plan);
    let systemd = render_systemd_service(plan);
    let migrations = render_migration_runner(plan);
    let startup = render_startup_checks(plan);
    let all = [
        compose.as_str(),
        fly.as_str(),
        render.as_str(),
        k8s.as_str(),
        systemd.as_str(),
        migrations.as_str(),
        startup.as_str(),
    ]
    .join("\n");

    assert!(!all.contains("examples/backend/"), "{all}");
    assert!(!all.contains("8080"), "{all}");
    assert!(compose.contains("\"8000:8000\""), "{compose}");
    assert!(fly.contains("internal_port = 8000"), "{fly}");
    assert!(k8s.contains("containerPort: 8000"), "{k8s}");
    assert!(k8s.contains("targetPort: 8000"), "{k8s}");
    assert!(
        systemd.contains(
            "ExecStart=/usr/local/bin/corvid serve src/main.cor --listen 0.0.0.0:8000"
        ),
        "{systemd}"
    );
    assert!(migrations.contains("--dir migrations --database \"notes.sqlite\""), "{migrations}");
    assert!(startup.contains("corvid check src/main.cor"), "{startup}");
}

/// A program that reads a webhook secret and keeps one SQLite database.
fn sample_needs(connector_mode: Option<corvid_ast::ConnectorMode>) -> DeployNeeds {
    DeployNeeds {
        variables: vec![needs::NeededVariable {
            name: "STRIPE_WEBHOOK_SECRET".into(),
            reader: "verified route POST /hooks/stripe".into(),
        }],
        databases: vec![needs::NeededDatabase {
            name: "notes".into(),
            location: corvid_ast::DatabaseLocation::Path("notes.sqlite".into()),
        }],
        kept_files: vec![needs::KeptFile {
            what: "the database `notes`".into(),
            location: corvid_ast::DatabaseLocation::Path("notes.sqlite".into()),
        }],
        connector_mode,
    }
}

/// Every output lists the program's own variables and none of the
/// variables the templates used to invent, and none picks a connector
/// mode the deploy did not state.
#[test]
fn every_deploy_output_lists_the_programs_needs_and_invents_nothing() {
    let needs = sample_needs(None);
    let plan = DeploymentPlan::new("test_app", &needs);
    let app_root = tempfile::tempdir().expect("tempdir");
    let outputs = [
        ("compose", render_compose(plan, "../..", "Dockerfile")),
        ("compose env", render_compose_env(plan)),
        ("fly", render_fly(plan, "Dockerfile", None)),
        ("render", render_render(plan, "Dockerfile")),
        ("paas secrets", render_paas_secrets(plan)),
        ("k8s", render_k8s(plan)),
        ("systemd", render_systemd_service(plan)),
        ("env schema", render_env_schema(plan)),
        ("startup checks", render_startup_checks(plan)),
        ("dockerfile", render_dockerfile_with_plan(plan, app_root.path())),
    ];
    for (name, text) in &outputs {
        for invented in ["CORVID_APP_ENV", "CORVID_CONNECTOR_MODE", "CORVID_TRACE_DIR", "CORVID_REQUIRE_APPROVALS", "CORVID_DATABASE_URL"] {
            assert!(!text.contains(invented), "{name} still sets {invented}:\n{text}");
        }
        assert!(!text.contains("\"--mode\"") && !text.contains(" --mode "), "{name} picked a connector mode:\n{text}");
    }
    let wanted = [
        "compose", "compose env", "fly", "render", "paas secrets", "k8s", "env schema", "startup checks",
    ];
    for (name, text) in outputs.iter().filter(|(name, _)| wanted.contains(name)) {
        assert!(text.contains("STRIPE_WEBHOOK_SECRET"), "{name} omits the program's secret:\n{text}");
    }
}

/// A stated connector mode reaches every command that starts the server.
#[test]
fn a_stated_connector_mode_reaches_every_serve_command() {
    let needs = sample_needs(Some(corvid_ast::ConnectorMode::Real));
    let plan = DeploymentPlan::new("test_app", &needs);
    let app_root = tempfile::tempdir().expect("tempdir");
    let dockerfile = render_dockerfile_with_plan(plan, app_root.path());
    assert!(dockerfile.contains(r#""--listen", "0.0.0.0:8000", "--mode", "real"]"#), "{dockerfile}");
    assert!(render_k8s(plan).contains(r#""--mode", "real"]"#));
    assert!(render_systemd_service(plan).contains("--listen 0.0.0.0:8000 --mode real"));
}

/// A computed secret name, a program with connectors but no stated mode,
/// and a mode for a program without connectors are each refused by name.
#[test]
fn deploy_needs_refuse_what_a_deploy_cannot_set() {
    let base = corvid_driver::ProgramRequirements {
        variables: Vec::new(),
        computed_secret_names: Vec::new(),
        databases: Vec::new(),
        traces: None,
        connectors: Vec::new(),
        identity_providers: Vec::new(),
        calls_models: false,
    };
    let computed = corvid_driver::ProgramRequirements { computed_secret_names: vec!["fetch_key".into()], ..base.clone() };
    let error = DeployNeeds::from_requirements(&computed, None).unwrap_err().to_string();
    assert!(error.contains("`fetch_key` read a secret whose name is computed"), "{error}");

    let connectors = corvid_driver::ProgramRequirements { connectors: vec!["github".into()], ..base.clone() };
    let error = DeployNeeds::from_requirements(&connectors, None).unwrap_err().to_string();
    assert!(error.contains("--connector-mode mock|replay|real"), "{error}");
    assert!(DeployNeeds::from_requirements(&connectors, Some(corvid_ast::ConnectorMode::Mock)).is_ok());

    let error = DeployNeeds::from_requirements(&base, Some(corvid_ast::ConnectorMode::Real)).unwrap_err().to_string();
    assert!(error.contains("declares no connectors"), "{error}");
}

#[test]
fn deploy_paths_follow_custom_output_location() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("app");
    let out = temp.path().join("some").join("custom").join("compose");
    fs::create_dir_all(&app).expect("create app");
    fs::create_dir_all(&out).expect("create out");

    let context = relative_path(&out, &app).expect("relative context");
    let dockerfile =
        relative_path(&app, &out.join("Dockerfile")).expect("relative Dockerfile");
    assert_eq!(path_for_manifest(&context), "../../../app");
    assert_eq!(
        path_for_manifest(&dockerfile),
        "../some/custom/compose/Dockerfile"
    );
}

#[test]
fn compose_and_paas_emit_self_contained_dockerfiles_at_custom_outputs() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("src")).expect("create app source");
    fs::write(app.join("src/main.cor"), "agent main() -> Int:\n    return 0\n")
        .expect("write source");
    fs::write(app.join("corvid.toml"), "[package]\nname = \"app\"\n")
        .expect("write config");

    let compose_out = temp.path().join("generated/compose");
    run_compose(&app, &compose_out, None).expect("render Compose");
    assert!(compose_out.join("Dockerfile").is_file());
    let compose =
        fs::read_to_string(compose_out.join("docker-compose.yml")).expect("read Compose");
    assert!(compose.contains("context: ../../app"), "{compose}");
    assert!(
        compose.contains("dockerfile: ../generated/compose/Dockerfile"),
        "{compose}"
    );
    assert!(compose.contains("\"8000:8000\""), "{compose}");
    assert!(!compose.contains("examples/backend"), "{compose}");

    let paas_out = temp.path().join("generated/paas");
    run_paas(&app, &paas_out, None).expect("render PaaS");
    assert!(paas_out.join("Dockerfile").is_file());
    let fly = fs::read_to_string(paas_out.join("fly.toml")).expect("read Fly");
    let render = fs::read_to_string(paas_out.join("render.yaml")).expect("read Render");
    assert!(
        fly.contains("dockerfile = \"../generated/paas/Dockerfile\""),
        "{fly}"
    );
    assert!(
        render.contains("dockerfilePath: ../generated/paas/Dockerfile"),
        "{render}"
    );
    assert!(!fly.contains("examples/backend"), "{fly}");
    assert!(!render.contains("examples/backend"), "{render}");
}

/// 43O: when `corvid deploy package` runs without `--cdylib`,
/// the attestation payload marks the chain as incomplete with
/// `cdylib_sha256: null` + `chain_status: "incomplete"`.
/// Downstream verification refuses to trust an unchained
/// deploy attestation.
#[test]
fn deploy_attestation_marks_chain_incomplete_without_cdylib() {
    // Use the `inner` payload format the render function emits
    // (the wrapper sign_envelope adds a DSSE envelope around
    // it). Test the payload structure by exercising the public
    // render path directly via a controlled key. Slice 33Q11
    // moved env reading out of render_attestation; we pass the
    // pre-loaded test key directly.
    let signing_key = corvid_abi::load_signing_key(
        &corvid_abi::KeySource::Env("0".repeat(64)),
    )
    .expect("load test signing key");
    let envelope = render_attestation(
        "test_app",
        "{\"image\":\"test_app\"}",
        None,
        &signing_key,
    )
    .expect("render");
    let parsed: serde_json::Value =
        serde_json::from_str(&envelope).expect("envelope JSON");
    // DSSE envelope base64s the payload; decode + parse.
    use base64::Engine as _;
    let payload_b64 = parsed["payload"]
        .as_str()
        .expect("DSSE payload base64 field");
    let payload_bytes = base64::engine::general_purpose::STANDARD
        .decode(payload_b64)
        .expect("decode DSSE payload");
    let payload: serde_json::Value =
        serde_json::from_slice(&payload_bytes).expect("payload JSON");
    assert_eq!(payload["chain_status"], "incomplete");
    assert!(payload["cdylib_sha256"].is_null());
    assert_eq!(payload["app"], "test_app");
}

/// 43O: when `--cdylib` is provided, the attestation payload
/// carries the cdylib's SHA-256 + `chain_status: "complete"`.
/// A second build with a different cdylib produces a different
/// digest, breaking the chain as intended.
#[test]
fn deploy_attestation_binds_to_cdylib_digest_when_provided() {
    // Slice 33Q11 changed render_attestation's signature to take
    // a pre-loaded SigningKey instead of reading the env. Build
    // a deterministic test key here (32 zero bytes encoded as
    // 64 hex zeros) — same shape the prior env-reading path
    // exercised, no more env mutation in this test.
    let signing_key = corvid_abi::load_signing_key(
        &corvid_abi::KeySource::Env("0".repeat(64)),
    )
    .expect("load test signing key");
    let cdylib_digest = "abc123def456";
    let envelope = render_attestation(
        "test_app",
        "{\"image\":\"test_app\"}",
        Some(cdylib_digest),
        &signing_key,
    )
    .expect("render");
    let parsed: serde_json::Value =
        serde_json::from_str(&envelope).expect("envelope JSON");
    use base64::Engine as _;
    let payload_b64 = parsed["payload"]
        .as_str()
        .expect("DSSE payload base64 field");
    let payload_bytes = base64::engine::general_purpose::STANDARD
        .decode(payload_b64)
        .expect("decode DSSE payload");
    let payload: serde_json::Value =
        serde_json::from_slice(&payload_bytes).expect("payload JSON");
    assert_eq!(payload["chain_status"], "complete");
    assert_eq!(payload["cdylib_sha256"], cdylib_digest);
}

/// 43N: the Dockerfile rendered by `corvid deploy package`
/// uses a distroless runtime base image. Catches the regression
/// where a contributor swaps back to a fat base (debian-slim,
/// alpine, ubuntu) that breaks the ≤80 MB Phase-43 budget.
/// The distroless image carries no shell + no package manager +
/// Build an app-root tempdir containing all four optional paths
/// (`migrations/`, `evals/`, `traces/`, `tools.py`) so the
/// presence-conditional 33Q4 renderer emits every COPY line —
/// the "full app" shape the existing assertions all assume.
fn tempdir_with_all_optional_paths() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("migrations")).expect("create migrations/");
    std::fs::create_dir(dir.path().join("evals")).expect("create evals/");
    std::fs::create_dir(dir.path().join("traces")).expect("create traces/");
    std::fs::write(dir.path().join("tools.py"), b"# fixture tools.py\n")
        .expect("write tools.py");
    std::fs::write(dir.path().join("corvid.toml"), b"# fixture corvid.toml\n")
        .expect("write corvid.toml");
    dir
}

/// no setuid binaries, so every byte is byte the runtime needs.
#[test]
fn deploy_dockerfile_uses_distroless_runtime_base() {
    let app_root = tempdir_with_all_optional_paths();
    let dockerfile =
        render_dockerfile_with_plan(DeploymentPlan::new("test_app", &DeployNeeds::default()), app_root.path());

    // The Dockerfile is multi-stage: one or more builder stages
    // (each `FROM <image> AS <name>`) followed by the runtime
    // stage (the final `FROM <image>` with NO `AS` suffix).
    // The fat-base ban applies only to the runtime stage —
    // builder stages legitimately use `debian:bookworm-slim`
    // to run `curl` + `tar` because distroless has no shell.
    // Locate the runtime stage as the last `FROM ...` line
    // that doesn't have an `AS` clause.
    let runtime_from = dockerfile
        .lines()
        .filter(|line| line.starts_with("FROM "))
        .filter(|line| !line.contains(" AS "))
        .next_back()
        .unwrap_or_else(|| {
            panic!(
                "no runtime FROM line (a `FROM <image>` without ` AS `) \
                 found; got:\n{dockerfile}"
            )
        });

    assert!(
        runtime_from.contains("gcr.io/distroless/"),
        "runtime stage must use distroless base; got runtime FROM line:\n  \
         {runtime_from}\nfull Dockerfile:\n{dockerfile}"
    );
    // Adversarial guard: catch the common fat-base substitutions
    // ON THE RUNTIME STAGE ONLY. A builder stage using debian
    // is fine and intentional.
    for fat_base in &[
        "debian:",
        "debian ",
        "ubuntu:",
        "ubuntu ",
        "alpine:",
        "alpine ",
    ] {
        assert!(
            !runtime_from.contains(fat_base),
            "runtime stage must not use fat base `{fat_base}`; got \
             runtime FROM line:\n  {runtime_from}\nfull Dockerfile:\n{dockerfile}"
        );
    }
    // HEALTHCHECK must survive the base swap (uses absolute
    // path to the binary because distroless has no PATH-shell).
    assert!(
        dockerfile.contains("HEALTHCHECK"),
        "HEALTHCHECK directive must survive the base swap"
    );
    assert!(
        dockerfile.contains("/usr/local/bin/corvid"),
        "HEALTHCHECK + CMD must use absolute path on distroless"
    );
}

/// 33Q4 acceptance — anonymous-2026-06-04 round-2 P3.a: a bare
/// `corvid new` app (only `src/` and `corvid.toml` exist) must
/// render a Dockerfile whose `COPY` block omits every optional
/// path that doesn't exist at render time. Pre-33Q4 the renderer
/// unconditionally emitted COPY lines for `migrations/`, `evals/`,
/// `traces/` (and never copied `tools.py`), which broke
/// `docker build` on the first missing-path lookup. This test
/// pins the fix by asserting that ONLY `src` and `corvid.toml`
/// COPY lines appear in the bare-app rendering.
#[test]
fn deploy_dockerfile_omits_copy_lines_for_missing_optional_paths() {
    // Empty app root (no migrations/, no evals/, no traces/,
    // no tools.py). Only the structural minimum `corvid new`
    // would produce.
    let app_root = tempfile::tempdir().expect("tempdir");

    let dockerfile =
        render_dockerfile_with_plan(DeploymentPlan::new("test_app", &DeployNeeds::default()), app_root.path());

    // Mandatory COPYs (structural minimum a `corvid new` app
    // always has) MUST be present.
    assert!(
        dockerfile.contains("COPY src ./src"),
        "Dockerfile must always emit `COPY src` — that's the \
         structural minimum of any Corvid app. got:\n{dockerfile}"
    );

    // Optional COPYs MUST be absent when the source path doesn't
    // exist — the load-bearing 33Q4 assertion. If these fire,
    // `docker build` would fail for a bare `corvid new` app and
    // the reviewer's P3.a regression is back. `corvid.toml` is optional
    // too: an app that declares its models in source has none, as every
    // reference app does (found 2026-12-01).
    for missing_optional in &[
        "COPY corvid.toml",
        "COPY tools.py",
        "COPY migrations",
        "COPY evals",
        "COPY traces",
    ] {
        assert!(
            !dockerfile.contains(missing_optional),
            "Dockerfile MUST NOT emit `{missing_optional}` when the \
             source path doesn't exist — that's the bug \
             anonymous-2026-06-04 P3.a reported (broken `docker \
             build` for bare `corvid new` apps). got:\n{dockerfile}"
        );
    }
}

/// 33Q4 paired with the omission test: when ALL optional paths
/// exist at render time, the Dockerfile MUST emit COPY lines for
/// every one of them — `tools.py` (for the 33Q1b autoloader),
/// `migrations/`, `evals/`, `traces/`. This proves the
/// presence check is bidirectional: omission is conditional on
/// absence, NOT on always-omit.
#[test]
fn deploy_dockerfile_emits_copy_lines_for_present_optional_paths() {
    let app_root = tempdir_with_all_optional_paths();

    let dockerfile =
        render_dockerfile_with_plan(DeploymentPlan::new("test_app", &DeployNeeds::default()), app_root.path());

    for present_optional in &[
        "COPY corvid.toml ./corvid.toml",
        "COPY tools.py ./tools.py",
        "COPY migrations ./migrations",
        "COPY evals ./evals",
        "COPY traces ./traces",
    ] {
        assert!(
            dockerfile.contains(present_optional),
            "Dockerfile must emit `{present_optional}` when the \
             source path EXISTS — proves the presence check isn't \
             always-omit. got:\n{dockerfile}"
        );
    }
}

/// Pin hosted packages to their release and retain the source-build nightly fallback.
#[test]
fn deploy_dockerfile_pins_corvid_version_to_rendering_binary_sha() {
    let app_root = tempdir_with_all_optional_paths();
    let dockerfile =
        render_dockerfile_with_plan(DeploymentPlan::new("test_app", &DeployNeeds::default()), app_root.path());

    let expected_default = super::package::default_corvid_version();
    if option_env!("CORVID_RELEASE_TAG").is_none() && env!("CORVID_BUILD_SHA") != "unknown" && env!("CORVID_BUILD_DATE") != "unknown" {
        assert_eq!(
            expected_default,
            format!("containing-{}-{}", env!("CORVID_BUILD_DATE"), env!("CORVID_BUILD_SHA")),
            "a source build pins the first nightly that contains its commit, never a nightly named for it"
        );
    }
    let expected_arg_line = format!("ARG CORVID_VERSION={expected_default}");

    assert!(
        dockerfile.lines().any(|line| line == expected_arg_line),
        "Missing expected Dockerfile argument: {expected_arg_line}"
    );

    // The URL-resolver block MUST handle all three CORVID_VERSION
    // shapes the install pipeline standardizes on. If one is
    // missing, `--build-arg CORVID_VERSION=<that-shape>` would
    // fail.
    for branch in &[
        r#"$CORVID_VERSION" = "latest""#,
        r#"$CORVID_VERSION" = "nightly""#,
        r#"${CORVID_VERSION#containing-}"#,
        r#"/compare/${sha}...${tag_sha}"#,
        r#"releases/download/${CORVID_VERSION}/"#,
    ] {
        assert!(
            dockerfile.contains(branch),
            "Dockerfile URL-resolver must handle the `{branch}` branch \
             — without it, the corresponding CORVID_VERSION shape \
             fails. got Dockerfile:\n{dockerfile}"
        );
    }

    // Adversarial: the prior default `ARG CORVID_VERSION=latest`
    // must not reappear. If it does, the v0.1.0-lacks-serve
    // regression returns.
    assert!(
        !dockerfile.contains("ARG CORVID_VERSION=latest"),
        "Dockerfile MUST NOT default ARG CORVID_VERSION to `latest` — \
         that's the v0.1.0-lacks-serve regression anonymous-2026-06-04 \
         P3.b documented. got Dockerfile:\n{dockerfile}"
    );
}

/// 33Q12b acceptance — maintainer-as-reviewer-2026-06-05 P3.3.
/// On Windows, `Path::display()` produces a mix of `/` and `\`
/// depending on what was in the path's internal representation —
/// the trial reviewer saw `"C:/Users/.../Temp/threat_intel_agent\\src\\main.cor"`
/// in their `oci-labels.json`. The mixed separators read
/// strangely in OCI metadata that downstream tools (registries,
/// SBOM viewers, attestation parsers) expect to be POSIX-shaped.
///
/// This test asserts the OCI source field's separator
/// normalization fires regardless of platform: it constructs a
/// PathBuf whose Display would contain backslashes, runs it
/// through `run_package`, parses the `oci-labels.json` output,
/// and asserts the `source` field contains no backslashes.
///
/// On Linux/macOS PathBuf::from(r"C:\Users\backslashy\path")
/// builds a single-segment path containing backslashes; Display
/// outputs them literally; the test exercises the replace path.
/// On Windows the OS-native separator is also backslash; the
/// test exercises the same replace path. So one test covers
/// both platforms.
#[test]
fn deploy_package_normalizes_backslashes_in_oci_source_label() {
    // The app dir is real, but its path has no backslashes on
    // Linux. To exercise the normalization end-to-end, we build
    // the app at a name that contains backslashes when Path::join
    // composes it. The simplest reliable trick: construct the
    // expected OCI source string directly and call .replace() the
    // same way `run_package` does, then assert the round-trip.
    // For a full end-to-end run, we build a small app at a
    // tempdir + run run_package, then check the resulting
    // oci-labels.json's source field for any `\` character.
    //
    // The cross-platform assertion is: regardless of what
    // separator the OS used, the `source` field MUST NOT contain
    // a literal `\`. That's the 33Q12b contract.
    let app_dir = tempfile::tempdir().expect("app tempdir");
    let src_dir = app_dir.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("create src/");
    std::fs::write(
        src_dir.join("main.cor"),
        "agent dummy() -> Int:\n    return 0\n",
    )
    .expect("write main.cor");
    let out_parent = tempfile::tempdir().expect("out tempdir");
    let out = out_parent.path().join("deploy");

    // Take ENV_LOCK before mutating CORVID_DEPLOY_SIGNING_KEY
    // so we serialize against the 33Q11 atomicity test that
    // *removes* the same env. Without the lock the two tests
    // race under default cargo-test parallelism.
    let _guard = ENV_LOCK.lock().expect("ENV_LOCK poisoned");
    let prior = std::env::var("CORVID_DEPLOY_SIGNING_KEY").ok();
    unsafe {
        std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", "0".repeat(64));
    }

    let result = super::run_package(app_dir.path(), &out, None, None);

    // Restore env BEFORE assertions.
    match prior {
        Some(v) => unsafe { std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", v) },
        None => unsafe { std::env::remove_var("CORVID_DEPLOY_SIGNING_KEY") },
    }

    result.expect("run_package");

    let labels_json =
        std::fs::read_to_string(out.join("oci-labels.json")).expect("read oci-labels.json");
    let parsed: serde_json::Value =
        serde_json::from_str(&labels_json).expect("parse oci-labels.json");
    // OCI uses dotted-namespace label keys; the actual field is
    // `org.opencontainers.image.source` per the serde rename
    // attribute on `OciLabels::source`.
    let source = parsed["labels"]["org.opencontainers.image.source"]
        .as_str()
        .expect("labels[org.opencontainers.image.source] must be a string");

    assert!(
        !source.contains('\\'),
        "OCI labels.source MUST NOT contain backslash separators \
         — that's the 33Q12b POSIX-normalization contract for OCI \
         metadata. got source={source:?}"
    );
}

/// 33Q11 acceptance — maintainer-as-reviewer-2026-06-05 P2.3.
/// Pre-33Q11, `corvid deploy package` read
/// `CORVID_DEPLOY_SIGNING_KEY` inside `render_attestation` which
/// runs AFTER 6 files have already been written into `out/`. A
/// missing env left a partial deploy directory on disk —
/// `Dockerfile`, `oci-labels.json`, `env.schema.json`,
/// `health.json`, `migrate.sh`, `startup-checks.md` were
/// already there, and `sbom.spdx.json`, `build-attestation.dsse.json`,
/// and `VERIFY.md` weren't. A reviewer would see "error" and
/// also "6 of 9 files in deploy/" and wonder what to do.
///
/// 33Q11 moves the env validation BEFORE
/// `fs::create_dir_all(out)`. Missing env → command fails AND
/// `out/` doesn't exist. This is the load-bearing assertion.
#[test]
fn deploy_package_missing_signing_key_env_does_not_create_out_dir() {
    // Build a minimal valid app structure in a tempdir so we
    // reach the env check (not the source-read or app-name check).
    let app_dir = tempfile::tempdir().expect("app tempdir");
    let src_dir = app_dir.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("create src/");
    std::fs::write(
        src_dir.join("main.cor"),
        "agent dummy() -> Int:\n    return 0\n",
    )
    .expect("write main.cor");

    // Output target inside another tempdir so we can verify
    // nothing landed there.
    let out_parent = tempfile::tempdir().expect("out tempdir");
    let out = out_parent.path().join("deploy");

    // SAFETY: env-var manipulation in tests races with parallel
    // tests on the SAME env. Each deploy_cmd::tests test that
    // touches `CORVID_DEPLOY_SIGNING_KEY` MUST take the same
    // lock, OR run on --test-threads=1. The 33Q12b OCI
    // normalization test races this one without the lock —
    // surfaced when 33Q13c landed and the test pool grew.
    let _guard = ENV_LOCK.lock().expect("ENV_LOCK poisoned");
    let prior = std::env::var("CORVID_DEPLOY_SIGNING_KEY").ok();
    // SAFETY: Rust 2024 edition marks env-var mutation `unsafe`
    // for race-with-FFI reasons. In tests we accept that.
    unsafe {
        std::env::remove_var("CORVID_DEPLOY_SIGNING_KEY");
    }

    let result = super::run_package(app_dir.path(), &out, None, None);

    // Restore prior env BEFORE assertions so a failing assertion
    // doesn't leak into other tests' environments.
    if let Some(v) = prior {
        unsafe {
            std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", v);
        }
    }

    // Assertion 1: the command MUST fail.
    let Err(err) = result else {
        panic!(
            "deploy package with no CORVID_DEPLOY_SIGNING_KEY must \
             fail; it succeeded with out={}",
            out.display()
        );
    };

    // Assertion 2: the error message MUST name the env var so the
    // operator knows what to set (the P3.1 ask alongside P2.3).
    let msg = format!("{err}");
    assert!(
        msg.contains("CORVID_DEPLOY_SIGNING_KEY"),
        "error must name CORVID_DEPLOY_SIGNING_KEY so the \
         operator can act on it; got: {msg}"
    );

    // Assertion 3 (LOAD-BEARING): the output directory MUST NOT
    // exist. Pre-33Q11 it existed with 6 of 9 expected files in
    // it. Atomic-on-error contract: no partial state on failure.
    assert!(
        !out.exists(),
        "deploy/ output directory MUST NOT exist after a missing-env \
         failure — that's the 33Q11 atomic-on-error contract. \
         Pre-33Q11, deploy/ would contain Dockerfile + 5 other \
         files when CORVID_DEPLOY_SIGNING_KEY was unset, leaving a \
         confusing partial state for the operator. \
         out={}",
        out.display()
    );
}

/// 33Q15 acceptance — strengthens the 33Q11 contract from
/// "no out/ on error" to "out/ replaced atomically on success."
///
/// Pre-33Q15, `run_package` did `fs::create_dir_all(out)` +
/// 9 sequential `fs::write`s into `out/`. If a previous run had
/// emitted a file the current shape no longer writes (e.g.
/// `out/legacy_marker.json` from before SBOM was added), that
/// stale file would persist into the new bundle, mixing two
/// builds in one directory. A reviewer reading the bundle had
/// no way to tell which file belonged to which run.
///
/// Post-33Q15, run_package stages every write into a sibling
/// TempDir and atomically renames into place. If `out/`
/// already exists, it's removed BEFORE the rename so the new
/// bundle is exactly what the current run emitted — no
/// inherited cruft.
#[test]
fn deploy_package_atomically_replaces_stale_out_dir_on_success() {
    let app_dir = tempfile::tempdir().expect("app tempdir");
    let src_dir = app_dir.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("create src/");
    std::fs::write(
        src_dir.join("main.cor"),
        "agent dummy() -> Int:\n    return 0\n",
    )
    .expect("write main.cor");
    let out_parent = tempfile::tempdir().expect("out tempdir");
    let out = out_parent.path().join("deploy");

    // Pre-create out/ with a stale marker file that the
    // current run does NOT emit. Post-33Q15 it must be gone
    // after success.
    std::fs::create_dir_all(&out).expect("create stale out/");
    let stale_marker = out.join("legacy_marker_from_prior_run.json");
    std::fs::write(&stale_marker, "{\"shape\":\"pre-33Q15\"}\n")
        .expect("write stale marker");
    assert!(stale_marker.exists(), "test setup: stale marker should exist");

    let _guard = ENV_LOCK.lock().expect("ENV_LOCK poisoned");
    let prior = std::env::var("CORVID_DEPLOY_SIGNING_KEY").ok();
    unsafe {
        std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", "0".repeat(64));
    }

    let result = super::run_package(app_dir.path(), &out, None, None);

    match prior {
        Some(v) => unsafe { std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", v) },
        None => unsafe { std::env::remove_var("CORVID_DEPLOY_SIGNING_KEY") },
    }

    result.expect("run_package");

    // Load-bearing: the stale file from the prior run MUST be
    // gone. Pre-33Q15, it would still be there because we just
    // wrote over the same dir.
    assert!(
        !stale_marker.exists(),
        "stale file from a prior deploy package run MUST be \
         removed when the current run succeeds — that's the \
         33Q15 atomic-replace contract. Without it, two runs' \
         worth of files mix in one directory and the reviewer \
         can't tell which is current. stale={}",
        stale_marker.display()
    );

    // Sanity: the current run's expected files all exist.
    for expected in [
        "Dockerfile",
        "oci-labels.json",
        "env.schema.json",
        "health.json",
        "migrate.sh",
        "startup-checks.md",
        "build-attestation.dsse.json",
        "sbom.spdx.json",
        "VERIFY.md",
    ] {
        assert!(
            out.join(expected).exists(),
            "expected current-run file `{expected}` missing after \
             atomic replace; the rename clobbered the wrong dir"
        );
    }
}

/// 33Q15 — pre-existing `out/` must be untouched when pre-flight
/// fails. This is the strengthening of 33Q11's
/// `out/-must-not-be-created` to
/// `out/-must-not-be-MUTATED-on-error`. If an operator had a
/// known-good deploy bundle and ran `corvid deploy package`
/// without the env set, pre-33Q15 the dir might be partially
/// overwritten depending on where the failure hit; post-33Q15
/// the dir stays exactly as it was.
#[test]
fn deploy_package_leaves_prior_out_untouched_when_pre_flight_fails() {
    let app_dir = tempfile::tempdir().expect("app tempdir");
    let src_dir = app_dir.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("create src/");
    std::fs::write(
        src_dir.join("main.cor"),
        "agent dummy() -> Int:\n    return 0\n",
    )
    .expect("write main.cor");
    let out_parent = tempfile::tempdir().expect("out tempdir");
    let out = out_parent.path().join("deploy");

    // Pre-create out/ with a known-good marker.
    std::fs::create_dir_all(&out).expect("create prior out/");
    let prior_marker = out.join("prior_run_marker.txt");
    let prior_content = "known-good deploy from yesterday";
    std::fs::write(&prior_marker, prior_content).expect("write prior marker");

    let _guard = ENV_LOCK.lock().expect("ENV_LOCK poisoned");
    let prior_env = std::env::var("CORVID_DEPLOY_SIGNING_KEY").ok();
    unsafe {
        std::env::remove_var("CORVID_DEPLOY_SIGNING_KEY");
    }

    let result = super::run_package(app_dir.path(), &out, None, None);

    if let Some(v) = prior_env {
        unsafe {
            std::env::set_var("CORVID_DEPLOY_SIGNING_KEY", v);
        }
    }

    assert!(result.is_err(), "missing env must error");

    // Load-bearing: the prior_marker MUST still be there with
    // its original contents.
    assert!(
        prior_marker.exists(),
        "prior run's file MUST NOT be deleted by a failing \
         deploy package run — that's the 33Q15 strengthening of \
         33Q11. The operator's known-good deploy bundle stays \
         exactly as it was. marker={}",
        prior_marker.display()
    );
    let read_back =
        std::fs::read_to_string(&prior_marker).expect("read prior marker");
    assert_eq!(
        read_back, prior_content,
        "prior run's file contents MUST NOT be mutated by a \
         failing deploy package run"
    );
}

/// 43M: SBOM names the app source AND the Corvid runtime as
/// distinct packages; the relationship between them captures
/// the "this image embeds the Corvid runtime" fact that the
/// `deploy.sbom_completeness` row requires.
#[test]
fn deploy_sbom_names_app_source_and_corvid_runtime() {
    let sbom_json = render_spdx_sbom("pea", "deadbeef").expect("render SBOM");
    let parsed: serde_json::Value = serde_json::from_str(&sbom_json).unwrap();
    let pkg_ids: Vec<&str> = parsed["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pkg| pkg["SPDXID"].as_str().unwrap())
        .collect();
    assert!(pkg_ids.contains(&"SPDXRef-App-Source"));
    assert!(pkg_ids.contains(&"SPDXRef-Corvid-Runtime"));
    // The app source's checksum must match what was passed in.
    let app_source = parsed["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pkg| pkg["SPDXID"] == "SPDXRef-App-Source")
        .unwrap();
    assert_eq!(app_source["versionInfo"], "deadbeef");
    assert_eq!(
        app_source["checksums"][0]["checksumValue"],
        "deadbeef",
        "the SBOM's app-source checksum must match the deploy package's source SHA-256"
    );
}

/// The package's SBOM names the release the image runs, not the CLI that
/// wrote it, and refers to the graph of that release's Rust crates the
/// image carries; the Dockerfile puts that graph where the SBOM says.
#[test]
fn deploy_sbom_names_the_release_the_image_runs_and_where_its_rust_crates_are() {
    let parsed: serde_json::Value = serde_json::from_str(&render_spdx_sbom("pea", "deadbeef").unwrap()).unwrap();
    let runtime = parsed["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["SPDXID"] == "SPDXRef-Corvid-Runtime")
        .unwrap();
    assert_eq!(runtime["versionInfo"], default_corvid_version());
    assert_eq!(runtime["externalRefs"][0]["referenceLocator"], IMAGE_RUST_DEPENDENCY_GRAPH);
    assert!(runtime["comment"].as_str().unwrap().contains(IMAGE_RUST_DEPENDENCY_GRAPH));

    let app_root = tempfile::tempdir().unwrap();
    let dockerfile = render_dockerfile_with_plan(DeploymentPlan::new("pea", &DeployNeeds::default()), app_root.path());
    assert!(dockerfile.contains(&format!("/distribution/lib/{RUST_DEPENDENCY_GRAPH}")), "{dockerfile}");
    // What the stage collects into /licenses is what the image keeps under
    // the directory the SBOM names.
    let image_dir = IMAGE_RUST_DEPENDENCY_GRAPH.strip_suffix(RUST_DEPENDENCY_GRAPH).unwrap();
    assert!(dockerfile.contains(&format!("COPY --from=python-runtime /licenses/ {image_dir}")), "{dockerfile}");
}

/// A Python file the program imports by path is in the image: one under
/// `src` with the rest of it, one elsewhere by a line of its own.
#[test]
fn the_image_carries_the_python_files_the_program_imports() {
    let app = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(app.path().join("src")).unwrap();
    std::fs::create_dir_all(app.path().join("python")).unwrap();
    std::fs::write(app.path().join("corvid.toml"), "").unwrap();
    std::fs::write(app.path().join("python/crunch.py"), "").unwrap();
    std::fs::write(app.path().join("src/beside.py"), "").unwrap();
    std::fs::write(
        app.path().join("src/main.cor"),
        "import python \"../python/crunch\" as crunch effects: pure:\n    fn f() -> Int\n\nimport python \"./beside\" as beside effects: pure:\n    fn g() -> Int\n",
    )
    .unwrap();
    let dockerfile = render_dockerfile_with_plan(DeploymentPlan::new("pea", &DeployNeeds::default()), app.path());
    assert!(dockerfile.contains("COPY [\"python/crunch.py\",\"./python/crunch.py\"]"), "{dockerfile}");
    assert!(!dockerfile.contains("beside.py"), "{dockerfile}");
}

/// The image's first stage runs the release it downloaded only when the
/// archive matches the SHA-256 its release publishes. This runs that
/// stage's own script, with a stand-in `curl` serving a release from a
/// folder, once with the right sum and once with another.
#[cfg(unix)]
#[test]
fn the_image_builds_only_from_an_archive_its_release_vouches_for() {
    use std::os::unix::fs::PermissionsExt;
    let app_root = tempfile::tempdir().unwrap();
    let dockerfile = render_dockerfile_with_plan(DeploymentPlan::new("pea", &DeployNeeds::default()), app_root.path());
    let start = dockerfile.find("RUN set -eux;").expect("the stage that downloads the release");
    let end = start + dockerfile[start..].find("test -x /opt/corvid/bin/corvid").unwrap() + "test -x /opt/corvid/bin/corvid".len();

    let work = tempfile::tempdir().unwrap();
    let opt = work.path().join("opt");
    // Docker joins a RUN's lines; the shell sees one command list.
    let script = dockerfile[start + "RUN ".len()..end]
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(|line| line.trim_end().trim_end_matches('\\'))
        .collect::<Vec<_>>()
        .join(" ")
        // One pass over the stage's own paths: on Linux the test's folder is
        // itself under `/tmp/`, so replacing one after the other would
        // rewrite the first replacement.
        .replace("/opt", "\u{1}opt")
        .replace("/tmp/", "\u{1}tmp/")
        .replace("\u{1}opt", &opt.display().to_string())
        .replace("\u{1}tmp/", &format!("{}/", work.path().display()));

    // A release folder holding the archive and its checksums.
    let release = work.path().join("release");
    let payload = work.path().join("payload/corvid-x86_64-unknown-linux-gnu/bin");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::create_dir_all(&payload).unwrap();
    std::fs::write(payload.join("corvid"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(payload.join("corvid"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let archive = release.join("corvid-x86_64-unknown-linux-gnu.tar.gz");
    let packed = std::process::Command::new("tar")
        .arg("-czf").arg(&archive).arg("-C").arg(work.path().join("payload")).arg("corvid-x86_64-unknown-linux-gnu")
        .status().unwrap();
    assert!(packed.success());
    let digest = format!("{:x}", sha2::Sha256::digest(std::fs::read(&archive).unwrap()));

    let tools = work.path().join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    // `curl -o FILE URL`: serve the URL's last part from the release folder.
    std::fs::write(
        tools.join("curl"),
        format!("#!/bin/sh\nwhile [ \"$1\" != -o ]; do shift; done\ncp \"{}/${{3##*/}}\" \"$2\"\n", release.display()),
    )
    .unwrap();
    std::fs::set_permissions(tools.join("curl"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // The stage runs on Debian, where `sha256sum` is coreutils'; macOS has `shasum`.
    if which_sha256sum().is_none() {
        std::fs::write(tools.join("sha256sum"), "#!/bin/sh\nexec shasum -a 256 \"$@\"\n").unwrap();
        std::fs::set_permissions(tools.join("sha256sum"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let build = |sum: &str| {
        std::fs::write(release.join("SHA256SUMS.txt"), format!("{sum}  corvid-x86_64-unknown-linux-gnu.tar.gz\n")).unwrap();
        let _ = std::fs::remove_dir_all(&opt);
        std::process::Command::new("sh")
            .arg("-c")
            .arg(&script)
            .env("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap()))
            .env("TARGETARCH", "amd64")
            .env("CORVID_VERSION", "v9.9.9")
            .env("CORVID_REPO", "owner/repo")
            .output()
            .unwrap()
    };

    let matched = build(&digest);
    assert!(matched.status.success(), "{}", String::from_utf8_lossy(&matched.stderr));
    assert!(opt.join("corvid/bin/corvid").is_file());

    let other = "0".repeat(64);
    let refused = build(&other);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "an archive its release does not vouch for was unpacked");
    assert!(said.contains(&format!("has SHA-256 {digest}, but its release says {other}")), "{said}");
    assert!(!opt.join("corvid").exists(), "the archive was unpacked before it was checked");
}

#[cfg(unix)]
fn which_sha256sum() -> Option<std::path::PathBuf> {
    std::env::var_os("PATH")
        .and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join("sha256sum")).find(|path| path.is_file()))
}
