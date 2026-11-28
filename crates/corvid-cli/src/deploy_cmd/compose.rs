//! corvid deploy compose: a Docker Compose file and its environment example.

use super::*;

pub fn run_compose(app: &Path, out: &Path) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let plan = DeploymentPlan::new(app_name);
    fs::create_dir_all(out)
        .with_context(|| format!("create compose deploy dir `{}`", out.display()))?;
    let context = relative_path(out, app)?;
    let dockerfile = out.join("Dockerfile");
    let dockerfile_from_context = relative_path(app, &dockerfile)?;
    fs::write(&dockerfile, render_dockerfile_with_plan(plan, app)).context("write Dockerfile")?;
    fs::write(
        out.join("docker-compose.yml"),
        render_compose(
            plan,
            &path_for_manifest(&context),
            &path_for_manifest(&dockerfile_from_context),
        ),
    )
        .context("write docker-compose.yml")?;
    fs::write(out.join(".env.example"), render_compose_env(app_name))
        .context("write compose env")?;
    println!(
        "compose manifest: {}",
        out.join("docker-compose.yml").display()
    );
    println!("env example: {}", out.join(".env.example").display());
    Ok(())
}

pub(super) fn render_compose(
    plan: DeploymentPlan<'_>,
    build_context: &str,
    dockerfile: &str,
) -> String {
    let app_name = plan.app_name;
    let port = plan.port;
    let container_entrypoint = plan.container_entrypoint;
    format!(
        r#"services:
  {app_name}:
    build:
      context: {build_context}
      dockerfile: {dockerfile}
    environment:
      CORVID_APP_ENV: local
      CORVID_CONNECTOR_MODE: mock
      CORVID_DATABASE_URL: sqlite:/data/{app_name}.db
      CORVID_TRACE_DIR: /data/traces
      CORVID_REQUIRE_APPROVALS: "true"
    ports:
      - "{port}:{port}"
    volumes:
      - {app_name}-data:/data
    healthcheck:
      test: ["CMD", "corvid", "check", "{container_entrypoint}"]
      interval: 30s
      timeout: 10s
      retries: 3

volumes:
  {app_name}-data:
"#
    )
}

pub(super) fn render_compose_env(app_name: &str) -> String {
    format!(
        r#"CORVID_APP_ENV=local
CORVID_CONNECTOR_MODE=mock
CORVID_DATABASE_URL=sqlite:target/{app_name}.db
CORVID_TRACE_DIR=target/traces
CORVID_REQUIRE_APPROVALS=true
"#
    )
}
