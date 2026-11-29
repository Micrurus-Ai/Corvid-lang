//! The Fly.io adapter (B43 SH-2a): `corvid ship --to fly`.
//!
//! Drives `flyctl` (found on `PATH`, or at `CORVID_FLYCTL`). Each step is
//! printed before it runs. Secret values go to `fly secrets import` on
//! stdin, never as arguments, so they reach no process list, output or log.
//! The app's name, who may reach it, its region and its volume are
//! recorded in `target/ship/fly.json`, so a later deploy reuses them.
//!
//! An app that keeps files (a SQLite database, a traces folder) keeps them
//! on a Fly volume mounted at `/data` (SH-2b), created at the size the
//! developer states, and runs on one machine, since a volume belongs to
//! one machine.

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

/// The volume an app that keeps files is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VolumeChoice {
    /// Create a volume of this many GB.
    Create(u32),
    /// The app already has its volume `data`.
    Existing,
}

impl VolumeChoice {
    /// `--volume-size`: a whole number of GB (1 to 500, Fly's range), or
    /// `existing`.
    pub fn parse(value: &str) -> Result<Self> {
        if value == "existing" {
            return Ok(Self::Existing);
        }
        match value.trim_end_matches("gb").trim_end_matches("GB").parse::<u32>() {
            Ok(size) if (1..=500).contains(&size) => Ok(Self::Create(size)),
            _ => bail!("`--volume-size {value}` is not a size; pass a whole number of GB from 1 to 500, or `existing`"),
        }
    }
}

/// A Fly region code: three lowercase letters (`ams`, `iad`, `syd`).
fn parse_region(value: &str) -> Result<String> {
    if value.len() == 3 && value.bytes().all(|b| b.is_ascii_lowercase()) {
        Ok(value.to_string())
    } else {
        bail!("`--region {value}` is not a Fly region code; pass three lowercase letters, as `fly platform regions` lists them")
    }
}

/// What the last deploy of this app chose, kept for the next one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FlyRecord {
    pub app: String,
    pub access: Access,
    /// Absent in a record written before regions were asked (SH-2a).
    #[serde(default)]
    pub region: Option<String>,
    /// The volume the app was given, when it keeps files.
    #[serde(default)]
    pub volume: Option<VolumeChoice>,
}

/// The developer's choices for this deploy, from the command line.
pub(crate) struct FlyOptions<'a> {
    pub name: Option<&'a str>,
    pub access: Option<Access>,
    pub region: Option<&'a str>,
    pub volume: Option<VolumeChoice>,
    pub yes: bool,
}

