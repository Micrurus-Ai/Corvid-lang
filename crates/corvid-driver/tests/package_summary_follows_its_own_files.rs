//! A package's summary is made from the package's own files: its entry
//! file and the files the entry imports by a relative path.
//!
//! Before, the summary was made from the entry file alone, and an import of
//! the package's own second file left nothing to follow. A package whose
//! entry was harmless but whose second file wired money was published as
//! harmless, and passed a package policy that should refuse it.

use corvid_driver::{add_package, publish_package, AddPackageOutcome, PublishPackageOptions};
use corvid_resolve::ModuleSemanticSummary;
use std::path::Path;

/// The package's second file: an agent that reaches a costed tool that
/// needs a person.
const HELPERS: &str = "effect needs_person:
    trust: human_required

effect costly:
    cost: $0.50

tool wire(amount: Int) -> Int uses needs_person, costly

public agent pay(amount: Int) -> Int:
    return wire(amount)
";

const SEED: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    corvid_hex::encode(&Sha256::digest(bytes))
}

/// The package's entry file, which does nothing itself but call `pay` in
/// the file it imports as `import_line`.
fn desk(import_line: &str) -> String {
    format!("{import_line} as helpers\n\npublic agent clerk(amount: Int) -> Int:\n    return helpers.pay(amount)\n")
}

fn pinned_helpers() -> String {
    format!("import \"./helpers\" hash:sha256:{}", sha256_hex(HELPERS.as_bytes()))
}

/// A package folder `pkg/` holding `desk.cor` (with `entry`) and
/// `helpers.cor`, inside `root`.
fn package_folder(root: &Path, entry: &str) -> std::path::PathBuf {
    let folder = root.join("pkg");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("helpers.cor"), HELPERS).unwrap();
    let entry_path = folder.join("desk.cor");
    std::fs::write(&entry_path, entry).unwrap();
    entry_path
}

fn publish(entry: &Path, registry: &Path) -> anyhow::Result<corvid_driver::PublishPackageOutcome> {
    std::fs::create_dir_all(registry).unwrap();
    let url_base = url::Url::from_directory_path(std::fs::canonicalize(registry).unwrap()).unwrap().to_string();
    publish_package(PublishPackageOptions {
        source: entry,
        name: "@scope/desk",
        version: "1.0.0",
        out_dir: registry,
        url_base: &url_base,
        signing_seed_hex: SEED,
        key_id: "test-key",
    })
}

fn published_summary(index: &Path) -> ModuleSemanticSummary {
    let index: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(index).unwrap()).unwrap();
    serde_json::from_value(index["packages"]["@scope/desk"]["versions"]["1.0.0"]["semantic_summary"].clone())
        .expect("the index carries the package's summary")
}

fn assert_clerk_reaches_the_tool(summary: &ModuleSemanticSummary, context: &str) {
    let clerk = summary.agents.get("clerk").unwrap_or_else(|| panic!("{context}: no summary for `clerk`: {summary:#?}"));
    assert!(clerk.approval_required, "{context}: `clerk` needs a person: {summary:#?}");
    assert!(summary.exports["clerk"].approval_required, "{context}: {summary:#?}");
    let cost = match &clerk.cost {
        Some(corvid_ast::DimensionValue::Cost(cost)) => cost.to_string().trim_end_matches('0').to_string(),
        other => format!("{other:?}"),
    };
    assert_eq!(cost, "0.5", "{context}: `clerk` costs $0.50: {summary:#?}");
}

#[test]
fn a_published_package_names_what_its_own_second_file_reaches() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk(&pinned_helpers()));
    let registry = dir.path().join("registry");
    let published = publish(&entry, &registry).expect("publish");

    assert_clerk_reaches_the_tool(&published_summary(&published.index), "published");
    // The second file travels with the entry, beside it.
    let folder = registry.join("scope-desk-1.0.0");
    assert_eq!(published.artifact, folder.join("desk.cor"));
    assert_eq!(std::fs::read_to_string(folder.join("helpers.cor")).unwrap(), HELPERS);
}

