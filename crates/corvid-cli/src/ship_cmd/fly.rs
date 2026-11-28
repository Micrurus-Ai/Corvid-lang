//! The Fly.io adapter (B43 SH-2a): `corvid ship --to fly`.
//!
//! Drives `flyctl` (found on `PATH`, or at `CORVID_FLYCTL`). Each step is
//! printed before it runs. Secret values go to `fly secrets import` on
//! stdin, never as arguments, so they reach no process list, output or log.
//! The app's name and who may reach it are recorded in
//! `target/ship/fly.json`, so a later deploy reuses both.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::ShipPlan;

/// Who may reach the deployed app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Access {
    /// Fly's public IPs: anyone with the URL.
    Public,
    /// No public IPs: only the organization's private network.
    Private,
}

impl Access {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "public" => Ok(Self::Public),
            "private" => Ok(Self::Private),
            other => bail!("unknown `--access {other}`; valid: `public`, `private`"),
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Public => "reachable by anyone with the URL",
            Self::Private => "reachable only on your Fly organization's private network",
        }
    }
}

/// What the last deploy of this app chose, kept for the next one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FlyRecord {
    pub app: String,
    pub access: Access,
}

/// The developer's choices for this deploy, from the command line.
pub(crate) struct FlyOptions<'a> {
    pub name: Option<&'a str>,
    pub access: Option<Access>,
    pub yes: bool,
}

fn record_path(app: &Path) -> PathBuf {
    app.join("target").join("ship").join("fly.json")
}

fn read_record(app: &Path) -> Result<Option<FlyRecord>> {
    let path = record_path(app);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("read `{}`", path.display()))?;
    Ok(Some(serde_json::from_str(&text).with_context(|| format!("parse `{}`", path.display()))?))
}

/// `flyctl`, as `CORVID_FLYCTL` names it or found on `PATH`.
struct Flyctl {
    program: PathBuf,
}

impl Flyctl {
    fn locate() -> Self {
        Self { program: std::env::var_os("CORVID_FLYCTL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("flyctl")) }
    }

    /// Runs `flyctl args`, with `stdin` written to it when given. Fails
    /// naming the command (never a secret value, which only travels on
    /// stdin).
    fn run(&self, args: &[&str], stdin: Option<&str>, quiet: bool) -> Result<bool> {
        let mut command = Command::new(&self.program);
        command.args(args).stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        if quiet {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "`corvid ship --to fly` drives Fly's CLI, and `{}` is not installed. Install it \
                     (https://fly.io/docs/flyctl/install/) and run `fly auth login`, or set \
                     `CORVID_FLYCTL` to its path.",
                    self.program.display()
                )
            } else {
                anyhow::anyhow!("start `{}`: {error}", self.program.display())
            }
        })?;
        if let Some(input) = stdin {
            child.stdin.take().expect("piped stdin").write_all(input.as_bytes()).context("send to flyctl")?;
        }
        Ok(child.wait().context("wait for flyctl")?.success())
    }

    fn must(&self, args: &[&str], stdin: Option<&str>) -> Result<()> {
        if !self.run(args, stdin, false)? {
            bail!("`fly {}` failed; nothing after it ran", args.join(" "));
        }
        Ok(())
    }
}

/// Deploys the app at `app` to Fly.io, as `plan` and `options` describe.
/// Every refusal stops it before any `fly` command runs.
pub(crate) fn ship_to_fly(app: &Path, plan: &ShipPlan, options: &FlyOptions<'_>, confirm: &mut dyn FnMut(&str) -> bool) -> Result<u8> {
    if !plan.refusals.is_empty() {
        bail!("the plan has {} refusal(s); run `corvid ship --plan` to see them. Nothing was deployed.", plan.refusals.len());
    }
    if !plan.requirements.databases.is_empty() {
        bail!(
            "`corvid ship --to fly` does not deploy a program with databases yet ({}): SQLite needs a \
             Fly volume, or a redeploy loses its data, and Postgres creates a billed database. Both are \
             the next step (SH-2b). Use `corvid deploy paas` to write the files and set the storage up \
             yourself. Nothing was deployed.",
            plan.requirements.databases.iter().map(|db| format!("`{}`", db.name)).collect::<Vec<_>>().join(", ")
        );
    }
    let needs = plan.needs.as_ref().expect("a plan without refusals has its needs");
    let record = read_record(app)?;
    let name = match (options.name, &record) {
        (Some(name), _) => name.to_string(),
        (None, Some(record)) => record.app.clone(),
        (None, None) => bail!("the first deploy names the Fly app: pass `--name <app>`. Nothing was deployed."),
    };
    let access = match (options.access, &record) {
        (Some(access), _) => access,
        (None, Some(record)) => record.access,
        (None, None) => bail!(
            "who may reach the app is your decision: pass `--access public` (anyone with the URL) or \
             `--access private` (only your Fly organization's private network). Nothing was deployed."
        ),
    };

    let question = format!(
        "This publishes `{}` to Fly.io as `{name}`, {}. Continue? [y/N] ",
        plan.app_name,
        access.describe()
    );
    if !options.yes && !confirm(&question) {
        println!("Not deployed.");
        return Ok(1);
    }

    let out = app.join("target").join("ship");
    let (dockerfile, fly_toml) = crate::deploy_cmd::write_fly_files(app, &out, &name, needs)?;
    let flyctl = Flyctl::locate();

    if flyctl.run(&["status", "--app", &name], None, true)? {
        println!("  app {name} exists");
    } else {
        println!("  create app {name}            fly apps create {name}");
        flyctl.must(&["apps", "create", &name, "--yes"], None)?;
    }

    if !needs.variables.is_empty() {
        let mut lines = String::new();
        for variable in &needs.variables {
            let value = std::env::var(&variable.name).with_context(|| format!("`{}` is not set", variable.name))?;
            lines.push_str(&format!("{}={}\n", variable.name, value));
        }
        println!(
            "  set {} secret(s)              fly secrets import --stage   (values from this shell, sent on stdin)",
            needs.variables.len()
        );
        flyctl.must(&["secrets", "import", "--app", &name, "--stage"], Some(&lines))?;
    }

    let config = fly_toml.to_string_lossy().to_string();
    let dockerfile = dockerfile.to_string_lossy().to_string();
    let app_dir = app.to_string_lossy().to_string();
    let mut deploy: Vec<&str> =
        vec!["deploy", &app_dir, "--app", &name, "--config", &config, "--dockerfile", &dockerfile, "--remote-only", "--yes"];
    if access == Access::Private {
        deploy.push("--no-public-ips");
    }
    println!("  deploy                       fly deploy --remote-only{}", if access == Access::Private { " --no-public-ips" } else { "" });
    flyctl.must(&deploy, None)?;

    let record = FlyRecord { app: name.clone(), access };
    std::fs::write(record_path(app), serde_json::to_string_pretty(&record)? + "\n").context("record the deploy")?;
    match access {
        Access::Public => println!("Deployed: https://{name}.fly.dev"),
        Access::Private => println!("Deployed: `{name}`, reachable on your Fly private network as {name}.internal"),
    }
    Ok(0)
}
