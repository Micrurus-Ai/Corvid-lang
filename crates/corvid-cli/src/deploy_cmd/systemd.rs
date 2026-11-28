//! corvid deploy systemd: a systemd service, sysusers and tmpfiles for one host.

use super::*;

pub fn run_systemd(app: &Path, out: &Path, connector_mode: Option<corvid_ast::ConnectorMode>) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let needs = DeployNeeds::for_app(app, connector_mode)?;
    let plan = DeploymentPlan::new(app_name, &needs);
    fs::create_dir_all(out)
        .with_context(|| format!("create systemd deploy dir `{}`", out.display()))?;
    fs::write(
        out.join(format!("{app_name}.service")),
        render_systemd_service(plan),
    )
    .context("write systemd service")?;
    fs::write(
        out.join(format!("{app_name}.sysusers")),
        render_systemd_sysusers(app_name),
    )
    .context("write sysusers")?;
    fs::write(
        out.join(format!("{app_name}.tmpfiles")),
        render_systemd_tmpfiles(app_name),
    )
    .context("write tmpfiles")?;
    fs::write(out.join(format!("{app_name}.env.example")), needs.env_example())
        .context("write systemd env example")?;
    println!(
        "systemd service: {}",
        out.join(format!("{app_name}.service")).display()
    );
    Ok(())
}

pub(super) fn render_systemd_service(plan: DeploymentPlan<'_>) -> String {
    let app_name = plan.app_name;
    let project_entrypoint = plan.project_entrypoint;
    let port = plan.port;
    let mode_args: String = plan.needs.serve_mode_args().iter().map(|arg| format!(" {arg}")).collect();
    // The variables the program reads come from an env file the operator
    // fills in (see `{app_name}.env.example`), never from this unit.
    let environment_file = if plan.needs.variables.is_empty() {
        String::new()
    } else {
        format!("EnvironmentFile=/etc/{app_name}/{app_name}.env\n")
    };
    format!(
        r#"[Unit]
Description=Corvid {app_name}
After=network-online.target
Wants=network-online.target

[Service]
User={app_name}
Group={app_name}
WorkingDirectory=/opt/corvid/{app_name}
{environment_file}ExecStart=/usr/local/bin/corvid serve {project_entrypoint} --listen 0.0.0.0:{port}{mode_args}
Restart=on-failure
RestartSec=5s

[Install]
WantedBy=multi-user.target
"#
    )
}

pub(super) fn render_systemd_sysusers(app_name: &str) -> String {
    format!("u {app_name} - \"Corvid {app_name}\" /var/lib/{app_name}\n")
}

pub(super) fn render_systemd_tmpfiles(app_name: &str) -> String {
    format!("d /var/lib/{app_name} 0750 {app_name} {app_name} -\nd /var/lib/{app_name}/traces 0750 {app_name} {app_name} -\n")
}
