//! corvid deploy package: the signed container package (Dockerfile, OCI labels, env schema, health, migrations, startup checks, SBOM, attestation).

use super::*;

pub(super) const CORVID_REPOSITORY_URL: &str = "https://github.com/Micrurus-Ai/Corvid-lang";

#[derive(Serialize)]
pub(super) struct OciMetadata<'a> {
    image: &'a str,
    labels: OciLabels<'a>,
}

#[derive(Serialize)]
pub(super) struct OciLabels<'a> {
    #[serde(rename = "org.opencontainers.image.title")]
    title: &'a str,
    #[serde(rename = "org.opencontainers.image.source")]
    source: String,
    #[serde(rename = "dev.corvid.app")]
    app: &'a str,
    #[serde(rename = "dev.corvid.package.source_sha256")]
    source_sha256: String,
}

/// The key a deploy package's statements are signed with, from
/// `CORVID_DEPLOY_SIGNING_KEY`. The package attestation and `corvid ship
/// --image-only`'s image statement both read it here.
pub(crate) fn deploy_signing_key() -> Result<corvid_abi::SigningKey> {
    let raw = std::env::var("CORVID_DEPLOY_SIGNING_KEY").map_err(|_| {
        anyhow::anyhow!(
            "CORVID_DEPLOY_SIGNING_KEY is required for the deploy package's signed \
             attestation envelope. Set it to a 32-byte ed25519 seed encoded as 64 \
             hex characters (e.g. `openssl rand -hex 32` output). See \
             `corvid deploy package --help` for the env-var contract."
        )
    })?;
    load_signing_key(&KeySource::Env(raw)).map_err(|err| anyhow::anyhow!("load CORVID_DEPLOY_SIGNING_KEY: {err}"))
}

