//! The file an agent is written in is asked by the agent's id, so an
//! agent of the root file is never taken for an imported module's agent
//! of the same name (readiness item 623).

use super::*;
use std::path::{Path, PathBuf};

/// A program whose root file declares `main` and `nightly`, with a
/// module's `main` and `nightly` added as lowering adds them: after the
/// root file's, each with an id of its own, recorded in `agent_modules`.
fn two_files() -> (IrFile, PathBuf) {
    let root = "agent nightly() -> Int:\n    return 1\n\nagent main() -> Int:\n    return nightly()\n";
    let mut ir = lower_src(root);
    let module = PathBuf::from("/work/app/counting.cor");
    let next = ir.agents.iter().map(|agent| agent.id.0).max().unwrap() + 1;
    let imported: Vec<IrAgent> = ir.agents.iter().enumerate().map(|(at, agent)| IrAgent { id: corvid_resolve::DefId(next + at as u32), ..agent.clone() }).collect();
    for agent in &imported {
        ir.agent_modules.insert(agent.id, module.clone());
    }
    ir.agents.extend(imported);
    ir.sources = Some(std::sync::Arc::new(ProgramSources {
        root: ShownSource { shown: "src/main.cor".into(), text: root.into() },
        modules: [(module.clone(), ShownSource { shown: "src/counting.cor".into(), text: "\n\n\n\n\n\n\n\npublic agent nightly() -> Int:\n    return 2\n".into() })].into(),
        project: PathBuf::from("/work/app"),
    }));
    (ir, module)
}

#[test]
fn an_agent_of_the_root_file_keeps_its_file_when_a_module_has_one_of_its_name() {
    let (ir, module) = two_files();
    let (root_nightly, module_nightly) = {
        let mut named = ir.agents.iter().filter(|agent| agent.name == "nightly");
        (named.next().unwrap(), named.next().unwrap())
    };
    assert_eq!(ir.agent_module(root_nightly.id), None);
    assert_eq!(ir.agent_module(module_nightly.id), Some(module.as_path()));

    // One span, read in the file of the agent it is in.
    let span = corvid_ast::Span::new(28, 36);
    let in_root = ir.place_of(Some(root_nightly.id), span).expect("a place in the root file");
    assert!(in_root.contains("src/main.cor:2:5"), "{in_root}");
    let in_module = ir.place_of(Some(module_nightly.id), span).expect("a place in the module");
    assert!(in_module.contains("src/counting.cor:9:21"), "{in_module}");
}

#[test]
fn the_programs_own_agents_include_one_a_module_shares_a_name_with() {
    let (ir, _) = two_files();
    assert_eq!(ir.own_agent_names(), ["nightly", "main"]);
    let entry = ir.entry_agent().expect("the root file's `main`");
    assert_eq!((entry.name.as_str(), ir.agent_module(entry.id)), ("main", None));
}

#[test]
fn a_name_says_its_file_only_when_one_file_has_it() {
    let (mut ir, module) = two_files();
    assert_eq!(ir.file_of_agents_named("nightly"), AgentFile::Shared);
    assert_eq!(ir.file_of_agents_named("nobody"), AgentFile::Root);
    // The module's agents alone.
    let own: Vec<_> = ir.agents.iter().filter(|agent| ir.agent_module(agent.id).is_none()).map(|agent| agent.id).collect();
    ir.agents.retain(|agent| !own.contains(&agent.id));
    assert_eq!(ir.file_of_agents_named("nightly"), AgentFile::Module(Path::new(&module)));
    // The root file's alone.
    let (mut ir, _) = two_files();
    ir.agents.retain(|agent| own.contains(&agent.id));
    assert_eq!(ir.file_of_agents_named("nightly"), AgentFile::Root);
}
