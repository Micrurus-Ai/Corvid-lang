//! The plan `corvid ship` reads from the program: what the deploy needs,
//! and every refusal that stops it before anything is published.
//!
//! The plan reads the same `DeployNeeds` the `corvid deploy` files are
//! written from, so `ship` and `deploy` cannot disagree about what an app
//! needs.

use std::path::Path;

use anyhow::{Context, Result};
use corvid_ast::ConnectorMode;

use crate::deploy_cmd::DeployNeeds;

/// Why a deploy would stop before anything is published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShipRefusal {
    /// A variable the app reads is not set in this shell.
    VariableNotSet { name: String, reader: String },
    /// The project answers model calls from recorded answers, so a
    /// deployed app would serve canned answers.
    RecordedAnswers,
    /// A refusal `DeployNeeds` raised: a computed secret name, or a
    /// connector mode left unstated.
    Needs(String),
}

impl std::fmt::Display for ShipRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VariableNotSet { name, reader } => write!(f, "`{name}` is not set in this shell ({reader})"),
            Self::RecordedAnswers => write!(
                f,
                "the project answers model calls from recorded answers (`[models] answers = \"recorded\"`), \
                 so the deployed app would serve canned answers. Set `answers = \"live\"` for the deploy"
            ),
            Self::Needs(reason) => f.write_str(reason),
        }
    }
}

/// The deployment `corvid ship` would make, read from the program.
pub(crate) struct ShipPlan {
    pub app_name: String,
    pub needs: Option<DeployNeeds>,
    pub requirements: corvid_driver::ProgramRequirements,
    pub answers_recorded: bool,
    pub eval_baseline: bool,
    pub refusals: Vec<ShipRefusal>,
}

impl ShipPlan {
    /// Reads the plan for the app at `app` (its entry is `src/main.cor`),
    /// with `env` as the shell's environment.
    pub fn read(app: &Path, connector_mode: Option<ConnectorMode>, env: &dyn Fn(&str) -> Option<String>) -> Result<Self> {
        let app = app.canonicalize().with_context(|| format!("app directory `{}`", app.display()))?;
        let app_name = app
            .file_name()
            .and_then(|name| name.to_str())
            .context("app path must end in a valid directory name")?
            .to_string();
        let source_path = app.join("src").join("main.cor");
        let source = std::fs::read_to_string(&source_path)
            .with_context(|| format!("read app source `{}`", source_path.display()))?;
        let requirements = corvid_driver::program_requirements(&source, &source_path).map_err(|diags| {
            anyhow::anyhow!(
                "`{}` does not compile:\n{}",
                source_path.display(),
                corvid_driver::render_all_pretty(&diags, &source_path, &source)
            )
        })?;
        let mut refusals = Vec::new();
        let needs = match DeployNeeds::from_requirements(&requirements, connector_mode) {
            Ok(needs) => {
                for variable in &needs.variables {
                    if env(&variable.name).filter(|value| !value.trim().is_empty()).is_none() {
                        refusals.push(ShipRefusal::VariableNotSet {
                            name: variable.name.clone(),
                            reader: variable.reader.clone(),
                        });
                    }
                }
                Some(needs)
            }
            Err(reason) => {
                refusals.push(ShipRefusal::Needs(reason.to_string()));
                None
            }
        };
        let answers_recorded = corvid_driver::load_recorded_answers(&source_path)
            .map_err(|problem| anyhow::anyhow!(problem))?
            .is_some();
        // Recorded answers matter only to a program that asks a model.
        if answers_recorded && requirements.calls_models {
            refusals.push(ShipRefusal::RecordedAnswers);
        }
        let eval_baseline = app.join(".corvid-evals").is_dir();
        Ok(Self { app_name, needs, requirements, answers_recorded, eval_baseline, refusals })
    }