pub fn run_package(app: &Path, out: &Path, cdylib: Option<&Path>, connector_mode: Option<corvid_ast::ConnectorMode>) -> Result<()> {
    let app_name = app_name_of(app)?;
    let app_name = app_name.as_str();
    let needs = DeployNeeds::for_app(app, connector_mode)?;
    let plan = DeploymentPlan::new(app_name, &needs);
    let source = app.join("src").join("main.cor");
    let source_bytes =
        fs::read(&source).with_context(|| format!("read app source `{}`", source.display()))?;

    // 33Q11 (maintainer-as-reviewer-2026-06-05 P2.3 + P3.1) — fail
    // fast on the things we can't recover from BEFORE writing the
    // first artifact. Pre-33Q11, `CORVID_DEPLOY_SIGNING_KEY` was
    // read inside `render_attestation` which runs AFTER 6 files
    // are already on disk; a missing env left a partial deploy/
    // dir that confused operators ("error but I see Dockerfile?").
    // Same for the cdylib read: if --cdylib points at a path that
    // doesn't exist, fail before we've written anything.
    //
    // Reading the env into a SigningKey here also covers the
    // env-is-set-but-malformed case (e.g. wrong length, invalid
    // hex) — pre-33Q11 those failed mid-package too. The validated
    // key is threaded through to `render_attestation` so the
    // attestation step doesn't re-read the env (single source of
    // truth + an atomic precondition).
    let signing_key = deploy_signing_key()?;

    // 43O: chain anchor for the deploy attestation. When `--cdylib`
    // is provided, the SHA-256 of the cdylib's bytes goes into the
    // attestation payload — the cdylib carries its own embedded
    // claim attestation, so binding the deploy attestation to the
    // cdylib's bytes binds the whole chain. If `--cdylib` is not
    // provided, the chain is incomplete and the attestation marks
    // it explicitly so downstream verification refuses to trust an
    // unchained deploy.
    //
    // 33Q11: also pre-flight — read the cdylib here so a bad path
    // fails BEFORE we touch `out/`.
    let cdylib_sha256 = match cdylib {
        Some(path) => {
            let bytes = fs::read(path).with_context(|| {
                format!("read cdylib for attestation chain `{}`", path.display())
            })?;
            Some(corvid_hex::encode(&Sha256::digest(&bytes)))
        }
        None => None,
    };

    // 33Q15: stage every write into a sibling tempdir, then atomically
    // rename into `out`. 33Q11 already guaranteed "no out/ on
    // pre-flight error"; this strengthens the guarantee to "no
    // MUTATION of out/ on ANY error" — if `render_attestation` fails
    // at write #7, the user keeps their prior `out/` exactly as it
    // was, not a 6-file partial that mixes the failed run with the
    // last successful one. The TempDir is built in `out`'s parent
    // (rather than the OS tmpdir) so the final `fs::rename` is
    // same-filesystem and therefore atomic on POSIX + Windows.
    let parent = out.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).with_context(|| {
        format!("create parent directory `{}` for deploy package", parent.display())
    })?;
    let stage = tempfile::Builder::new()
        .prefix(".corvid-deploy-package-stage-")
        .tempdir_in(parent)
        .with_context(|| {
            format!(
                "create staging directory under `{}` for atomic deploy package write",
                parent.display()
            )
        })?;
    let stage_path = stage.path().to_path_buf();

    fs::write(stage_path.join("Dockerfile"), render_dockerfile_with_plan(plan, app))
        .context("write Dockerfile")?;

    let source_sha256 = corvid_hex::encode(&Sha256::digest(&source_bytes));
    // Slice 33Q12b (maintainer-as-reviewer-2026-06-05 P3.3) — OCI
    // metadata uses POSIX-style forward-slash paths. On Windows,
    // `Path::display()` produces a mix of `/` and `\` depending on
    // what was in the path's internal representation
    // (`C:/Users/.../Temp/app\\src\\main.cor` is the literal output
    // the trial reviewer saw). The mixed separator reads strangely
    // in OCI metadata that downstream tools (image registries,
    // SBOM viewers, attestation parsers) expect to be POSIX-shaped.
    // Normalize at the OCI boundary; the on-disk path stays
    // platform-native everywhere else.
    let source_for_oci = source.display().to_string().replace('\\', "/");
    let metadata = OciMetadata {
        image: app_name,
        labels: OciLabels {
            title: app_name,
            source: source_for_oci,
            app: app_name,
            source_sha256: source_sha256.clone(),
        },
    };
    let metadata_json =
        serde_json::to_string_pretty(&metadata).context("serialize OCI metadata")?;
    fs::write(stage_path.join("oci-labels.json"), &metadata_json).context("write OCI metadata")?;
    fs::write(stage_path.join("env.schema.json"), render_env_schema(plan)).context("write env schema")?;
    fs::write(stage_path.join("health.json"), render_health_config(plan)).context("write health config")?;
    fs::write(stage_path.join("migrate.sh"), render_migration_runner(plan))
        .context("write migration runner")?;
    fs::write(
        stage_path.join("startup-checks.md"),
        render_startup_checks(plan),
    )
    .context("write startup checks")?;
    let attestation =
        render_attestation(app_name, &metadata_json, cdylib_sha256.as_deref(), &signing_key)?;
    fs::write(stage_path.join("build-attestation.dsse.json"), attestation)
        .context("write build attestation")?;
    // 43M: SPDX SBOM accompanies every deploy package so the
    // shipped image carries a machine-readable inventory of what
    // it was built from. Promotes `deploy.sbom_completeness` to
    // RuntimeChecked once the completeness adversarial test lands
    // in 43V.
    let sbom = render_spdx_sbom(app_name, &source_sha256)?;
    fs::write(stage_path.join("sbom.spdx.json"), sbom).context("write SPDX SBOM")?;
    fs::write(stage_path.join("VERIFY.md"), render_verify_docs())
        .context("write verification docs")?;

    // 33Q15: all writes succeeded in the stage. Atomically swap into
    // `out`. If `out` already exists from a prior run, remove it
    // FIRST so leftover files from a previous shape don't leak into
    // the new bundle (Dockerfile / oci-labels / etc. get overwritten
    // by the rename, but a stale file at a path the new bundle no
    // longer emits would persist without the explicit cleanup).
    if out.exists() {
        fs::remove_dir_all(out).with_context(|| {
            format!("remove prior deploy package `{}` before atomic replace", out.display())
        })?;
    }
    // Disarm the TempDir guard so its Drop doesn't try to delete the
    // path we're about to rename — `keep()` returns the path and
    // converts the TempDir into a no-op-on-drop handle.
    let staged = stage.keep();
    fs::rename(&staged, out).with_context(|| {
        format!(
            "atomically rename staged deploy package `{}` -> `{}`",
            staged.display(),
            out.display()
        )
    })?;

    println!("deploy package: {}", out.display());
    println!("dockerfile: {}", out.join("Dockerfile").display());
    println!("oci metadata: {}", out.join("oci-labels.json").display());
    println!("env schema: {}", out.join("env.schema.json").display());
    println!("health config: {}", out.join("health.json").display());
    println!("sbom: {}", out.join("sbom.spdx.json").display());
    println!(
        "attestation: {}",
        out.join("build-attestation.dsse.json").display()
    );
    Ok(())
}

