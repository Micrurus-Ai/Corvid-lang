use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum DeployCommand {
    /// Emit a deploy package containing Dockerfile and OCI metadata.
    ///
    /// REQUIRED env var:
    ///   CORVID_DEPLOY_SIGNING_KEY  32-byte ed25519 seed, encoded as
    ///                              64 hex characters (e.g.
    ///                              `openssl rand -hex 32`). Signs
    ///                              the build attestation. Missing or
    ///                              malformed -> command fails BEFORE
    ///                              any files are written.
    Package {
        /// App directory, e.g. examples/backend/personal_executive_agent.
        app: PathBuf,
        /// Output directory for generated artifacts.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors, refused
        /// when it declares none; the deploy never picks one.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
        /// Path to the signed cdylib this deploy package will host.
        /// When provided, the build attestation's payload includes
        /// the cdylib's SHA-256 so the chain from `corvid claim
        /// --explain <cdylib>` to `corvid deploy package <app>` cannot
        /// drift. Without `--cdylib`, the attestation marks the
        /// chain as incomplete and operators must record the cdylib
        /// digest manually.
        #[arg(long, value_name = "PATH")]
        cdylib: Option<PathBuf>,
    },
    /// Emit Docker Compose deployment artifacts.
    Compose {
        /// App directory, e.g. examples/backend/personal_executive_agent.
        app: PathBuf,
        /// Output directory for generated artifacts.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors, refused
        /// when it declares none; the deploy never picks one.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
    },
    /// Emit Fly.io and Render-style single-service deployment artifacts.
    Paas {
        /// App directory, e.g. examples/backend/personal_executive_agent.
        app: PathBuf,
        /// Output directory for generated artifacts.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors, refused
        /// when it declares none; the deploy never picks one.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
    },
    /// Emit Kubernetes manifests.
    K8s {
        /// App directory, e.g. examples/backend/personal_executive_agent.
        app: PathBuf,
        /// Output directory for generated artifacts.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors, refused
        /// when it declares none; the deploy never picks one.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
    },
    /// Emit systemd service, sysusers, and tmpfiles artifacts.
    Systemd {
        /// App directory, e.g. examples/backend/personal_executive_agent.
        app: PathBuf,
        /// Output directory for generated artifacts.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors, refused
        /// when it declares none; the deploy never picks one.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
    },
    /// Suggest changes to an app's deployment files, from its source.
    ///
    /// It reads the program for what matters to a deployment (server
    /// blocks, dangerous tools, budgets) and lists what to change in the
    /// generated Dockerfile, Compose, Kubernetes and environment files.
    /// Each suggestion names the line of source it comes from. No model is
    /// asked.
    Tailor {
        /// The app's directory.
        app: PathBuf,
        /// Emit the recommendations as JSON instead of the default
        /// markdown rendering. Useful for downstream tooling that
        /// wants to consume the structured shape directly.
        #[arg(long)]
        json: bool,
    },
}
