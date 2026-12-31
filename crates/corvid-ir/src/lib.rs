//! Intermediate representation for the Corvid compiler.
//!
//! Post-typecheck, pre-codegen. Desugared, normalized, and carrying
//! resolved references plus attached types.
//!
//! See `ARCHITECTURE.md` §4.

mod counted_range;
mod agent_files;
pub use agent_files::AgentFile;
mod entry_agent;
pub use entry_agent::StartedBy;
pub use counted_range::counted_range;
mod imports;
mod live_query;
pub use live_query::{live_query, read_tables, reads_actor, LiveQuery};
pub use imports::imported_source_modules;
pub mod lower;
mod source_hash;
mod free_locals;
pub use free_locals::free_locals;
pub use source_hash::{combined_source_hash, declaration_identity, declarations_named, function_identity, reach_of, reached_sources, source_hash, Reach};
pub mod parallel_profile;
mod expr_visit;
mod form_numbers;
mod rule_check;
pub use form_numbers::{form_number, IrForm, IrFormTarget};
pub use rule_check::{rule_can_be_asked, rule_check_field, rule_check_slot};
mod secret_types;
mod native_table;
pub use native_table::table_not_native;
pub use secret_types::{holds, holds_secret};
mod type_visit;
mod local_visit;
mod provider_cache;
mod prompt_images;
pub use prompt_images::{sent_as, SentAs};
mod stream_answer;
pub use stream_answer::streamed_item;
mod sampling;
pub use provider_cache::IrCachePoint;
pub use sampling::IrSampling;
mod declared_type;
pub use declared_type::{declared_type, declared_type_id};
mod plain_variants;
pub use plain_variants::has_plain_variants;
mod type_names;
pub use type_names::type_name_among;
mod job_names;
pub use job_names::{job_target, module_job_name, JobTarget};
pub mod readable_label;
pub mod types;

pub use lower::{ir_database, lower, lower_connector_auth, lower_from_source, lower_naming_python_calls, lower_with_modules, PythonCallNames};
pub use expr_visit::{for_each_agent_expr, for_each_child as for_each_child_expr, for_each_expr, walk_expr as for_each_subexpr, walk_stmt as for_each_stmt_expr};
pub use type_visit::for_each_compiled_type_mut;
pub use local_visit::{for_each_local_in_expr_mut, for_each_local_mut};
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::{Backoff, BackpressurePolicy, Effect};
    use corvid_resolve::resolve;
    use corvid_syntax::{lex, parse_file};
    use corvid_types::typecheck;

    fn lower_src(src: &str) -> IrFile {
        let tokens = lex(src).expect("lex");
        let (file, perr) = parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = resolve(&file);
        assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
        let checked = typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "typecheck: {:?}", checked.errors);
        lower(&file, &resolved, &checked)
    }

    #[path = "lower_basic.rs"]
    mod lower_basic;

    #[path = "lower_effects.rs"]
    mod lower_effects;

    #[path = "lower_replay.rs"]
    mod lower_replay;

    #[path = "agent_files.rs"]
    mod agent_files;

    #[path = "lower_imports.rs"]
    mod lower_imports;

    #[path = "lower_connector.rs"]
    mod lower_connector;

    #[path = "form_numbers.rs"]
    mod form_numbers;

    #[path = "types.rs"]
    mod types;
}

/// The portable name native code finds a module's models by: the module's
/// path relative to the program's root directory, with `/` between parts
/// (`lib/scoring.cor`), so a binary never holds the build machine's
/// absolute paths (native local models NL-6). The embedded model list and
/// each compiled model call both take the key from here. A module outside
/// the root directory has no key.
pub fn module_key(root_dir: &std::path::Path, module: &std::path::Path) -> Option<String> {
    let relative = module.strip_prefix(root_dir).ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| match part {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Where a native program finds the model file `import` names, relative to
/// the directory that holds the binary or library, and the key its calls
/// find it by: `("", "models/a.onnx")` for the program's own file, and for
/// a module `lib/scoring.cor` importing `models/a.onnx`,
/// `("lib/scoring.cor", "lib/models/a.onnx")`. `None` when a module lies
/// outside the program's root directory, or the program has none, which
/// native code refuses by name (native local models NL-6). The embedded
/// model list, each compiled call and the build's placement all take the
/// paths from here.
pub fn native_model_place(root_dir: Option<&std::path::Path>, import: &IrImport) -> Option<(String, String)> {
    let Some(module) = &import.declared_in else { return Some((String::new(), import.module.clone())) };
    let key = module_key(root_dir?, module)?;
    let joined = match key.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/{}", import.module),
        None => import.module.clone(),
    };
    // `lib/../models/a.onnx` is `models/a.onnx`; a path that climbs above
    // the program's directory could not travel with the binary.
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    (!parts.is_empty()).then(|| (key, parts.join("/")))
}

#[cfg(test)]
mod native_model_place_tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn import(module: &str, declared_in: Option<&str>) -> IrImport {
        IrImport {
            id: corvid_resolve::DefId(0),
            source: IrImportSource::Model,
            module: module.to_string(),
            content_hash: None,
            alias: Some("scorer".to_string()),
            span: corvid_ast::Span::new(0, 0),
            model: None,
            declared_in: declared_in.map(PathBuf::from),
        }
    }

    #[test]
    fn a_models_key_and_path_are_relative_to_the_programs_root() {
        let root = Path::new("/work/app");
        assert_eq!(native_model_place(Some(root), &import("models/a.onnx", None)), Some((String::new(), "models/a.onnx".into())));
        assert_eq!(
            native_model_place(Some(root), &import("models/a.onnx", Some("/work/app/lib/scoring.cor"))),
            Some(("lib/scoring.cor".into(), "lib/models/a.onnx".into()))
        );
        assert_eq!(
            native_model_place(Some(root), &import("../models/a.onnx", Some("/work/app/lib/scoring.cor"))),
            Some(("lib/scoring.cor".into(), "models/a.onnx".into()))
        );
    }

    #[test]
    fn a_module_or_model_outside_the_root_has_no_place() {
        let root = Path::new("/work/app");
        assert_eq!(native_model_place(Some(root), &import("a.onnx", Some("/work/shared/scoring.cor"))), None);
        assert_eq!(native_model_place(Some(root), &import("../../a.onnx", Some("/work/app/lib/scoring.cor"))), None);
        assert_eq!(native_model_place(None, &import("a.onnx", Some("/work/app/lib/scoring.cor"))), None);
    }
}

