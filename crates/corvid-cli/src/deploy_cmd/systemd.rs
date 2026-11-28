//! corvid deploy systemd: a systemd service, sysusers and tmpfiles for one host.

use super::*;

pub fn run_systemd(app: &Path, out: &Path) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let plan = DeploymentPlan::new(app_name);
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
    format!(
        r#"[Unit]
Description=Corvid {app_name}
After=network-online.target
Wants=network-online.target

[Service]
User={app_name}
Group={app_name}
WorkingDirectory=/opt/corvid/{app_name}
Environment=CORVID_APP_ENV=production
Environment=CORVID_CONNECTOR_MODE=mock
Environment=CORVID_DATABASE_URL=sqlite:/var/lib/{app_name}/{app_name}.db
Environment=CORVID_TRACE_DIR=/var/lib/{app_name}/traces
Environment=CORVID_REQUIRE_APPROVALS=true
ExecStart=/usr/local/bin/corvid serve {project_entrypoint} --listen 0.0.0.0:{port}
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
