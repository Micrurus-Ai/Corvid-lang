//! What a file is told about a name it takes from another file, in three
//! places a first program met words that did not help:
//!
//! - a record passed where another file's record of the same name is
//!   wanted read "expected `Item`, got `Item`". It now says where each
//!   `Item` is declared;
//! - a table named in a `use` list was told "has no declaration named
//!   `Shelf`" at the import, then once more at every place the name was
//!   read, each as "the module imported as `<import use>`". It is now told
//!   once, at the import, that a table is private to its file;
//! - a declaration that is there and not `public` was told the same "has no
//!   declaration named". It is now told it is private.

use corvid_driver::{compile_to_ir_with_config_at_path, Diagnostic};

/// The diagnostics `main` gets beside `module`, written as `name`: each
/// one's code, message and hint. Only those of `main` itself, so what the
/// module is told about its own source is left out.
fn diagnostics(name: &str, module: &str, main: &str) -> Vec<(&'static str, String, Option<String>)> {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join(name), module).expect("write module");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main");
    let found: Vec<Diagnostic> = match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    };
    found.into_iter().filter(|d| d.origin.is_none()).map(|d| (d.code, d.message.clone(), d.hint.clone())).collect()
}

const ITEMS: &str = "public type Item:
    name: String

public agent show(item: Item) -> String:
    return item.name

public agent newest() -> Item:
    return Item(\"pen\")

public agent count(items: List<Item>) -> Int:
    return items.length()
";

const TWO_TYPES: &str = "these are two types with one name, and a value of one is never a value of the other. Declare `Item` in one file, mark it `public`, and import it where the other is declared";

#[test]
fn a_record_of_the_same_name_from_another_file_is_told_where_each_is_declared() {
    let main = "import \"./items\" use show, newest, count

type Item:
    name: String

agent passed() -> String:
    return show(Item(\"pen\"))

agent returned() -> Item:
    return newest()

agent listed() -> Int:
    return count([Item(\"pen\")])
";
    let found = diagnostics("items.cor", ITEMS, main);
    assert_eq!(
        found,
        [
            (
                "E0208",
                "type mismatch in argument 1 to `show`: expected the `Item` that `./items` declares, got the `Item` that this file declares".to_string(),
                Some(TWO_TYPES.to_string()),
            ),
            (
                "E0208",
                "type mismatch in the value returned: expected the `Item` that this file declares, got the `Item` that `./items` declares".to_string(),
                Some(TWO_TYPES.to_string()),
            ),
            (
                "E0208",
                "type mismatch in argument 1 to `count`: expected the `Item` that `./items` declares, got the `Item` that this file declares".to_string(),
                Some(TWO_TYPES.to_string()),
            ),
        ],
        "{found:#?}"
    );
}

/// Two types whose names differ keep the message they always had.
#[test]
fn a_record_of_another_name_keeps_the_plain_mismatch() {
    let main = "import \"./items\" use show

type Thing:
    name: String

agent passed() -> String:
    return show(Thing(\"pen\"))
";
    let found = diagnostics("items.cor", ITEMS, main);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!((found[0].0, found[0].1.as_str()), ("E0208", "type mismatch in argument 1 to `show`: expected `Item`, got `Thing`"), "{found:#?}");
}

const STORE: &str = "database library:
    engine: sqlite
    location: \"library.sqlite\"

table Shelf:
    key id: Int
    owner: String

type Hidden:
    name: String

public agent shelves() -> Int:
    return Shelf.all().length()
";

#[test]
fn a_table_in_a_use_list_is_told_once_that_a_table_is_private_to_its_file() {
    let main = "import \"./store\" use Shelf, shelves

agent titles(owner: String) -> List<Shelf>:
    return Shelf.where(s -> s.owner == owner)

agent first(owner: String) -> Option<Shelf>:
    rows: List<Shelf> = Shelf.where(s -> s.owner == owner)
    return rows.first()

agent add(owner: String) -> Int:
    row = Shelf(1, owner)
    return shelves()
";
    let found = diagnostics("store.cor", STORE, main);
    assert_eq!(
        found,
        [(
            "E0309",
            "`Shelf` is a table of `./store`, and a table is private to the file that declares it".to_string(),
            Some("take the name out of the `use` list; this file reaches the rows through an agent `./store` exports".to_string()),
        )],
        "{found:#?}"
    );
}

#[test]
fn a_declaration_that_is_not_public_is_told_it_is_private_once() {
    let main = "import \"./store\" use Hidden

agent name_of(hidden: Hidden) -> String:
    return \"none\"

agent make() -> Int:
    hidden = Hidden(\"a\")
    return 1
";
    let found = diagnostics("store.cor", STORE, main);
    assert_eq!(
        found,
        [(
            "E0305",
            "declaration `Hidden` in the module imported as `./store` is private; mark it with `public` in the imported file to make it importable".to_string(),
            Some("in the imported file, add `public` before `Hidden`'s declaration to export it".to_string()),
        )],
        "{found:#?}"
    );
}

/// A name no file declares is still told so, once, and no later place the
/// name is read says it again.
#[test]
fn a_name_the_other_file_does_not_declare_is_told_once() {
    let main = "import \"./store\" use Missing

agent name_of(missing: Missing) -> String:
    return \"none\"

agent make() -> Int:
    missing = Missing(\"a\")
    return 1
";
    let found = diagnostics("store.cor", STORE, main);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!((found[0].0, found[0].1.as_str()), ("E0306", "the module imported as `./store` has no declaration named `Missing`"), "{found:#?}");
}

/// A variant named in a `use` list was told it is private and should be
/// marked `public`, which a variant cannot be; beside its type, also that
/// this file declares it, which it does not.
#[test]
fn a_variant_in_a_use_list_is_told_it_comes_with_its_type() {
    let kinds = "public type Fail:\n    | Down(reason: String)\n    | Late\n";
    let body = "\n\nagent main() -> String:\n    failed = Down(\"x\")\n    return \"done\"\n";
    let said = "`Down` is part of `Fail` and comes with it, so it is not named in a `use` list".to_string();
    for (used, help) in [
        ("Fail, Down", "take `Down` out of the `use` list, and use it as it is"),
        ("Down, Fail", "take `Down` out of the `use` list, and use it as it is"),
        ("Down", "write `Fail` in the `use` list in place of `Down`, and use `Down` as it is"),
    ] {
        let found = diagnostics("store.cor", kinds, &format!("import \"./store\" use {used}{body}"));
        assert_eq!(found, [("E0348", said.clone(), Some(help.to_string()))], "{used}: {found:#?}");
    }
    let found = diagnostics("store.cor", kinds, &format!("import \"./store\" use Fail{body}"));
    assert!(found.is_empty(), "as the help says to write it: {found:#?}");
}
