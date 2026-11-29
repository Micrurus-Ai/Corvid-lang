//! corvid deploy paas: Fly.io and Render configuration for the packaged app.

use super::*;

pub fn run_paas(app: &Path, out: &Path, connector_mode: Option<corvid_ast::ConnectorMode>) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let needs = DeployNeeds::for_app(app, connector_mode)?;
    let plan = DeploymentPlan::new(app_name, &needs);
    fs::create_dir_all(out)
        .with_context(|| format!("create paas deploy dir `{}`", out.display()))?;
    let dockerfile = out.join("Dockerfile");
    let dockerfile_from_app = relative_path(app, &dockerfile)?;
    let dockerfile_from_app = path_for_manifest(&dockerfile_from_app);
    fs::write(&dockerfile, render_dockerfile_with_plan(plan, app)).context("write Dockerfile")?;
    fs::write(out.join("fly.toml"), render_fly(plan, &dockerfile_from_app, None))
        .context("write fly.toml")?;
    fs::write(
        out.join("render.yaml"),
        render_render(plan, &dockerfile_from_app),
    )
    .context("write render.yaml")?;
    fs::write(out.join("secrets.example"), render_paas_secrets(plan))
        .context("write paas secrets")?;
    println!("fly manifest: {}", out.join("fly.toml").display());
    println!("render manifest: {}", out.join("render.yaml").display());
    Ok(())
}

/// Write the Dockerfile and `fly.toml` `corvid ship --to fly` deploys,
/// for the Fly app `fly_app`, into `out`: the same renderers `corvid
/// deploy paas` uses, so `ship` deploys exactly what `deploy` would write.
/// Returns the paths of the Dockerfile and `fly.toml`.
pub(crate) fn write_fly_files(
    app: &Path,
    out: &Path,
    fly_app: &str,
    region: &str,
    needs: &DeployNeeds,
) -> Result<(PathBuf, PathBuf)> {
    let plan = DeploymentPlan::new(fly_app, needs);
    fs::create_dir_all(out).with_context(|| format!("create ship dir `{}`", out.display()))?;
    let dockerfile = out.join("Dockerfile");
    let dockerfile_from_app = path_for_manifest(&relative_path(app, &dockerfile)?);
    fs::write(&dockerfile, render_dockerfile_with_plan(plan, app)).context("write Dockerfile")?;
    let fly_toml = out.join("fly.toml");
    fs::write(&fly_toml, render_fly(plan, &dockerfile_from_app, Some(region))).context("write fly.toml")?;
    Ok((dockerfile, fly_toml))
}

/// The volume an app that keeps files mounts, and where. Fly volume names
/// allow only lowercase letters, digits and underscores, and are per app.
pub(crate) const FLY_VOLUME: &str = "data";
pub(crate) const FLY_VOLUME_MOUNT: &str = "/data";

/// `fly.toml` for the app. `region` is where the app and its data run:
/// `corvid ship` passes the developer's choice; `corvid deploy paas`
/// writes a file the developer edits, so it passes `None` and the file
/// says the region must be chosen. A volume is mounted only for an app
/// that keeps files (a SQLite database, a traces folder).
pub(super) fn render_fly(plan: DeploymentPlan<'_>, dockerfile: &str, region: Option<&str>) -> String {
    let app_name = plan.app_name;
    let port = plan.port;
    let health_path = plan.health_path;
    // Fly keeps values out of fly.toml: each variable the program reads is
    // set with `fly secrets set`, listed here so none is forgotten.
    let secrets_note: String = if plan.needs.variables.is_empty() {
        String::new()
    } else {
        let mut note = String::from("\n# Set before the first deploy (values live in Fly's secret store):\n");
        for v in &plan.needs.variables {
            note.push_str(&format!("#   fly secrets set {}=...   ({})\n", v.name, v.reader));
        }
        note
    };
    let region = match region {
        Some(region) => format!("primary_region = \"{region}\"\n"),
        None => "# Where the app and its data run: choose your region (`fly platform regions`).\nprimary_region = \"iad\"\n".to_string(),
    };
    let mounts = if plan.needs.keeps_files() {
        let mut block = String::from("\n# The files the app keeps live on this volume, which outlives a deploy:\n");
        for file in &plan.needs.kept_files {
            block.push_str(&format!("#   {}\n", file.what));
        }
        block.push_str(&format!("[[mounts]]\n  source = \"{FLY_VOLUME}\"\n  destination = \"{FLY_VOLUME_MOUNT}\"\n"));
        block
    } else {
        String::new()
    };
    format!(
        r#"app = "{app_name}"
{region}
[build]
  dockerfile = "{dockerfile}"
{secrets_note}{mounts}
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
    // Each variable the program reads, as a secret Render asks for in its
    // dashboard (`sync: false`: never stored in this file).
    let env_vars: String = if plan.needs.variables.is_empty() {
        String::new()
    } else {
        let mut vars = String::from("    envVars:\n");
        for v in &plan.needs.variables {
            vars.push_str(&format!("      - key: {}\n        sync: false\n", v.name));
        }
        vars
    };
    format!(
        r#"services:
  - type: web
    name: {app_name}
    env: docker
    dockerfilePath: {dockerfile}
    healthCheckPath: {health_path}
{env_vars}"#
    )
}

/// The variables the app reads, for the operator to put in the host's
/// secret store.
pub(super) fn render_paas_secrets(plan: DeploymentPlan<'_>) -> String {
    format!("# Secrets for {}\n{}", plan.app_name, plan.needs.env_example())
}
