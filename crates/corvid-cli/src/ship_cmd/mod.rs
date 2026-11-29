//! `corvid ship`: deploy an app from what the program itself needs
//! (B43). The plan (`plan.rs`) is what `--plan` prints and what every
//! deploy checks first; each host is an adapter (`fly.rs`), and
//! `--image-only` builds the signed image for any other host (`image.rs`).

mod fly;
mod image;
mod plan;
pub(crate) use plan::*;

use std::io::{BufRead, Write};
use std::path::Path;

use anyhow::{bail, Result};

/// The choices `corvid ship` takes from the command line.
pub(crate) struct ShipArgs<'a> {
    pub plan: bool,
    pub connector_mode: Option<&'a str>,
    pub to: Option<&'a str>,
    pub name: Option<&'a str>,
    pub access: Option<&'a str>,
    pub region: Option<&'a str>,
    pub volume_size: Option<&'a str>,
    pub yes: bool,
    pub rollback: bool,
    pub image_only: bool,
    pub tag: Option<&'a str>,
}

pub(crate) fn cmd_ship(app: &Path, args: &ShipArgs<'_>) -> Result<u8> {
    let connector_mode = crate::run_cmd::parse_connector_mode(args.connector_mode)?;
    let env = |name: &str| std::env::var(name).ok();
    let plan = ShipPlan::read(app, connector_mode, &env)?;
    if args.plan {
        print!("{}", plan.render(&env));
        return Ok(if plan.refusals.is_empty() { 0 } else { 1 });
    }
    if args.rollback {
        bail!(
            "`corvid ship --rollback` is not built yet: it redeploys the previous release's image, and \
             waits until Fly's release listing is confirmed against a real account (SH-2c). Use \
             `fly releases` and `fly deploy --image <ref>` meanwhile."
        );
    }
    if args.image_only {
        if let Some(to) = args.to {
            bail!("`--image-only` builds an image and publishes nothing, so it takes no host; remove `--to {to}`.");
        }
        print!("{}", plan.render(&env));
        let app = app.canonicalize()?;
        return image::build_image(&app, &plan, args.tag);
    }
    if args.tag.is_some() {
        bail!("`--tag` names the image `--image-only` builds; pass `--image-only` with it.");
    }
    let Some(to) = args.to else {
        bail!(
            "name the host to deploy to: `--to fly`, or build the signed image for another host with \
             `--image-only`. To see what the deploy needs first, run `corvid ship --plan`."
        );
    };
    match to {
        "fly" => {
            print!("{}", plan.render(&env));
            let options = fly::FlyOptions {
                name: args.name,
                access: args.access.map(fly::Access::parse).transpose()?,
                region: args.region,
                volume: args.volume_size.map(fly::VolumeChoice::parse).transpose()?,
                yes: args.yes,
            };
            let app = app.canonicalize()?;
            fly::ship_to_fly(&app, &plan, &options, &env, &mut ask)
        }
        other => bail!("`--to {other}` is not a host Corvid deploys to yet; valid: `fly`"),
    }
}

/// Asks a yes-or-no question on the terminal; only `y` or `yes` is yes.
fn ask(question: &str) -> bool {
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}