#[test]
fn corvid_add_summarises_the_package_from_its_own_files() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk(&pinned_helpers()));
    let published = publish(&entry, &dir.path().join("registry")).expect("publish");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();

    let outcome = add_package("@scope/desk@1", &project, Some(published.index.to_str().unwrap())).unwrap();
    assert!(matches!(outcome, AddPackageOutcome::Added { .. }), "{outcome:?}");
    let lock = std::fs::read_to_string(project.join("Corvid.lock")).unwrap();
    let lock: toml::Value = toml::from_str(&lock).unwrap();
    let summary: ModuleSemanticSummary =
        lock["package"][0]["semantic_summary"].clone().try_into().expect("the lock carries the summary");
    assert_clerk_reaches_the_tool(&summary, "corvid add");

    // A program in the project loads the package, and its second file,
    // through the lock.
    let main_src = "import \"corvid://@scope/desk/v1.0.0\" as desk\n";
    let main = project.join("main.cor");
    std::fs::write(&main, main_src).unwrap();
    let tokens = corvid_syntax::lex(main_src).unwrap();
    let (file, _) = corvid_syntax::parse_file(&tokens);
    let (modules, errors) = corvid_driver::modules::build_module_resolution(&file, &main);
    assert!(errors.is_empty(), "the package loads: {errors:?}");
    assert!(modules.lookup("desk").is_some_and(|desk| desk.exports.contains_key("clerk")));
    assert_eq!(modules.all_modules.len(), 2, "the entry and its second file are loaded");
}

#[test]
fn a_policy_that_forbids_approval_refuses_the_package_naming_the_effect_and_file() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk(&pinned_helpers()));
    let published = publish(&entry, &dir.path().join("registry")).expect("publish");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("corvid.toml"), "[package-policy]\nallow-approval-required = false\n").unwrap();

    let outcome = add_package("@scope/desk@1", &project, Some(published.index.to_str().unwrap())).unwrap();
    let AddPackageOutcome::Rejected { reason } = outcome else {
        panic!("the policy forbids an export that needs a person: {outcome:?}");
    };
    for named in ["`clerk`", "`needs_person`", "`helpers.cor`", "allow-approval-required=false"] {
        assert!(reason.contains(named), "the refusal names {named}: {reason}");
    }
    assert!(!project.join("Corvid.lock").exists(), "a refused package writes no lock");
}

#[test]
fn a_relative_import_that_leaves_the_package_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shared.cor"), HELPERS).unwrap();
    let escaping = format!("import \"../shared\" hash:sha256:{}", sha256_hex(HELPERS.as_bytes()));
    let entry = package_folder(dir.path(), &desk(&escaping));

    let error = publish(&entry, &dir.path().join("registry")).expect_err("an import outside the package").to_string();
    assert!(error.contains("`../shared`") && error.contains("outside the package's folder"), "{error}");
    assert!(!dir.path().join("registry").join("index.json").exists(), "nothing is published");
}

#[test]
fn an_unpinned_import_of_the_package_s_own_file_is_refused_with_the_line_to_write() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk("import \"./helpers\""));

    let error = publish(&entry, &dir.path().join("registry")).expect_err("an unpinned import").to_string();
    let line = format!("import \"./helpers\" hash:sha256:{}", sha256_hex(HELPERS.as_bytes()));
    assert!(error.contains(&line), "the refusal gives the line to write, `{line}`: {error}");
}

#[test]
fn a_package_import_inside_a_package_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk("import \"corvid://@scope/helpers/v1.0.0\""));

    let error = publish(&entry, &dir.path().join("registry")).expect_err("a package import").to_string();
    assert!(
        error.contains("`corvid://@scope/helpers/v1.0.0`") && error.contains("cannot import another package"),
        "{error}"
    );
}
