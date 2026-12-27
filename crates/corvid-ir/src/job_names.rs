//! The name a durable job gives the agent it runs, and the agent a job's
//! task names.
//!
//! A job stores its agent as text, its task. An agent of the program's
//! root file is named by its own name (`nightly`); an agent of an imported
//! module by its module and its name (`counting.nightly`), so two agents of
//! one name in two files are two job names. The interpreter's job executor
//! and a built job runner both find a task's agent through
//! [`job_target`], over the names [`IrFile::job_name`] gives, so a job runs
//! the same agent on both engines
//! (docs/proposals/a-job-names-the-agent-its-schedule-runs.md).

use std::path::{Component, Path};

use crate::{IrAgent, IrFile};

/// What a job's task names among a program's job names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobTarget {
    /// The agent at this position.
    Found(usize),
    /// A bare name two or more imported agents have, and no agent of the
    /// root file: these job names, in order.
    Ambiguous(Vec<String>),
    /// No agent of the program.
    NotDeclared,
}

/// The agent `task` names among `job_names`, the job name of each agent in
/// the program's order.
///
/// A task that is a job name names that agent. A bare name (one with no
/// module) that no root-file agent has names the one imported agent of
/// that name, which is how a job stored by a release that named imported
/// agents by their own name still runs; two or more are ambiguous.
pub fn job_target<S: AsRef<str>>(task: &str, job_names: &[S]) -> JobTarget {
    if let Some(index) = job_names.iter().position(|name| name.as_ref() == task) {
        return JobTarget::Found(index);
    }
    if task.contains('.') {
        return JobTarget::NotDeclared;
    }
    let imported: Vec<usize> = job_names
        .iter()
        .enumerate()
        .filter(|(_, name)| name.as_ref().rsplit_once('.').is_some_and(|(_, agent)| agent == task))
        .map(|(index, _)| index)
        .collect();
    match imported.as_slice() {
        [] => JobTarget::NotDeclared,
        [one] => JobTarget::Found(*one),
        many => JobTarget::Ambiguous(many.iter().map(|index| job_names[*index].as_ref().to_string()).collect()),
    }
}

/// How a job names an imported module: its path from the program's
/// directory `root_dir`, with `/` between parts and without `.cor`
/// (`lib/counting`); `std:<name>` for a module of the standard library; a
/// module outside `root_dir` by its way from there (`../shared/counting`).
pub fn module_job_name(root_dir: Option<&Path>, module: &Path) -> String {
    let shown = if let Ok(standard) = module.strip_prefix("<corvid:std>") {
        format!("std:{}", joined(standard).unwrap_or_default())
    } else {
        root_dir
            .and_then(|root| relative(root, module))
            .unwrap_or_else(|| module.to_string_lossy().replace('\\', "/"))
    };
    match shown.strip_suffix(".cor") {
        Some(stem) => stem.to_string(),
        None => shown,
    }
}

fn joined(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// `module`'s way from the directory `root`, climbing with `..` where it
/// lies outside; `None` when the two share no root (another drive).
fn relative(root: &Path, module: &Path) -> Option<String> {
    let root: Vec<Component> = root.components().collect();
    let module: Vec<Component> = module.components().collect();
    let shared = root.iter().zip(&module).take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return None;
    }
    let mut parts: Vec<String> = root[shared..].iter().map(|_| "..".to_string()).collect();
    for part in &module[shared..] {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

impl IrFile {
    /// The name a job gives `agent`: its own name for an agent of the root
    /// file, `<module>.<name>` for one of an imported module.
    pub fn job_name(&self, agent: &IrAgent) -> String {
        self.job_name_in(self.agent_modules.get(&agent.id).map(|path| path.as_path()), &agent.name)
    }

    /// The name a job gives the agent `name` of `module`, or of the root
    /// file when `module` is `None`. `module` is the module's path as the
    /// module resolution keeps it.
    pub fn job_name_in(&self, module: Option<&Path>, name: &str) -> String {
        match module {
            Some(module) => format!("{}.{name}", module_job_name(self.root_dir.as_deref(), module)),
            None => name.to_string(),
        }
    }

    /// The agent a job of `task` runs, by [`job_target`].
    pub fn agent_for_job(&self, task: &str) -> Result<&IrAgent, JobTarget> {
        let names: Vec<String> = self.agents.iter().map(|agent| self.job_name(agent)).collect();
        match job_target(task, &names) {
            JobTarget::Found(index) => Ok(&self.agents[index]),
            other => Err(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_job_name_finds_its_own_agent_and_a_bare_name_the_root_files() {
        let names = ["nightly", "counting.nightly", "lib/reports.weekly"];
        assert_eq!(job_target("nightly", &names), JobTarget::Found(0));
        assert_eq!(job_target("counting.nightly", &names), JobTarget::Found(1));
        assert_eq!(job_target("lib/reports.weekly", &names), JobTarget::Found(2));
    }

    #[test]
    fn a_bare_name_of_one_imported_agent_still_finds_it() {
        let names = ["daily", "counting.nightly"];
        assert_eq!(job_target("nightly", &names), JobTarget::Found(1));
    }

    #[test]
    fn a_bare_name_of_two_imported_agents_is_ambiguous() {
        let names = ["counting.nightly", "reports.nightly"];
        assert_eq!(
            job_target("nightly", &names),
            JobTarget::Ambiguous(vec!["counting.nightly".to_string(), "reports.nightly".to_string()])
        );
    }

    #[test]
    fn a_name_nothing_has_is_not_declared() {
        let names = ["nightly", "counting.nightly"];
        assert_eq!(job_target("weekly", &names), JobTarget::NotDeclared);
        assert_eq!(job_target("reports.nightly", &names), JobTarget::NotDeclared);
    }

    #[test]
    fn a_module_is_named_by_its_way_from_the_programs_directory() {
        let root = PathBuf::from("/work/app");
        assert_eq!(module_job_name(Some(&root), Path::new("/work/app/counting.cor")), "counting");
        assert_eq!(module_job_name(Some(&root), Path::new("/work/app/lib/counting.cor")), "lib/counting");
        assert_eq!(module_job_name(Some(&root), Path::new("/work/shared/counting.cor")), "../shared/counting");
        assert_eq!(module_job_name(Some(&root), Path::new("<corvid:std>/ui.cor")), "std:ui");
    }
}
