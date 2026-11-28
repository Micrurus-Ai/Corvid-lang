//! `corvid ship`: deploy an app from what the program itself needs
//! (B43). The plan (`plan.rs`) is what `--plan` prints and what every
//! deploy checks first; each host is an adapter.

mod plan;
pub(crate) use plan::*;

use std::path::Path;

use anyhow::Result;

pub(crate) fn cmd_ship(app: &Path, plan: bool, connector_mode: Option<&str>) -> Result<u8> {
    if !plan {
        eprintln!(
            "error: `corvid ship` deploys to a host through an adapter, and none is built yet \
             (Fly.io is next). Run `corvid ship --plan` to see what the deploy needs, or \
             `corvid deploy package|compose|paas|k8s|systemd` to write the deploy files."
        );
        return Ok(1);
    }
    let connector_mode = crate::run_cmd::parse_connector_mode(connector_mode)?;
    let env = |name: &str| std::env::var(name).ok();
    let plan = ShipPlan::read(app, connector_mode, &env)?;
    print!("{}", plan.render(&env));
    Ok(if plan.refusals.is_empty() { 0 } else { 1 })
}