/// 43N: distroless runtime base image. `gcr.io/distroless/python3-debian12`
/// includes libc + ca-certificates + the dynamic-linker but no shell,
/// no package manager, no setuid binaries — every byte the runtime
/// image carries is byte the runtime needs. The full distroless image
/// is ~25 MB; the Corvid binary itself is ~20-40 MB depending on
/// features enabled. Combined runtime image lands well under the
/// 80 MB Phase-43 budget.
///
/// HEALTHCHECK uses `corvid check` against the app's source as the
/// liveness probe — if `corvid` cannot lex/parse/typecheck the
/// shipped source, the binary is broken regardless of HTTP state.
/// The release a packaged app's image installs by default: a hosted build's
/// own release tag; for a CLI built from source, the first published
/// nightly that contains its commit, as `containing-<date>-<commit>`, which
/// the Dockerfile resolves when the image is built. Nightlies are built once
/// a day, so a nightly named for the CLI's own commit rarely exists. A build
/// without commit metadata takes the newest nightly.
pub(crate) fn default_corvid_version() -> String {
    let build_sha = env!("CORVID_BUILD_SHA");
    let build_date = env!("CORVID_BUILD_DATE");
    if let Some(tag) = option_env!("CORVID_RELEASE_TAG") {
        tag.to_owned()
    } else if build_sha == "unknown" || build_date == "unknown" {
        "nightly".to_string()
    } else {
        format!("containing-{build_date}-{build_sha}")
    }
}

