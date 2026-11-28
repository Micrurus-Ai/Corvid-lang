//! corvid deploy compose: a Docker Compose file and its environment example.

use super::*;

pub fn run_compose(app: &Path, out: &Path, connector_mode: Option<corvid_ast::ConnectorMode>) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let needs = DeployNeeds::for_app(app, connector_mode)?;
    let plan = DeploymentPlan::new(app_name, &needs);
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
    fs::write(out.join(".env.example"), render_compose_env(plan))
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
    let environment = plan.needs.compose_environment();
    format!(
        r#"services:
  {app_name}:
    build:
      context: {build_context}
      dockerfile: {dockerfile}
{environment}    ports:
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

/// The variables the app reads, for the operator to fill in `.env`.
pub(super) fn render_compose_env(plan: DeploymentPlan<'_>) -> String {
    plan.needs.env_example()
}
