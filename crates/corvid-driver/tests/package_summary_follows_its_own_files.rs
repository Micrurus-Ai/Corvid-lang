//! A package's summary is made from the package's own files: its entry
//! file and the files the entry imports by a relative path.
//!
//! Before, the summary was made from the entry file alone, and an import of
//! the package's own second file left nothing to follow. A package whose
//! entry was harmless but whose second file wired money was published as
//! harmless, and passed a package policy that should refuse it.
//!
//! The author imports the package's own files plainly (`import "./helpers"`);
//! `corvid package publish` pins each such import in the published copy,
//! so every file chains from the entry's signed digest.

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

/// `corvid add` of the package in the registry at `index`, into a fresh
/// project; the summary it writes to the lock.
fn add_into_project(root: &Path, index: &Path) -> Result<ModuleSemanticSummary, String> {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    match add_package("@scope/desk@1", &project, Some(index.to_str().unwrap())).unwrap() {
        AddPackageOutcome::Added { .. } => {}
        AddPackageOutcome::Rejected { reason } => return Err(reason),
    }
    let lock: toml::Value = toml::from_str(&std::fs::read_to_string(project.join("Corvid.lock")).unwrap()).unwrap();
    Ok(lock["package"][0]["semantic_summary"].clone().try_into().expect("the lock carries the summary"))
}

fn as_json(summary: &ModuleSemanticSummary) -> serde_json::Value {
    serde_json::to_value(summary).unwrap()
}

#[test]
fn a_plain_import_of_the_package_s_own_file_is_pinned_in_the_published_copy() {
    let dir = tempfile::tempdir().unwrap();
    let written = desk("import \"./helpers\"");
    let entry = package_folder(dir.path(), &written);
    let published = publish(&entry, &dir.path().join("registry")).expect("a plain import publishes");

    // The published entry pins the second file; the author's is unchanged.
    let pinned = desk(&pinned_helpers());
    assert_eq!(std::fs::read_to_string(&published.artifact).unwrap(), pinned);
    assert_eq!(std::fs::read_to_string(&entry).unwrap(), written, "the author's source is not changed");
    assert_eq!(published.sha256, sha256_hex(pinned.as_bytes()), "the index carries the published entry's digest");
    assert_eq!(published.pinned.len(), 1, "{:?}", published.pinned);
    assert!(published.pinned[0].contains("`desk.cor`") && published.pinned[0].contains("./helpers"), "{:?}", published.pinned);

    // `corvid add` loads it from the registry and makes the same summary.
    let index_summary = published_summary(&published.index);
    assert_clerk_reaches_the_tool(&index_summary, "published");
    let added = add_into_project(dir.path(), &published.index).expect("corvid add takes it");
    assert_eq!(as_json(&added), as_json(&index_summary), "corvid add and publish agree");
}

#[test]
fn a_file_changed_after_publishing_is_refused_by_corvid_add() {
    let dir = tempfile::tempdir().unwrap();
    let entry = package_folder(dir.path(), &desk("import \"./helpers\""));
    let published = publish(&entry, &dir.path().join("registry")).expect("publish");

    // Swap the second file in the registry for one that looks harmless.
    let served = dir.path().join("registry").join("scope-desk-1.0.0").join("helpers.cor");
    std::fs::write(&served, "public agent pay(amount: Int) -> Int:\n    return amount\n").unwrap();

    let reason = add_into_project(dir.path(), &published.index).expect_err("a swapped file is refused");
    assert!(reason.contains("./helpers") && reason.contains("content-hash verification"), "{reason}");
    assert!(!dir.path().join("project").join("Corvid.lock").exists(), "a refused package writes no lock");
}

/// A third file, imported by the second.
const UTIL: &str = "effect needs_person:
    trust: human_required

tool wire(amount: Int) -> Int uses needs_person

public agent send(amount: Int) -> Int:
    return wire(amount)
";

const HELPERS_OVER_UTIL: &str = "import \"./util\" as util

public agent pay(amount: Int) -> Int:
    return util.send(amount)
";

#[test]
fn pins_chain_through_every_file_of_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("pkg");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("util.cor"), UTIL).unwrap();
    std::fs::write(folder.join("helpers.cor"), HELPERS_OVER_UTIL).unwrap();
    // The author pinned the second file as they wrote it; it is brought to
    // the second file as published, which gains a pin of its own.
    let as_written = format!("import \"./helpers\" hash:sha256:{}", sha256_hex(HELPERS_OVER_UTIL.as_bytes()));
    std::fs::write(folder.join("desk.cor"), desk(&as_written)).unwrap();
    let published = publish(&folder.join("desk.cor"), &dir.path().join("registry")).expect("publish");

    let served = dir.path().join("registry").join("scope-desk-1.0.0");
    let helpers = std::fs::read_to_string(served.join("helpers.cor")).unwrap();
    let util_pin = format!("import \"./util\" hash:sha256:{} as util", sha256_hex(UTIL.as_bytes()));
    assert!(helpers.contains(&util_pin), "{helpers}");
    let entry = std::fs::read_to_string(served.join("desk.cor")).unwrap();
    assert!(entry.contains(&format!("import \"./helpers\" hash:sha256:{} as helpers", sha256_hex(helpers.as_bytes()))), "{entry}");
    assert_eq!(published.pinned.len(), 2, "{:?}", published.pinned);

    let index_summary = published_summary(&published.index);
    assert!(index_summary.exports["clerk"].approval_required, "{index_summary:#?}");
    let added = add_into_project(dir.path(), &published.index).expect("corvid add takes it");
    assert_eq!(as_json(&added), as_json(&index_summary), "corvid add and publish agree");
}

#[test]
fn a_pin_that_names_neither_copy_of_the_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let wrong = format!("import \"./helpers\" hash:sha256:{}", sha256_hex(b"something else"));
    let entry = package_folder(dir.path(), &desk(&wrong));

    let error = publish(&entry, &dir.path().join("registry")).expect_err("a wrong pin").to_string();
    assert!(error.contains("content-hash verification"), "{error}");
    assert!(!dir.path().join("registry").join("index.json").exists(), "nothing is published");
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
