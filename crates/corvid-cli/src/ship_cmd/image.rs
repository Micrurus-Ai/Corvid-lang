//! `corvid ship --image-only` (B43 SH-1e): build the signed image the
//! deploy package describes, for a host Corvid has no adapter for.
//!
//! The deploy package is written to `target/ship/package`, the image is
//! built from its Dockerfile with the developer's container tool (`docker`,
//! or the one `CORVID_CONTAINER` names, such as `podman`), and a statement
//! signed with the deploy key binds the image's ID to the package's own
//! attestation. Nothing is pushed, so nothing is published: the developer
//! pushes the image to the registry of their choice.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use super::ShipPlan;

/// The payload type of the statement binding an image to its package.
pub(crate) const IMAGE_STATEMENT_TYPE: &str = "application/vnd.corvid.ship.image.v1+json";

/// The image's tag when the developer names none: the app and the first
/// twelve hex digits of its source's SHA-256, so a changed source is a
/// different tag.
fn default_tag(app: &Path, app_name: &str) -> Result<String> {
    let source = app.join("src").join("main.cor");
    let bytes = std::fs::read(&source).with_context(|| format!("read app source `{}`", source.display()))?;
    let digest = corvid_hex::encode(&Sha256::digest(&bytes));
    Ok(format!("{}:{}", app_name.to_ascii_lowercase(), &digest[..12]))
}

/// The container tool: `CORVID_CONTAINER`, else `docker` on `PATH`.
fn container_tool() -> PathBuf {
    std::env::var_os("CORVID_CONTAINER").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("docker"))
}

/// Builds the app at `app` into an image tagged `tag` (or the default),
/// signs a statement binding it to the deploy package, and prints both.
pub(crate) fn build_image(app: &Path, plan: &ShipPlan, tag: Option<&str>) -> Result<u8> {
    if !plan.refusals.is_empty() {
        bail!("the plan has {} refusal(s); run `corvid ship --plan` to see them. No image was built.", plan.refusals.len());
    }
    let needs = plan.needs.as_ref().expect("a plan without refusals has its needs");
    // The key is read first, so a missing one stops the build before any
    // file is written.
    let signing_key = crate::deploy_cmd::deploy_signing_key()?;
    let tag = match tag {
        Some(tag) => tag.to_string(),
        None => default_tag(app, &plan.app_name)?,
    };

    let package = app.join("target").join("ship").join("package");
    crate::deploy_cmd::run_package(app, &package, None, needs.connector_mode)?;

    let tool = container_tool();
    let id_file = package.join("image-id");
    let dockerfile = package.join("Dockerfile");
    println!("  build image {tag}   {} build --file {} --tag {tag}", tool.display(), dockerfile.display());
    let status = Command::new(&tool)
        .arg("build")
        .arg("--file")
        .arg(&dockerfile)
        .arg("--tag")
        .arg(&tag)
        .arg("--iidfile")
        .arg(&id_file)
        .arg(app)
        .status()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "`corvid ship --image-only` builds with a container tool, and `{}` is not installed. \
                     Install Docker or Podman, or set `CORVID_CONTAINER` to its path.",
                    tool.display()
                )
            } else {
                anyhow::anyhow!("start `{}`: {error}", tool.display())
            }
        })?;
    if !status.success() {
        bail!("`{} build` failed; no image statement was signed", tool.display());
    }
    let image_id = std::fs::read_to_string(&id_file)
        .with_context(|| format!("read the image ID `{}` wrote to `{}`", tool.display(), id_file.display()))?
        .trim()
        .to_string();
    if !image_id.starts_with("sha256:") {
        bail!("`{}` wrote `{image_id}` as the image ID, which is not a `sha256:` digest", tool.display());
    }

    let package_attestation = std::fs::read(package.join("build-attestation.dsse.json")).context("read the package attestation")?;
    let statement = serde_json::json!({
        "schema": "corvid.ship.image.v1",
        "app": plan.app_name,
        "tag": tag,
        "image_id": image_id,
        "package_attestation_sha256": corvid_hex::encode(&Sha256::digest(&package_attestation)),
    });
    let payload = serde_json::to_vec(&statement).context("serialize the image statement")?;
    let envelope = corvid_abi::sign_envelope(&payload, IMAGE_STATEMENT_TYPE, &signing_key, "deploy-package");
    let statement_path = package.join("image-attestation.dsse.json");
    std::fs::write(&statement_path, serde_json::to_string_pretty(&envelope)? + "\n").context("write the image statement")?;

    println!("Built `{tag}`, image {image_id}.");
    println!("Signed: {} (binds the image to the package attestation).", statement_path.display());
    println!("Nothing was published. Push it to your registry, for example `{} push {tag}`.", tool.display());
    Ok(0)
}