/// Each file the app keeps whose location is not on the volume: what it
/// is, where it points, and the fix. A file outside `/data` lives in the
/// image, which every deploy replaces.
fn files_off_the_volume(needs: &crate::deploy_cmd::DeployNeeds, env: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    use corvid_ast::DatabaseLocation;
    let mount = crate::deploy_cmd::FLY_VOLUME_MOUNT;
    let on_volume = |path: &str| path.starts_with(&format!("{mount}/"));
    needs
        .kept_files
        .iter()
        .filter_map(|file| match &file.location {
            DatabaseLocation::Path(path) if on_volume(path) => None,
            DatabaseLocation::Path(path) => Some(format!(
                "{} is at `{path}`, which on Fly is inside the image and lost on every deploy. Read it \
                 from a variable, `location: env(\"NAME\")`, and set that variable to a path under `{mount}/`",
                file.what
            )),
            DatabaseLocation::Env(name) => match env(name) {
                Some(value) if on_volume(&value) => None,
                Some(value) => Some(format!(
                    "{} is at `{name}` = `{value}`, which on Fly is inside the image and lost on every \
                     deploy. Set `{name}` to a path under `{mount}/` for the deploy, such as `{name}={mount}/{}`",
                    file.what,
                    std::path::Path::new(&value).file_name().and_then(|n| n.to_str()).unwrap_or("data")
                )),
                // An unset variable is already one of the plan's refusals.
                None => None,
            },
        })
        .collect()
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
pub(crate) fn ship_to_fly(
    app: &Path,
    plan: &ShipPlan,
    options: &FlyOptions<'_>,
    env: &dyn Fn(&str) -> Option<String>,
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Result<u8> {
    if !plan.refusals.is_empty() {
        bail!("the plan has {} refusal(s); run `corvid ship --plan` to see them. Nothing was deployed.", plan.refusals.len());
    }
    let needs = plan.needs.as_ref().expect("a plan without refusals has its needs");
    let off_volume = files_off_the_volume(needs, env);
    if !off_volume.is_empty() {
        bail!(
            "the app keeps files a deploy would lose:\n{}\nNothing was deployed.",
            off_volume.iter().map(|problem| format!("  - {problem}")).collect::<Vec<_>>().join("\n")
        );
    }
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

    let region = match (options.region, record.as_ref().and_then(|record| record.region.as_deref())) {
        (Some(region), _) | (None, Some(region)) => parse_region(region)?,
        (None, None) => bail!(
            "where the app and its data run is your decision: pass `--region <code>`, one of the codes \
             `fly platform regions` lists (for example `ams`, `iad`, `syd`). Nothing was deployed."
        ),
    };
    let volume = if needs.keeps_files() {
        match (options.volume, record.as_ref().and_then(|record| record.volume)) {
            (Some(choice), _) | (None, Some(choice)) => Some(choice),
            (None, None) => bail!(
                "the app keeps files ({}), so it needs a Fly volume, which is billed by size. Pass \
                 `--volume-size <GB>` to create one, or `--volume-size existing` if the app already has a \
                 volume named `{}`. Nothing was deployed.",
                needs.kept_files.iter().map(|file| file.what.as_str()).collect::<Vec<_>>().join(", "),
                crate::deploy_cmd::FLY_VOLUME
            ),
        }
    } else {
        None
    };
    // A volume is created once: a later deploy finds it recorded.
    let create_volume = match (volume, record.as_ref().and_then(|record| record.volume)) {
        (Some(VolumeChoice::Create(size)), None) => Some(size),
        _ => None,
    };

    let storage = match (volume, create_volume) {
        (_, Some(size)) => format!(", with a {size} GB volume `{}` at {} for {}", crate::deploy_cmd::FLY_VOLUME, crate::deploy_cmd::FLY_VOLUME_MOUNT, kept_list(needs)),
        (Some(_), None) => format!(", keeping {} on its volume `{}`", kept_list(needs), crate::deploy_cmd::FLY_VOLUME),
        (None, _) => String::new(),
    };
    let question = format!(
        "This publishes `{}` to Fly.io as `{name}` in `{region}`, {}{storage}. Continue? [y/N] ",
        plan.app_name,
        access.describe()
    );
    if !options.yes && !confirm(&question) {
        println!("Not deployed.");
        return Ok(1);
    }

    let out = app.join("target").join("ship");
    let (dockerfile, fly_toml) = crate::deploy_cmd::write_fly_files(app, &out, &name, &region, needs)?;
    let flyctl = Flyctl::locate();

    if flyctl.run(&["status", "--app", &name], None, true)? {
        println!("  app {name} exists");
    } else {
        println!("  create app {name}            fly apps create {name}");
        flyctl.must(&["apps", "create", &name, "--yes"], None)?;
    }

    if let Some(size) = create_volume {
        let size = size.to_string();
        let step = format!("create volume {} ({size} GB)", crate::deploy_cmd::FLY_VOLUME);
        println!("  {step:<29}fly volumes create {} --region {region} --size {size}", crate::deploy_cmd::FLY_VOLUME);
        flyctl.must(
            &["volumes", "create", crate::deploy_cmd::FLY_VOLUME, "--app", &name, "--region", &region, "--size", &size, "--yes"],
            None,
        )?;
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
    // A volume belongs to one machine; a second would hold another copy.
    if volume.is_some() {
        deploy.push("--ha=false");
    }
    let step = if volume.is_some() { "deploy (one machine)" } else { "deploy" };
    println!(
        "  {step:<29}fly deploy --remote-only{}{}",
        if access == Access::Private { " --no-public-ips" } else { "" },
        if volume.is_some() { " --ha=false" } else { "" },
    );
    flyctl.must(&deploy, None)?;

    let record = FlyRecord { app: name.clone(), access, region: Some(region), volume };
    std::fs::write(record_path(app), serde_json::to_string_pretty(&record)? + "\n").context("record the deploy")?;
    match access {
        Access::Public => println!("Deployed: https://{name}.fly.dev"),
        Access::Private => println!("Deployed: `{name}`, reachable on your Fly private network as {name}.internal"),
    }
    Ok(0)
}

/// The files the app keeps, as a person reads them.
fn kept_list(needs: &crate::deploy_cmd::DeployNeeds) -> String {
    needs.kept_files.iter().map(|file| file.what.as_str()).collect::<Vec<_>>().join(" and ")
}
