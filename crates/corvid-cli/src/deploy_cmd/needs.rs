//! What a deploy must give the running app, read from the program itself
//! (B43 SH-1c): the variables it reads, the databases it migrates and the
//! connector mode the developer chose. Every generated deploy file reads
//! this one value, so no renderer invents a variable or a mode.

use super::*;
use corvid_ast::{ConnectorMode, DatabaseLocation};
use corvid_driver::{NeededWhen, ProgramRequirements};

/// One variable the running app reads, with what reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NeededVariable {
    pub name: String,
    pub reader: String,
}

/// A database the deploy migrates before serving, and where it lives.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NeededDatabase {
    pub name: String,
    pub location: DatabaseLocation,
}

/// A file the running app keeps between requests: a SQLite database or
/// the folder its traces are written to. A host must keep it on storage
/// that outlives a deploy.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeptFile {
    /// What it is, as a person reads it: "the database `notes`".
    pub what: String,
    pub location: DatabaseLocation,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DeployNeeds {
    pub variables: Vec<NeededVariable>,
    pub databases: Vec<NeededDatabase>,
    /// The files the app keeps, which must outlive a deploy.
    pub kept_files: Vec<KeptFile>,
    /// `--mode` for `corvid serve`: present exactly when the program
    /// declares connectors, as the developer stated it.
    pub connector_mode: Option<ConnectorMode>,
}

impl DeployNeeds {
    /// The needs of the app whose entry is `app/src/main.cor`.
    ///
    /// Refuses, naming what to change, a program that reads a secret
    /// whose name is computed at run time (a deploy cannot set a secret
    /// nobody can name), a program with connectors but no stated mode,
    /// and a stated mode for a program with no connectors.
    pub fn for_app(app: &Path, connector_mode: Option<ConnectorMode>) -> Result<Self> {
        let source_path = app.join("src").join("main.cor");
        let source = fs::read_to_string(&source_path)
            .with_context(|| format!("read app source `{}`", source_path.display()))?;
        let requirements = corvid_driver::program_requirements(&source, &source_path).map_err(|diags| {
            anyhow::anyhow!(
                "`{}` does not compile, so its deploy needs cannot be read:\n{}",
                source_path.display(),
                corvid_driver::render_all_pretty(&diags, &source_path, &source)
            )
        })?;
        Self::from_requirements(&requirements, connector_mode)
    }

    pub fn from_requirements(requirements: &ProgramRequirements, connector_mode: Option<ConnectorMode>) -> Result<Self> {
        let has_connectors = !requirements.connectors.is_empty();
        if !requirements.computed_secret_names.is_empty() {
            anyhow::bail!(
                "cannot write deploy files: {} read a secret whose name is computed at run time, \
                 and a deploy cannot set a secret nobody can name. Pass the name as a literal, \
                 for example `secret(\"STRIPE_API_KEY\")`.",
                requirements
                    .computed_secret_names
                    .iter()
                    .map(|agent| format!("`{agent}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        match (has_connectors, connector_mode) {
            (true, None) => anyhow::bail!(
                "cannot write deploy files: the program declares connectors, and whether they \
                 reach real providers is a choice the deploy must state. Pass \
                 `--connector-mode mock|replay|real`."
            ),
            (false, Some(mode)) => anyhow::bail!(
                "`--connector-mode {}` was given, but the program declares no connectors; remove it.",
                mode.as_str()
            ),
            _ => {}
        }
        let variables = requirements
            .variables
            .iter()
            .filter(|v| v.when != NeededWhen::ConnectorsReal || connector_mode == Some(ConnectorMode::Real))
            .map(|v| NeededVariable { name: v.name.clone(), reader: v.reader.to_string() })
            .fold(Vec::<NeededVariable>::new(), |mut all, v| {
                if !all.iter().any(|seen| seen.name == v.name) {
                    all.push(v);
                }
                all
            });
        let databases = requirements
            .databases
            .iter()
            .map(|db| NeededDatabase { name: db.name.clone(), location: db.location.clone() })
            .collect();
        Ok(Self { variables, databases, kept_files: kept_files(requirements), connector_mode })
    }

    /// Whether the app keeps any file, and so needs storage that outlives
    /// a deploy.
    pub fn keeps_files(&self) -> bool {
        !self.kept_files.is_empty()
    }

    /// An env-file example: each variable the app reads, empty, under a
    /// comment naming what reads it. Values are the operator's to set,
    /// in the host's secret store.
    pub fn env_example(&self) -> String {
        if self.variables.is_empty() {
            return "# The program reads no environment variables.\n".to_string();
        }
        self.variables
            .iter()
            .map(|v| format!("# {}\n{}=\n", v.reader, v.name))
            .collect()
    }

    /// The Compose `environment:` block, each variable passed through from
    /// the operator's shell or `.env`, and refused by Compose when unset.
    pub fn compose_environment(&self) -> String {
        if self.variables.is_empty() {
            return String::new();
        }
        let mut block = String::from("    environment:\n");
        for v in &self.variables {
            block.push_str(&format!("      {name}: ${{{name}:?set {name} ({reader})}}\n", name = v.name, reader = v.reader));
        }
        block
    }

    /// `corvid serve`'s `--mode` arguments for the container command.
    pub fn serve_mode_args(&self) -> Vec<&'static str> {
        match self.connector_mode {
            Some(mode) => vec!["--mode", mode.as_str()],
            None => Vec::new(),
        }
    }

    /// The `--database` argument a migration step passes for `database`:
    /// its path, or the variable that holds its location.
    pub fn migrate_database_arg(database: &NeededDatabase) -> String {
        match &database.location {
            DatabaseLocation::Path(path) => format!("\"{path}\""),
            DatabaseLocation::Env(name) => format!("\"${name}\""),
        }
    }
}

/// The files a program keeps: each SQLite database (a Postgres database
/// lives on its own server) and its `traces:` folder, when it has one.
fn kept_files(requirements: &ProgramRequirements) -> Vec<KeptFile> {
    let mut files: Vec<KeptFile> = requirements
        .databases
        .iter()
        .filter(|db| matches!(db.engine, corvid_runtime::tables::TableEngine::Sqlite))
        .map(|db| KeptFile { what: format!("the database `{}`", db.name), location: db.location.clone() })
        .collect();
    if let Some(Some(recording)) = &requirements.traces {
        if let Some(location) = &recording.location {
            files.push(KeptFile { what: "the traces folder".into(), location: location.clone() });
        }
    }
    files
}
