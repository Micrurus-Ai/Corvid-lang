use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use corvid_abi::{load_signing_key, sign_envelope, KeySource};
use serde::Serialize;
use sha2::{Digest, Sha256};

mod package;
pub use package::*;

mod compose;
pub use compose::*;

mod paas;
pub use paas::*;

mod k8s;
pub use k8s::*;

mod systemd;
pub use systemd::*;

mod tailor;
pub use tailor::*;

pub(crate) mod needs;
pub(crate) use needs::DeployNeeds;

/// One resolved deployment shape consumed by every renderer. Keeping
/// these values together prevents Docker, Compose, PaaS, Kubernetes and
/// systemd output from independently inventing ports, paths, variables
/// or a connector mode: the variables and databases come from the
/// program (`needs`), never from a template.
#[derive(Debug, Clone, Copy)]
struct DeploymentPlan<'a> {
    app_name: &'a str,
    needs: &'a DeployNeeds,
    project_entrypoint: &'static str,
    container_entrypoint: &'static str,
    migrations_dir: &'static str,
    health_path: &'static str,
    readiness_path: &'static str,
    port: u16,
}

/// The name a deployment of the app at `app` goes by: its directory's
/// name, written as a DNS label, because Kubernetes objects, Fly apps and
/// Compose projects all refuse anything else. `customer_support_agent`
/// deploys as `customer-support-agent`, and `.` is the directory it names.
/// Every deploy target and `corvid ship` read it here.
pub(crate) fn app_name_of(app: &Path) -> Result<String> {
    let resolved = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    let directory = resolved
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let name = dns_label(directory);
    anyhow::ensure!(
        !name.is_empty(),
        "the app directory `{directory}` has no letter or digit to name a deployment by; rename it"
    );
    Ok(name)
}

/// `name` as a DNS-1123 label: lowercase letters, digits and `-`, starting
/// and ending with a letter or digit, at most 63 characters.
fn dns_label(name: &str) -> String {
    let mut label = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            label.push(c.to_ascii_lowercase());
        } else if !label.ends_with('-') {
            label.push('-');
        }
    }
    let label = label.trim_matches('-');
    label[..label.len().min(63)].trim_end_matches('-').to_string()
}

#[cfg(test)]
mod app_name_tests {
    use super::*;

    #[test]
    fn a_deploy_name_is_a_dns_label() {
        assert_eq!(dns_label("customer_support_agent"), "customer-support-agent");
        assert_eq!(dns_label("My App!!"), "my-app");
        assert_eq!(dns_label("__x__"), "x");
        assert_eq!(dns_label(&"a".repeat(80)).len(), 63);
        assert_eq!(dns_label("___"), "");
    }

    #[test]
    fn a_dot_names_the_directory_it_stands_for() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("notes_app");
        std::fs::create_dir(&app).unwrap();
        assert_eq!(app_name_of(&app.join(".")).unwrap(), "notes-app");
    }
}

impl<'a> DeploymentPlan<'a> {
    fn new(app_name: &'a str, needs: &'a DeployNeeds) -> Self {
        Self {
            app_name,
            needs,
            project_entrypoint: "src/main.cor",
            container_entrypoint: "/app/src/main.cor",
            migrations_dir: "migrations",
            health_path: "/healthz",
            readiness_path: "/readyz",
            port: 8000,
        }
    }
}

/// Compute a manifest-portable path from one directory to another.
/// Deploy commands accept arbitrary `--out` locations, so renderers
/// must not assume the default `target/<kind>` depth.
fn relative_path(from_dir: &Path, target: &Path) -> Result<PathBuf> {
    let cwd = std::env::current_dir().context("resolve current directory for deploy paths")?;
    let from = if from_dir.is_absolute() {
        from_dir.to_path_buf()
    } else {
        cwd.join(from_dir)
    };
    let target = if target.is_absolute() {
        target.to_path_buf()
    } else {
        cwd.join(target)
    };
    let from_components: Vec<Component<'_>> = from.components().collect();
    let target_components: Vec<Component<'_>> = target.components().collect();
    let common = from_components
        .iter()
        .zip(&target_components)
        .take_while(|(left, right)| left == right)
        .count();

    // Different Windows drive prefixes have no relative representation.
    if common == 0 {
        return Ok(target);
    }

    let mut relative = PathBuf::new();
    for component in &from_components[common..] {
        if !matches!(component, Component::CurDir) {
            relative.push("..");
        }
    }
    for component in &target_components[common..] {
        relative.push(component.as_os_str());
    }
    if relative.as_os_str().is_empty() {
        relative.push(".");
    }
    Ok(relative)
}

fn path_for_manifest(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests;