    /// The plan as a person reads it. Secret values are never printed,
    /// only whether each is set.
    pub fn render(&self, env: &dyn Fn(&str) -> Option<String>) -> String {
        let mut out = format!("corvid ship plan for `{}` (nothing is deployed)\n\n", self.app_name);
        out.push_str("Secrets and settings the app reads\n");
        match &self.needs {
            Some(needs) if needs.variables.is_empty() => out.push_str("  none\n"),
            Some(needs) => {
                for v in &needs.variables {
                    let state = if env(&v.name).filter(|value| !value.trim().is_empty()).is_some() { "set" } else { "NOT SET" };
                    out.push_str(&format!("  {:<8} {}  ({})\n", state, v.name, v.reader));
                }
            }
            None => out.push_str("  (cannot be listed; see the refusals below)\n"),
        }
        out.push_str("\nDatabases\n");
        if self.requirements.databases.is_empty() {
            out.push_str("  none\n");
        }
        for db in &self.requirements.databases {
            let location = match &db.location {
                corvid_ast::DatabaseLocation::Path(path) => format!("at `{path}`"),
                corvid_ast::DatabaseLocation::Env(name) => format!("at the location `{name}` holds"),
            };
            let kept = match db.engine {
                corvid_runtime::tables::TableEngine::Sqlite => "a file, kept on a volume that outlives a deploy",
                corvid_runtime::tables::TableEngine::Postgres { .. } => {
                    "your own Postgres server; `corvid ship` creates no database"
                }
            };
            out.push_str(&format!(
                "  {}: {}, {}, migrated before the app starts\n    {kept}\n",
                db.name,
                db.engine.name(),
                location
            ));
        }
        if self.needs.as_ref().is_some_and(|needs| needs.keeps_files()) {
            out.push_str("  The app runs on one machine: a volume belongs to one machine.\n");
            if matches!(&self.requirements.traces, Some(Some(recording)) if recording.location.is_some()) {
                out.push_str("  The traces folder is kept on the same volume.\n");
            }
        }
        out.push_str("\nTraces\n");
        out.push_str(match &self.requirements.traces {
            None => "  no `server` block, nothing served\n",
            Some(None) => "  `traces: none`: requests are not recorded\n",
            Some(Some(_)) => "  recorded, as the program's `traces:` block declares\n",
        });
        if let Some(Some(recording)) = &self.requirements.traces {
            if let Some((number, unit, _)) = &recording.keep {
                out.push_str(&format!("  kept {number} {unit}\n"));
            }
        }
        out.push_str("\nSign-in\n");
        if self.requirements.identity_providers.is_empty() {
            out.push_str("  none\n");
        } else {
            out.push_str(&format!("  {}\n", self.requirements.identity_providers.join(", ")));
        }
        if let Some(mode) = self.needs.as_ref().and_then(|needs| needs.connector_mode) {
            out.push_str(&format!("\nConnectors run in `{}` mode\n", mode.as_str()));
        }
        out.push_str(&format!(
            "\nModel answers\n  {}\n",
            match (self.requirements.calls_models, self.answers_recorded) {
                (false, _) => "the app calls no model",
                (true, true) => "recorded answers (refused for a deploy)",
                (true, false) => "live",
            }
        ));
        out.push_str(&format!(
            "\nEvaluations\n  {}\n",
            if self.eval_baseline {
                "a committed baseline in `.corvid-evals/`: `corvid test` fails a regression"
            } else {
                "no committed baseline: run `corvid test --update-baseline` to guard the app's AI"
            }
        ));
        out.push_str("\nHealth\n  GET /healthz and GET /readyz\n");
        if self.refusals.is_empty() {
            out.push_str("\nReady: nothing would stop this deploy.\n");
        } else {
            out.push_str(&format!("\nRefused before publishing ({}):\n", self.refusals.len()));
            for refusal in &self.refusals {
                out.push_str(&format!("  - {refusal}\n"));
            }
        }
        out
    }
}

