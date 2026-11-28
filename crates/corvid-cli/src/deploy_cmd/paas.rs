//! corvid deploy paas: Fly.io and Render configuration for the packaged app.

use super::*;

pub fn run_paas(app: &Path, out: &Path) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let plan = DeploymentPlan::new(app_name);
    fs::create_dir_all(out)
        .with_context(|| format!("create paas deploy dir `{}`", out.display()))?;
    let dockerfile = out.join("Dockerfile");
    let dockerfile_from_app = relative_path(app, &dockerfile)?;
    let dockerfile_from_app = path_for_manifest(&dockerfile_from_app);
    fs::write(&dockerfile, render_dockerfile_with_plan(plan, app)).context("write Dockerfile")?;
    fs::write(out.join("fly.toml"), render_fly(plan, &dockerfile_from_app))
        .context("write fly.toml")?;
    fs::write(
        out.join("render.yaml"),
        render_render(plan, &dockerfile_from_app),
    )
    .context("write render.yaml")?;
    fs::write(out.join("secrets.example"), render_paas_secrets(app_name))
        .context("write paas secrets")?;
    println!("fly manifest: {}", out.join("fly.toml").display());
    println!("render manifest: {}", out.join("render.yaml").display());
    Ok(())
}

pub(super) fn render_fly(plan: DeploymentPlan<'_>, dockerfile: &str) -> String {
    let app_name = plan.app_name;
    let port = plan.port;
    let health_path = plan.health_path;
    format!(
        r#"app = "{app_name}"
primary_region = "iad"

[build]
  dockerfile = "{dockerfile}"

[env]
  CORVID_APP_ENV = "production"
  CORVID_CONNECTOR_MODE = "mock"
  CORVID_TRACE_DIR = "/data/traces"
  CORVID_REQUIRE_APPROVALS = "true"

[[mounts]]
  source = "{app_name}_data"
  destination = "/data"

[[services]]
  internal_port = {port}
  protocol = "tcp"

  [[services.ports]]
    port = 80
    handlers = ["http"]

  [[services.http_checks]]
    interval = "30s"
    timeout = "10s"
    method = "get"
    path = "{health_path}"
"#
    )
}

pub(super) fn render_render(plan: DeploymentPlan<'_>, dockerfile: &str) -> String {
    let app_name = plan.app_name;
    let health_path = plan.health_path;
    format!(
        r#"services:
  - type: web
    name: {app_name}
    env: docker
    dockerfilePath: {dockerfile}
    healthCheckPath: {health_path}
    envVars:
      - key: CORVID_APP_ENV
        value: production
      - key: CORVID_CONNECTOR_MODE
        value: mock
      - key: CORVID_TRACE_DIR
        value: /data/traces
      - key: CORVID_REQUIRE_APPROVALS
        value: "true"
      - key: CORVID_DATABASE_URL
        sync: false
"#
    )
}

pub(super) fn render_paas_secrets(app_name: &str) -> String {
    format!(
        r#"# Secrets for {app_name}
CORVID_DATABASE_URL=sqlite:/data/{app_name}.db
CORVID_DEPLOY_SIGNING_KEY=<hex-encoded-ed25519-seed>
"#
    )
}
