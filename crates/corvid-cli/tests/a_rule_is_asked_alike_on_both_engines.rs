//! `Type.field.check(value)` answers alike on the interpreter and in
//! native code (`docs/proposals/ask-a-rule-before-storing.md`): a value a
//! field's rule takes comes back as `Ok(value)`, and one it refuses as
//! `Err(Refused)` holding the field, the rule as the source writes it, the
//! sentence a refused input of that rule is told, and the value as found.
//!
//! One program runs on both engines and the whole output is compared: a
//! built-in rule on text, a list, an exact decimal and an optional value; a
//! calc rule with the author's own words; `?` handing a refusal on; and a
//! table's rule asked inside the file that declares it, from an agent
//! another file imports, beside a public type imported by name.

use std::path::Path;
use std::process::Command;

const PEOPLE: &str = r#"database people:
    engine: sqlite
    location: "people.sqlite"

table Person:
    key id: Int numbered
    name: String where len_between(2, 60)
    points: Int where between(1, 9)

public type Badge:
    label: String where not_blank

public agent named(name: String) -> Result<String, Refused>:
    return Person.name.check(name)

public agent scored(points: Int) -> Result<Int, Refused>:
    kept = Person.points.check(points)?
    return Ok(kept * 10)
"#;

const MAIN: &str = r#"import "./people" use Badge, named, scored

calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    tags: List<String> where len_between(1, 2)
    price: Decimal where between(0.50, 20.00)
    nick: Option<String> where len_between(2, 8)

agent said(answer: Result<String, Refused>) -> String:
    return match answer:
        Ok(value) -> "took " + value
        Err(refused) -> "refused " + refused.field + " | " + refused.rule + " | " + refused.message + " | " + refused.found

agent main() -> String:
    lines = [said(named("Ada")), said(named("A")), said(Badge.label.check("  ")), said(Order.sku.check("SKU-123456")), said(Order.sku.check("nope"))]
    tags = match Order.tags.check(["a", "b", "c"]):
        Ok(_) -> "took tags"
        Err(refused) -> "refused " + refused.found
    price = match Order.price.check(25.00):
        Ok(_) -> "took price"
        Err(refused) -> "refused " + refused.found + " | " + refused.message
    nick = match Order.nick.check(None):
        Ok(_) -> "took no nick"
        Err(refused) -> "refused " + refused.found
    long_nick = match Order.nick.check(Some("much too long")):
        Ok(_) -> "took nick"
        Err(refused) -> "refused " + refused.found
    points = match scored(3):
        Ok(n) -> "scored " + n.to_string()
        Err(refused) -> "refused " + refused.found
    too_many = match scored(12):
        Ok(n) -> "scored " + n.to_string()
        Err(refused) -> "refused " + refused.found + " | " + refused.rule
    return lines[0] + "\n" + lines[1] + "\n" + lines[2] + "\n" + lines[3] + "\n" + lines[4] + "\n" + tags + "\n" + price + "\n" + nick + "\n" + long_nick + "\n" + points + "\n" + too_many
"#;

const EXPECTED: &str = "took Ada\n\
refused name | len_between(2, 60) | Write text of 2 to 60 characters. | \"A\"\n\
refused label | not_blank | Write text that is not blank. | \"  \"\n\
took SKU-123456\n\
refused sku | valid_sku | Use the format SKU-123456 | \"nope\"\n\
refused a list of 3 items\n\
refused 25.00 | Write a number between 0.50 and 20.00.\n\
took no nick\n\
refused \"much too long\"\n\
scored 30\n\
refused 12 | between(1, 9)";

fn run(dir: &Path, target: &str) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .current_dir(dir)
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string(), String::from_utf8_lossy(&output.stderr).to_string())
}

#[test]
fn a_rule_is_asked_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("people.cor"), PEOPLE).unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    // The program declares a table, so it starts only once the table is in
    // its database, though asking a rule never reads it.
    for step in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--program", "main.cor"][..]] {
        let migrated = Command::new(env!("CARGO_BIN_EXE_corvid")).args(step).current_dir(dir.path()).output().unwrap();
        assert!(migrated.status.success(), "{step:?}: {}{}", String::from_utf8_lossy(&migrated.stdout), String::from_utf8_lossy(&migrated.stderr));
    }
    let interpreted = run(dir.path(), "interp");
    assert_eq!((interpreted.0, interpreted.1.as_str()), (Some(0), EXPECTED), "the interpreter: {}", interpreted.2);
    let native = run(dir.path(), "native");
    assert_eq!((native.0, native.1.as_str()), (Some(0), EXPECTED), "native code: {}", native.2);
}
