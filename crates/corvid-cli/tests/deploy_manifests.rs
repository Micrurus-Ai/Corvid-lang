//! The deploy files each reference app gets, as `corvid deploy compose`,
//! `corvid deploy paas` and `corvid deploy k8s` generate them. The apps keep
//! no hand-written `deploy/` folder: one went stale with variables no
//! runtime reads (`CORVID_CONNECTOR_MODE=mock`, `CORVID_DATABASE_URL`,
//! `CORVID_REQUIRE_APPROVALS`), and a reader copying it got the old
//! mock-mode production setup. So these tests generate the files and check
//! them, and a committed example may set no `CORVID_` variable the runtime
//! does not read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const APPS: [&str; 5] = [
    "personal_executive_agent",
    "personal_knowledge_agent",
    "finance_operations_agent",
    "customer_support_agent",
    "code_maintenance_agent",
];

/// Generates `kind` (`compose`, `paas` or `k8s`) for `app` into `out`,
/// as a reader would, with the connector mode only an app with connectors
/// takes.
/// A program with connectors states its mode; the deploy never picks one.
fn connector_mode_args(source: &str) -> Vec<&'static str> {
    if source.lines().any(|line| line.starts_with("connector ")) {
        vec!["--connector-mode", "mock"]
    } else {
        Vec::new()
    }
}

