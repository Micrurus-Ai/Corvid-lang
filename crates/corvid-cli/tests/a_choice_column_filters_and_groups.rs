//! A query filters and groups by a choice column
//! (`docs/proposals/filter-and-group-by-a-choice-column.md`).
//!
//! A column whose type is a choice of plain options (`Food`, `Travel`)
//! is the column an application most often filters and totals by. These
//! tests run `corvid` as a person would, on a real database: the filter,
//! the list test, the grouping and the `unique` rule each give the rows
//! Corvid's own `==` would, and what stays refused says why.

use std::path::Path;
use std::process::{Command, Output};

const EXPENSES: &str = r#"database money:
    engine: sqlite
    location: "money.sqlite"

choice Category:
    Food
    Travel
    Office

table Expense in money:
    key id: Int numbered
    what: String
    cost: Int
    category: Category

agent filled() -> Int:
    lunch = Expense.add("Lunch", 12, Food)
    train = Expense.add("Train", 40, Travel)
    dinner = Expense.add("Dinner", 30, Food)
    return Expense.all().count()

calc shown(total: Option<Int>) -> String:
    return match total:
        Some(n) -> n.to_string()
        None -> "none"
"#;

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"money\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), source).unwrap();
    dir
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// What the program printed, with its table created first.
fn ran(source: &str) -> String {
    let dir = project(source);
    for step in [&["migrate", "plan"][..], &["migrate", "up"][..], &["run", "--target", "interp"][..]] {
        let output = corvid(dir.path(), step);
        assert!(output.status.success(), "corvid {}: {}", step.join(" "), said(&output));
        if step[0] == "run" {
            return said(&output);
        }
    }
    unreachable!()
}

/// What `corvid check` says about a program it refuses.
fn refused(source: &str) -> String {
    let dir = project(source);
    let output = corvid(dir.path(), &["check"]);
    assert!(!output.status.success(), "the program was accepted: {}", said(&output));
    said(&output)
}

#[test]
fn a_filter_on_a_choice_column_gives_the_rows_with_that_option() {
    let printed = ran(&format!(
        "{EXPENSES}\nagent main() -> String:\n    rows = filled()\n    wanted = Travel\n    food = Expense.where(e -> e.category == Food).count()\n    not_food = Expense.where(e -> e.category != Food).count()\n    chosen = Expense.where(e -> e.category == wanted).sum(e -> e.cost)\n    either = Expense.where(e -> [Travel, Office].contains(e.category)).count()\n    office = Expense.where(e -> e.category == Office).count()\n    return food.to_string() + \" food, \" + not_food.to_string() + \" not food, \" + chosen.to_string() + \" on travel, \" + either.to_string() + \" travel or office, \" + office.to_string() + \" office\"\n"
    ));
    assert!(printed.contains("2 food, 1 not food, 40 on travel, 1 travel or office, 0 office"), "{printed}");
}

#[test]
fn a_grouping_by_a_choice_column_has_one_entry_per_option_with_rows() {
    let printed = ran(&format!(
        "{EXPENSES}\nagent main() -> String:\n    rows = filled()\n    totals = Expense.all().sum_by(e -> e.category, e -> e.cost)\n    counts = Expense.all().count_by(e -> e.category)\n    return shown(totals[Food]) + \" food, \" + shown(totals[Travel]) + \" travel, \" + shown(totals[Office]) + \" office; \" + shown(counts[Food]) + \" and \" + shown(counts[Travel]) + \" rows\"\n"
    ));
    assert!(printed.contains("42 food, 40 travel, none office; 2 and 1 rows"), "{printed}");
}

#[test]
fn a_unique_rule_on_a_choice_column_refuses_a_second_row_with_the_option() {
    let printed = ran(
        "database hall:\n    engine: sqlite\n    location: \"hall.sqlite\"\n\nchoice Role:\n    Chair\n    Member\n\ntable Seat in hall:\n    key id: Int numbered\n    holder: String\n    role: Role\n    unique role\n\nagent taken(holder: String, role: Role) -> String:\n    return match Seat.add(holder, role):\n        Ok(seat) -> holder + \" seated\"\n        Err(why) -> holder + \" refused\"\n\nagent main() -> String:\n    return taken(\"Ada\", Chair) + \", \" + taken(\"Ben\", Member) + \", \" + taken(\"Cy\", Chair)\n",
    );
    assert!(printed.contains("Ada seated, Ben seated, Cy refused"), "{printed}");
}

#[test]
fn a_type_whose_options_carry_values_is_still_refused_and_says_so() {
    let source = "database money:\n    engine: sqlite\n    location: \"money.sqlite\"\n\ntype Payment:\n    | Cash\n    | Card(number: String)\n\ntable Sale in money:\n    key id: Int numbered\n    paid: Payment\n\nagent main() -> Int:\n    return Sale.where(s -> s.paid == Cash).count()\n";
    let message = refused(source);
    assert!(
        message.contains("column `paid` is stored as JSON, and its type has an option that carries values, so the database cannot compare it"),
        "{message}"
    );
}

#[test]
fn ordering_by_a_choice_column_is_still_refused() {
    let message = refused(&format!(
        "{EXPENSES}\nagent main() -> Int:\n    return Expense.all().order_by(e -> e.category).take(5).count()\n"
    ));
    assert!(message.contains("column `category` is stored as JSON, so the database cannot order it"), "{message}");
}