pub(super) fn render_dockerfile_with_plan(plan: DeploymentPlan<'_>, app_root: &Path) -> String {
    // The connector mode the deploy stated, when the program has connectors.
    let mode_args: String = plan.needs.serve_mode_args().iter().map(|arg| format!(", \"{arg}\"")).collect();
    // The build context is the user's STANDALONE app dir, not the
    // Corvid monorepo. Pre-2026-06-04 this rendered a Dockerfile that
    // assumed monorepo layout (`cargo build -p corvid-cli`, `COPY
    // examples/backend/<app>`, `COPY std std`) — that broke for every
    // standalone deployment, surfaced by the first 33M friends-and-
    // family trial report at
    // `docs/external-trials/cli-runtime-trial-report-2026-06-04.md`.
    //
    // The first replacement at commit 1455b6c referenced
    // `ghcr.io/micrurus-ai/corvid:${CORVID_VERSION}` as the runtime
    // base — but NO ci workflow ever publishes that image (`release.yml`
    // only uploads tarballs to GitHub Releases), so every `docker
    // build` failed at step 1 with `manifest unknown`. That bug was
    // self-audited within the same session before any reviewer hit
    // it; the shipped layout below uses the actual infrastructure
    // that DOES exist: the GitHub Release tarball
    // `corvid-x86_64-unknown-linux-gnu.tar.gz` that `release.yml`
    // builds on every `v*.*.*` tag and `install/install.sh`
    // downloads from `github.com/<repo>/releases/latest/download/...`.
    //
    // The shipped layout:
    //
    //   - Stage 1 (`corvid-installer`): `debian:bookworm-slim` +
    //     curl, fetch the GitHub Release tarball matching
    //     `CORVID_VERSION` (default `latest` = `releases/latest`),
    //     extract to `/opt/`.
    //   - Stage 2 (`distroless`): COPY the corvid binary + std/
    //     dir from stage 1 into a small runtime. Set
    //     `CORVID_HOME=/opt/corvid` so stdlib resolution works.
    //   - COPY only the user's app sources from the local working
    //     directory (`src/`, `corvid.toml`, `migrations/`,
    //     `evals/`, `traces/`) into `/app/` — no monorepo paths,
    //     no recursive bind of the whole tree.
    //   - The healthcheck and CMD use `/app/src/main.cor` (the
    //     standard standalone layout `corvid new` produces).
    //   - CMD is `corvid serve --listen 0.0.0.0:8000` so the
    //     container exposes the HTTP server every orchestrator
    //     healthcheck path expects.
    //
    // Caveat (filed as `35V2-P33-release-archive-staticlib`): the
    // current release tarball does NOT include `libcorvid_native_runtime.a`.
    // A container that needs to RUN `corvid build --target=cdylib`
    // at runtime would hit the missing-staticlib path. The CMD here
    // is `corvid serve` (interpreter dispatch — does NOT need the
    // staticlib), so the deploy-package path works without it; if a
    // future deploy variant needs in-container codegen, the release
    // archive must ship the staticlib alongside the binary.
    //
    let default_corvid_version = default_corvid_version();

    // Slice 33Q4 (anonymous-2026-06-04 round-2 P3.a): COPY lines for
    // optional paths (`migrations/`, `evals/`, `traces/`, `tools.py`)
    // are emitted ONLY when the path exists in the app root at
    // render time. Pre-33Q4 the renderer unconditionally emitted
    // COPY lines for all five paths, which broke `docker build` for
    // every bare `corvid new` app (which has none of the four
    // optional paths) — the trial reviewer hit the failure at
    // P3.a. The presence check uses `Path::is_dir` / `Path::is_file`
    // against `app_root` rather than relying on operator post-edit;
    // shipping a Dockerfile that needs hand-editing to build is the
    // anti-pattern the reviewer flagged.
    //
    // `tools.py` is COPYed when present so the 33Q1b tools.py
    // autoloader has its module file to import inside the container.
    // The container's working dir is `/app`, so `tools.py` lands
    // next to `corvid.toml` and `corvid serve src/main.cor`'s
    // tools.py walk (`<source_parent>/tools.py` or
    // `<source_parent_parent>/tools.py`) finds it at the project
    // root.
    let mut copy_lines = String::new();
    copy_lines.push_str("COPY src ./src\n");
    // `corvid.toml` is optional too: an app that declares its models and
    // prices in source has none, and copying a missing file fails the build.
    if app_root.join("corvid.toml").is_file() {
        copy_lines.push_str("COPY corvid.toml ./corvid.toml\n");
    }
    if app_root.join("tools.py").is_file() {
        copy_lines.push_str("COPY tools.py ./tools.py\n");
    }
    // A Python file the program imports by path. One under `src` is copied
    // with it.
    let mut sources = Vec::new();
    if app_root.join("src").is_dir() && crate::build_cmd::web::collect(app_root, Path::new("src"), &["cor"], &mut sources).is_ok() {
        let sources = sources.into_iter().map(|file| app_root.join(file));
        for file in corvid_driver::python_files_imported_by(app_root, sources) {
            if !file.starts_with("src") {
                let file = file.to_string_lossy().replace('\\', "/");
                // The JSON form takes a name with a space in it.
                copy_lines.push_str(&format!("COPY {}\n", serde_json::json!([file, format!("./{file}")])));
            }
        }
    }
    for optional_dir in &["migrations", "evals", "traces"] {
        if app_root.join(optional_dir).is_dir() {
            copy_lines.push_str(&format!("COPY {optional_dir} ./{optional_dir}\n"));
        }
    }
    let copy_block = copy_lines.trim_end();
    let app_name = plan.app_name;
    let container_entrypoint = plan.container_entrypoint;
    let port = plan.port;
    let rust_graph = RUST_DEPENDENCY_GRAPH;

    format!(
        r#"# syntax=docker/dockerfile:1
#
# Hosted builds use the release that produced this CLI. A CLI built from
# source pins the first published nightly that contains its commit
# (`containing-<date>-<commit>`), found when the image is built.
# Override with `--build-arg CORVID_VERSION=<tag>` to select another release.
ARG CORVID_VERSION={default_corvid_version}
ARG CORVID_REPO=Micrurus-Ai/Corvid-lang
ARG CORVID_DISTRIBUTION=corvid-installer

FROM debian:bookworm-slim AS corvid-installer
ARG CORVID_VERSION
ARG CORVID_REPO
ARG TARGETARCH
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates \
 && rm -rf /var/lib/apt/lists/*
RUN set -eux; \
    case "$TARGETARCH" in amd64) target=x86_64-unknown-linux-gnu ;; arm64) target=aarch64-unknown-linux-gnu ;; *) exit 1 ;; esac; \
    asset=corvid-${{target}}.tar.gz; \
    if [ "$CORVID_VERSION" = "latest" ]; then \
      url="https://github.com/${{CORVID_REPO}}/releases/latest/download/${{asset}}"; \
    elif [ "$CORVID_VERSION" = "nightly" ]; then \
      # Mirror `install/install.sh`'s nightly resolver: query the GitHub Releases \
      # API and pull the first `tag_name` matching `nightly-*`. No jq dep — \
      # grep + sed since `jq` isn't in the install stage. \
      api="https://api.github.com/repos/${{CORVID_REPO}}/releases?per_page=30"; \
      api_body="$(curl -fsSL --proto '=https' --tlsv1.2 "$api")"; \
      nightly_tag="$(printf '%s\n' "$api_body" \
        | grep -E '"tag_name"[[:space:]]*:[[:space:]]*"nightly-[^"]+"' \
        | head -n 1 \
        | sed -E 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/')"; \
      if [ -z "$nightly_tag" ]; then \
        echo "no nightly-* release found via GitHub API; override CORVID_VERSION explicitly" >&2; \
        exit 1; \
      fi; \
      url="https://github.com/${{CORVID_REPO}}/releases/download/${{nightly_tag}}/${{asset}}"; \
    elif [ "${{CORVID_VERSION#containing-}}" != "$CORVID_VERSION" ]; then \
      # A CLI built from source: the first published nightly, on or after \
      # its build date, whose commit contains the CLI's, asked of GitHub's \
      # compare API. None yet is a stop, never a different release. \
      pinned="${{CORVID_VERSION#containing-}}"; since="${{pinned%-*}}"; sha="${{pinned##*-}}"; \
      api="https://api.github.com/repos/${{CORVID_REPO}}"; \
      tags="$(curl -fsSL --proto '=https' --tlsv1.2 "$api/releases?per_page=100" \
        | grep -E '"tag_name"[[:space:]]*:[[:space:]]*"nightly-[^"]+"' \
        | sed -E 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/' | sort)"; \
      chosen=""; \
      for tag in $tags; do \
        stamp="${{tag#nightly-}}"; day="${{stamp%-*}}"; tag_sha="${{stamp##*-}}"; \
        if [ "$day" \< "$since" ]; then continue; fi; \
        status="$(curl -fsSL --proto '=https' --tlsv1.2 "$api/compare/${{sha}}...${{tag_sha}}" \
          | grep -m1 -E '"status"[[:space:]]*:' | sed -E 's/.*"status"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/')"; \
        if [ "$status" = "ahead" ] || [ "$status" = "identical" ]; then chosen="$tag"; break; fi; \
      done; \
      if [ -z "$chosen" ]; then \
        echo "no published nightly contains commit $sha yet: nightlies are built daily at 02:37 UTC from main. Pass --build-arg CORVID_VERSION=<tag> to choose a release." >&2; \
        exit 1; \
      fi; \
      url="https://github.com/${{CORVID_REPO}}/releases/download/${{chosen}}/${{asset}}"; \
    else \
      url="https://github.com/${{CORVID_REPO}}/releases/download/${{CORVID_VERSION}}/${{asset}}"; \
    fi; \
    curl -fsSL --proto '=https' --tlsv1.2 -o /tmp/corvid.tar.gz "$url"; \
    # The archive is checked against the SHA-256 its release publishes \
    # beside it before anything is unpacked, as the installers do. \
    sums="${{url%/*}}/SHA256SUMS.txt"; \
    curl -fsSL --proto '=https' --tlsv1.2 -o /tmp/SHA256SUMS.txt "$sums" \
      || {{ echo "could not download $sums, the release's checksums, so $asset cannot be checked" >&2; exit 1; }}; \
    expected="$(awk -v name="$asset" '$2 == name || $2 == "*" name {{ print $1; exit }}' /tmp/SHA256SUMS.txt)"; \
    if [ -z "$expected" ]; then echo "$sums lists no checksum for $asset" >&2; exit 1; fi; \
    actual="$(sha256sum /tmp/corvid.tar.gz | cut -d ' ' -f 1)"; \
    if [ "$actual" != "$expected" ]; then \
      echo "the downloaded $asset has SHA-256 $actual, but its release says $expected; the image was not built" >&2; \
      exit 1; \
    fi; \
    mkdir -p /opt; \
    tar -xzC /opt -f /tmp/corvid.tar.gz; \
    mv "/opt/corvid-${{target}}" /opt/corvid; \
    test -x /opt/corvid/bin/corvid

FROM ${{CORVID_DISTRIBUTION}} AS corvid-distribution

FROM debian:bookworm-slim AS python-runtime
RUN apt-get update && apt-get install -y --no-install-recommends libpython3.11 \
 && cp -L /usr/lib/*-linux-gnu/libpython3.11.so.1.0 /libpython3.11.so.1.0
# Older releases can omit the Python package, the dependency inventory or
# the graph of how its Rust crates depend on each other.
RUN --mount=from=corvid-distribution,source=/opt/corvid,target=/distribution \
    set -eu; mkdir /licenses /runtime-py /python-plugin; \
    if [ -f /distribution/lib/libcorvid_python.so ]; then \
        cp /distribution/lib/libcorvid_python.so /python-plugin/; \
    fi; \
    if [ -d /distribution/runtime-py/corvid_runtime ]; then \
        cp -R /distribution/runtime-py/corvid_runtime /runtime-py/; \
    fi; \
    for file in /distribution/LICENSE* /distribution/lib/corvid-rust-notices.txt /distribution/lib/{rust_graph}; do \
        if [ -f "$file" ]; then cp "$file" /licenses/; fi; \
    done

FROM gcr.io/distroless/python3-debian12
COPY --from=python-runtime /libpython3.11.so.1.0 /usr/lib/libpython3.11.so.1.0
COPY --from=python-runtime /licenses/ /usr/share/doc/corvid/
COPY --from=python-runtime /runtime-py/ /opt/corvid/runtime-py/
# Python on demand: the plugin `corvid` opens on the first Python call,
# from `<binary>/../lib/`.
COPY --from=python-runtime /python-plugin/ /usr/local/lib/
ENV PYTHONPATH=/opt/corvid/runtime-py
LABEL org.opencontainers.image.title="{app_name}"
LABEL dev.corvid.app="{app_name}"
ENV CORVID_HOME=/opt/corvid
WORKDIR /app

COPY --from=corvid-distribution /opt/corvid/bin/corvid /usr/local/bin/corvid
COPY --from=corvid-distribution /opt/corvid/std /opt/corvid/std

# User app sources. `src/` is always emitted; `corvid.toml`,
# `tools.py`, `migrations/`, `evals/`, and `traces/` are emitted ONLY
# when present when this file was written.
{copy_block}

HEALTHCHECK --interval=30s --timeout=10s --retries=3 \
    CMD ["/usr/local/bin/corvid", "check", "{container_entrypoint}"]
ENTRYPOINT ["/usr/local/bin/corvid"]
CMD ["serve", "{container_entrypoint}", "--listen", "0.0.0.0:{port}"{mode_args}]
"#
    )
}

/// The variables the running app reads, each with what reads it: the
/// program's own requirements, never a template's.
pub(super) fn render_env_schema(plan: DeploymentPlan<'_>) -> String {
    let required: serde_json::Map<String, serde_json::Value> = plan
        .needs
        .variables
        .iter()
        .map(|v| (v.name.clone(), serde_json::Value::String(v.reader.clone())))
        .collect();
    let mut schema = serde_json::to_string_pretty(&serde_json::json!({ "required": required }))
        .expect("env schema serializes");
    schema.push('\n');
    schema
}

/// The health and readiness routes `corvid serve` answers.
pub(super) fn render_health_config(plan: DeploymentPlan<'_>) -> String {
    let mut config = serde_json::to_string_pretty(&serde_json::json!({
        "health": plan.health_path,
        "readiness": plan.readiness_path,
    }))
    .expect("health config serializes");
    config.push('\n');
    config
}

/// Applies the app's migrations to each database it declares, at the
/// location the program names, before the server starts.
pub(super) fn render_migration_runner(plan: DeploymentPlan<'_>) -> String {
    let migrations_dir = plan.migrations_dir;
    let mut script = String::from("#!/usr/bin/env sh\nset -eu\n");
    if plan.needs.databases.is_empty() {
        script.push_str("# The program declares no database, so there is nothing to migrate.\n");
    }
    for database in &plan.needs.databases {
        let target = DeployNeeds::migrate_database_arg(database);
        script.push_str(&format!(
            "# database `{name}`\ncorvid migrate status --dir {migrations_dir} --database {target}\n\
             corvid migrate up --dir {migrations_dir} --database {target}\n",
            name = database.name
        ));
    }
    script
}

/// What an operator checks before the app takes traffic, from the
/// program's own requirements.
pub(super) fn render_startup_checks(plan: DeploymentPlan<'_>) -> String {
    let project_entrypoint = plan.project_entrypoint;
    let migrations_dir = plan.migrations_dir;
    let mut checks = format!("# Startup Checks\n\n- `corvid check {project_entrypoint}`\n");
    for database in &plan.needs.databases {
        checks.push_str(&format!(
            "- `corvid migrate status --dir {migrations_dir} --database {}` (database `{}`)\n",
            DeployNeeds::migrate_database_arg(database),
            database.name
        ));
    }
    for variable in &plan.needs.variables {
        checks.push_str(&format!("- `{}` is set ({})\n", variable.name, variable.reader));
    }
    if let Some(mode) = plan.needs.connector_mode {
        checks.push_str(&format!("- connectors run in `{}` mode (`--mode {}`)\n", mode.as_str(), mode.as_str()));
    }
    checks
}

/// Where the image keeps the graph of the Rust crates its `corvid` links,
/// with which depends on which, as the release archive ships it in `lib/`
/// (`install/rust_notices.py` writes it).
pub(super) const RUST_DEPENDENCY_GRAPH: &str = "corvid-rust-dependencies.json";
pub(super) const IMAGE_RUST_DEPENDENCY_GRAPH: &str = "/usr/share/doc/corvid/corvid-rust-dependencies.json";

/// Render the deploy package's SPDX 2.3 JSON SBOM: the app's Corvid source
/// (by SHA-256) and the Corvid release the image runs. That release is
/// the one the Dockerfile pins by default, which for a CLI built from
/// source is found only when the image is built, so the Rust crates it
/// links are not copied here: the image carries the release's own graph
/// of them, versions and relationships, at [`IMAGE_RUST_DEPENDENCY_GRAPH`],
/// and the runtime package refers to it.
pub(super) fn render_spdx_sbom(app_name: &str, source_sha256: &str) -> Result<String> {
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .context("format SBOM timestamp")?;
    let corvid_version = env!("CARGO_PKG_VERSION");
    let runtime_release = default_corvid_version();
    let namespace = format!(
        "https://corvid-lang.org/spdx/{app_name}/{source_sha256}"
    );
    let sbom = serde_json::json!({
        "spdxVersion": "SPDX-2.3",
        "dataLicense": "CC0-1.0",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": format!("corvid-deploy-{app_name}"),
        "documentNamespace": namespace,
        "creationInfo": {
            "created": now,
            "creators": [format!("Tool: corvid-cli-{corvid_version}")],
            "licenseListVersion": "3.21",
        },
        "packages": [
            {
                "SPDXID": "SPDXRef-App-Source",
                "name": format!("{app_name}-source"),
                "downloadLocation": "NOASSERTION",
                "versionInfo": source_sha256,
                "filesAnalyzed": false,
                "checksums": [
                    {
                        "algorithm": "SHA256",
                        "checksumValue": source_sha256,
                    },
                ],
                "licenseConcluded": "NOASSERTION",
                "licenseDeclared": "NOASSERTION",
                "copyrightText": "NOASSERTION",
            },
            {
                "SPDXID": "SPDXRef-Corvid-Runtime",
                "name": "corvid",
                "downloadLocation": CORVID_REPOSITORY_URL,
                "versionInfo": runtime_release,
                "comment": format!(
                    "The Corvid release the image is built from unless `--build-arg CORVID_VERSION` names another. \
                     The Rust crates it links, with their versions and which depends on which, are in the image at {IMAGE_RUST_DEPENDENCY_GRAPH}."
                ),
                "externalRefs": [
                    {
                        "referenceCategory": "OTHER",
                        "referenceType": "corvid-rust-dependency-graph",
                        "referenceLocator": IMAGE_RUST_DEPENDENCY_GRAPH,
                    },
                ],
                "filesAnalyzed": false,
                "licenseConcluded": "NOASSERTION",
                "licenseDeclared": "NOASSERTION",
                "copyrightText": "NOASSERTION",
            },
        ],
        "relationships": [
            {
                "spdxElementId": "SPDXRef-DOCUMENT",
                "relationshipType": "DESCRIBES",
                "relatedSpdxElement": "SPDXRef-App-Source",
            },
            {
                "spdxElementId": "SPDXRef-App-Source",
                "relationshipType": "DEPENDS_ON",
                "relatedSpdxElement": "SPDXRef-Corvid-Runtime",
            },
        ],
    });
    serde_json::to_string_pretty(&sbom).context("serialize SPDX SBOM")
}

pub(super) fn render_attestation(
    app_name: &str,
    metadata_json: &str,
    cdylib_sha256: Option<&str>,
    signing_key: &corvid_abi::SigningKey,
) -> Result<String> {
    // 33Q11: the signing key is now loaded by `run_package` up-front
    // so we don't read the env here. Pre-33Q11 this function did the
    // `std::env::var(...)` itself, which deferred the env failure
    // until after 6 files had been written into `out/` — leaving a
    // partial deploy package on disk when the env was missing.
    //
    // 43O: payload carries the attestation-chain anchor. When
    // `cdylib_sha256` is `Some`, the deploy attestation binds to
    // the exact cdylib bytes that ship in the image — the cdylib
    // itself carries its `corvid claim --explain` embedded
    // attestation, so the chain `claim --explain → cdylib bytes →
    // deploy attestation` cannot drift without changing one of
    // the digests. `chain_status` is the explicit honesty marker:
    // `"complete"` when bound, `"incomplete"` when the operator
    // skipped `--cdylib`.
    let (chain_status, cdylib_field) = match cdylib_sha256 {
        Some(digest) => ("complete", format!("\"{digest}\"")),
        None => ("incomplete", "null".to_string()),
    };
    let payload = format!(
        "{{\"schema\":\"corvid.deploy.attestation.v1\",\
         \"app\":\"{app_name}\",\
         \"chain_status\":\"{chain_status}\",\
         \"cdylib_sha256\":{cdylib_field},\
         \"oci\":{metadata_json}}}"
    );
    let envelope = sign_envelope(
        payload.as_bytes(),
        "application/vnd.corvid.deploy.attestation.v1+json",
        signing_key,
        "deploy-package",
    );
    serde_json::to_string_pretty(&envelope).context("serialize deploy attestation")
}

pub(super) fn render_verify_docs() -> &'static str {
    r#"# Deploy Package Verification

`build-attestation.dsse.json` is a DSSE envelope over the package's OCI metadata.

Verification requirements:

- Payload type: `application/vnd.corvid.deploy.attestation.v1+json`
- Signing key source: `CORVID_DEPLOY_SIGNING_KEY` during packaging
- The payload's source SHA-256 must match `oci-labels.json`
- The image/app label must match the packaged app directory
"#
}