fn generate(app: &str, kind: &str, out: &Path) {
    let dir = repo_root().join("examples").join("backend").join(app);
    let source = fs::read_to_string(dir.join("src").join("main.cor")).unwrap_or_else(|e| panic!("{app}: read main.cor: {e}"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.arg("deploy").arg(kind).arg(&dir).arg("--out").arg(out).current_dir(repo_root());
    command.args(connector_mode_args(&source));
    let output = command.output().unwrap_or_else(|e| panic!("{app}: spawn corvid deploy {kind}: {e}"));
    assert!(output.status.success(), "{app}: corvid deploy {kind} failed: {}", String::from_utf8_lossy(&output.stderr));
}

/// Every reference app's generated Compose, Fly and Kubernetes files run
/// `corvid serve` on its entry point, and parse.
#[test]
fn generated_deploy_files_serve_each_reference_app() {
    for app in APPS {
        let out = tempfile::tempdir().unwrap();
        for kind in ["compose", "paas", "k8s"] {
            generate(app, kind, &out.path().join(kind));
        }
        let dockerfile = fs::read_to_string(out.path().join("compose").join("Dockerfile")).unwrap();
        assert!(dockerfile.contains(r#"CMD ["serve", "/app/src/main.cor""#), "{app}: the image serves the app: {dockerfile}");
        let compose = fs::read_to_string(out.path().join("compose").join("docker-compose.yml")).unwrap();
        assert!(compose.contains("services:") && compose.contains("healthcheck:"), "{app}: {compose}");
        let fly: toml::Value = toml::from_str(&fs::read_to_string(out.path().join("paas").join("fly.toml")).unwrap())
            .unwrap_or_else(|e| panic!("{app}: fly.toml parses: {e}"));
        assert_eq!(fly["app"].as_str(), Some(app.replace('_', "-").as_str()), "{app}: fly.toml names the app as a DNS label");
        let k8s = fs::read_to_string(out.path().join("k8s").join("deployment.yaml")).unwrap();
        assert!(k8s.contains(r#"args: ["serve", "/app/src/main.cor""#), "{app}: the deployment serves the app: {k8s}");
        for text in [&dockerfile, &compose, &k8s] {
            assert!(!text.contains("--target=server"), "{app}: no stale run command");
        }
    }
}

/// A committed example sets no `CORVID_` variable that no runtime code
/// reads: each name in an example's environment, Compose, Fly, Kubernetes
/// or Docker file is one the source of some crate names.
#[test]
fn committed_examples_set_no_variable_the_runtime_does_not_read() {
    let root = repo_root();
    let read = runtime_source(&root);
    let reads = |variable: &str| reads_variable(&read, variable);
    for invented in ["CORVID_DATABASE_URL", "CORVID_REQUIRE_APPROVALS"] {
        assert!(!reads(invented), "the guard must see {invented}, which no runtime reads, as unread");
    }
    let mut unread = Vec::new();
    collect(&root.join("examples"), &mut |path| {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let config = name.starts_with(".env") || name.starts_with("env.") || name == "Dockerfile"
            || [".toml", ".yml", ".yaml"].iter().any(|ext| name.ends_with(ext));
        if !config {
            return;
        }
        let text = fs::read_to_string(path).unwrap_or_default();
        for (at, _) in text.match_indices("CORVID_") {
            let variable: String = text[at..].chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect();
            if variable.len() > "CORVID_".len() && !reads(&variable) {
                unread.push(format!("{}: {variable}", path.strip_prefix(&root).unwrap_or(path).display()));
            }
        }
    });
    unread.sort();
    unread.dedup();
    assert!(unread.is_empty(), "examples set variables no runtime reads:
{}", unread.join("
"));
}

/// The source the runtime runs, not tests: a test names a variable to prove
/// it is absent, which is not reading it.
fn runtime_source(root: &Path) -> String {
    let mut read = String::new();
    collect(&root.join("crates"), &mut |path| {
        let test = path.components().any(|part| part.as_os_str() == "tests")
            || path.file_name().is_some_and(|name| name == "tests.rs");
        if path.extension().is_some_and(|ext| ext == "rs") && !test {
            read.push_str(&fs::read_to_string(path).unwrap_or_default());
        }
    });
    read
}

fn reads_variable(source: &str, variable: &str) -> bool {
    source.contains(&format!("\"{variable}\"")) || source.contains(&format!("\"{variable}_"))
}

/// The `CORVID_` names in `text`.
fn variables_in(text: &str) -> Vec<String> {
    text.match_indices("CORVID_")
        .map(|(at, _)| text[at..].chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect::<String>())
        .filter(|variable| variable.len() > "CORVID_".len())
        .collect()
}

/// An operator's runbook names only variables some runtime reads and
/// `corvid` commands that exist, so an operator never sets a variable that
/// does nothing or types a command that is not there (found 2026-12-01: a
/// runbook listed five variables no runtime reads).
#[test]
fn runbooks_name_only_variables_the_runtime_reads_and_commands_that_exist() {
    let root = repo_root();
    let read = runtime_source(&root);
    let mut wrong = Vec::new();
    let mut commands = std::collections::BTreeMap::<String, String>::new();
    collect(&root.join("examples/backend"), &mut |path| {
        let runbook = path.parent().is_some_and(|dir| dir.ends_with("ops")) && path.extension().is_some_and(|ext| ext == "md");
        if !runbook {
            return;
        }
        let shown = path.strip_prefix(&root).unwrap_or(path).display().to_string();
        let text = fs::read_to_string(path).unwrap_or_default();
        for variable in variables_in(&text) {
            if !reads_variable(&read, &variable) {
                wrong.push(format!("{shown}: {variable} is read by no runtime"));
            }
        }
        for (at, _) in text.match_indices("`corvid ") {
            let command: String = text[at + "`corvid ".len()..].chars().take_while(|c| c.is_ascii_lowercase() || *c == '-').collect();
            if !command.is_empty() {
                commands.entry(command).or_insert(shown.clone());
            }
        }
    });
    for (command, shown) in &commands {
        let help = std::process::Command::new(env!("CARGO_BIN_EXE_corvid")).args([command.as_str(), "--help"]).output().unwrap();
        if !help.status.success() {
            wrong.push(format!("{shown}: `corvid {command}` is not a command"));
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(!commands.is_empty(), "the guard must find the runbooks' commands");
    assert!(wrong.is_empty(), "runbooks name what does not exist:
{}", wrong.join("
"));
}

fn collect(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == "target" || name == "node_modules" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            collect(&path, visit);
        } else {
            visit(&path);
        }
    }
}

/// Slice 35V2-P42-F-LR: every reference app has a per-app comparison
/// file under benches/comparisons/ with the required skeleton sections.
#[test]
fn each_reference_app_has_a_benchmark_comparison_file() {
    use std::fs;
    for app in APPS {
        let path = repo_root()
            .join("benches")
            .join("comparisons")
            .join(format!("{app}.md"));
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{app}: read {}: {e}", path.display()));
        for section in [
            "## Headline",
            "## Reproduce",
            "## Governance line count",
            "## What Corvid wins on",
            "## What Corvid does not claim",
        ] {
            assert!(
                text.contains(section),
                "{app}: comparison file missing `{section}`"
            );
        }
        // Honesty rule: baseline cells are explicitly bounty-open, not
        // fabricated numbers.
        assert!(
            text.contains("bounty-open"),
            "{app}: comparison file must mark unmeasured baselines `bounty-open`"
        );
    }
}

/// v1.0 launch criterion `ROADMAP.md` L47 — every reference app
/// deploys via the Phase 43 packaging path (`corvid deploy package`).
///
/// For each of the 5 apps, run `corvid deploy package <app> --out <dir>`
/// and assert the 9 artifacts the packager promises ALL land on disk:
/// Dockerfile, oci-labels.json (OCI metadata), env.schema.json,
/// health.json, migrate.sh, startup-checks.md,
/// build-attestation.dsse.json (43O signed-attestation chain anchor),
/// sbom.spdx.json (43M SPDX SBOM), VERIFY.md.
///
/// The packager output isn't actually deployed in this test — running
/// the resulting image would require Docker daemon access which the
/// cargo-test sandbox doesn't have. This gate proves "the packaging
/// path produces a complete, well-formed deploy artifact for every
/// reference app" — the on-disk artifact is what an operator runs
/// `docker build` against, and a missing artifact would surface at
/// build time. The smoke-deploy CI (`app-deploy-smoke.yml`) already
/// proves the resulting binary serves correctly via `corvid serve`;
/// this gate closes the packager-side of the deploy story.
#[test]
fn every_reference_app_produces_a_complete_deploy_package() {
    let corvid = PathBuf::from(env!("CARGO_BIN_EXE_corvid"));

    for app in APPS {
        let app_dir = repo_root().join("examples").join("backend").join(app);
        let out_dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{app}: tempdir: {e}"));

        // Same dev signing key as `reference_apps.rs::deploy_package_smoke`
        // — the deploy attestation needs a key to sign with; this 32-byte
        // hex seed is the documented test key the existing tests use.
        let status = Command::new(&corvid)
            .arg("deploy")
            .arg("package")
            .arg(&app_dir)
            .arg("--out")
            .arg(out_dir.path())
            .args(connector_mode_args(&fs::read_to_string(app_dir.join("src").join("main.cor")).unwrap_or_default()))
            .env(
                "CORVID_DEPLOY_SIGNING_KEY",
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            )
            .current_dir(repo_root())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .status()
            .unwrap_or_else(|e| panic!("{app}: spawn corvid deploy package: {e}"));
        assert!(
            status.success(),
            "{app}: `corvid deploy package` exited non-zero ({:?})",
            status.code()
        );

        // Every artifact the packager promises (see
        // `crates/corvid-cli/src/deploy_cmd/package.rs::run_package`).
        let required: &[&str] = &[
            "Dockerfile",
            "oci-labels.json",
            "env.schema.json",
            "health.json",
            "migrate.sh",
            "startup-checks.md",
            "build-attestation.dsse.json",
            "sbom.spdx.json",
            "VERIFY.md",
        ];
        for artifact in required {
            let path = out_dir.path().join(artifact);
            let meta = fs::metadata(&path).unwrap_or_else(|e| {
                panic!(
                    "{app}: required deploy artifact `{artifact}` missing at `{}`: {e}",
                    path.display()
                )
            });
            assert!(
                meta.len() > 0,
                "{app}: deploy artifact `{artifact}` is empty"
            );
        }

        // Spot-check the structured artifacts parse cleanly.
        let oci_text = fs::read_to_string(out_dir.path().join("oci-labels.json"))
            .unwrap_or_else(|e| panic!("{app}: read oci-labels.json: {e}"));
        let _: serde_json::Value = serde_json::from_str(&oci_text)
            .unwrap_or_else(|e| panic!("{app}: oci-labels.json is not valid JSON: {e}"));

        let sbom_text = fs::read_to_string(out_dir.path().join("sbom.spdx.json"))
            .unwrap_or_else(|e| panic!("{app}: read sbom.spdx.json: {e}"));
        let _: serde_json::Value = serde_json::from_str(&sbom_text)
            .unwrap_or_else(|e| panic!("{app}: sbom.spdx.json is not valid JSON: {e}"));

        let att_text =
            fs::read_to_string(out_dir.path().join("build-attestation.dsse.json"))
                .unwrap_or_else(|e| panic!("{app}: read build-attestation.dsse.json: {e}"));
        let _: serde_json::Value = serde_json::from_str(&att_text).unwrap_or_else(|e| {
            panic!(
                "{app}: build-attestation.dsse.json is not valid JSON: {e}"
            )
        });
    }
}
