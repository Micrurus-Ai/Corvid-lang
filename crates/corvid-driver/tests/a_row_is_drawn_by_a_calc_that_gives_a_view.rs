//! `items.show_each(draw)` marks a row whose drawing stops and draws the
//! rest (docs/proposals/one-row-that-cannot-be-shown.md). That is safe only
//! when drawing a row changes nothing, and hides nothing only when what is
//! drawn is a view the mark can stand in for, so the compiler holds both:
//! `draw` names a `calc` (E0745), and the calc gives a `View` or a table's
//! row, a `List<View>` (E0746).

use corvid_driver::compile;

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    compile(source).diagnostics.into_iter().filter(|d| d.code.starts_with('E')).map(|d| (d.code, d.message, d.hint)).collect()
}

fn program(declarations: &str, rows: &str) -> String {
    format!("import \"std:ui\" as ui\nimport \"std:ui\" use View\n\n{declarations}\n\nagent page() -> String:\n    names = [\"Ada\", \"Grace\"]\n    rows = {rows}\n    return ui.page(\"Names\", [ui.unordered_list(rows)])\n")
}

#[test]
fn a_calc_that_draws_a_view_or_a_row_compiles() {
    let view = program("calc name_item(name: String) -> View:\n    return ui.list_item([ui.inline_text(name)])", "names.show_each(name_item)");
    assert_eq!(errors(&view), [], "{view}");
    let row = "import \"std:ui\" as ui\nimport \"std:ui\" use View\n\ncalc name_row(name: String) -> List<View>:\n    return [ui.inline_text(name)]\n\nagent page() -> String:\n    rows = [\"Ada\"].show_each(name_row)\n    return ui.page(\"Names\", [ui.table(\"Names\", [\"Name\"], rows)])\n";
    assert_eq!(errors(row), [], "{row}");
}

#[test]
fn a_row_drawn_by_an_agent_or_a_lambda_is_refused() {
    let by_agent = program("agent name_item(name: String) -> View:\n    return ui.list_item([ui.inline_text(name)])", "names.show_each(name_item)");
    let found = errors(&by_agent);
    assert_eq!(found.iter().map(|(code, ..)| *code).collect::<Vec<_>>(), ["E0745"], "{found:#?}");
    assert_eq!(found[0].1, "`show_each` draws each row with a calc, named here, and this is a name that is not a calc");
    assert!(found[0].2.as_deref().is_some_and(|hint| hint.contains("This row could not be shown.") && hint.contains("show_each(expense_row)")), "{found:#?}");

    let by_lambda = program("", "names.show_each(n -> ui.list_item([ui.inline_text(n)]))");
    let found = errors(&by_lambda);
    assert_eq!(found.iter().map(|(code, ..)| *code).collect::<Vec<_>>(), ["E0745"], "{found:#?}");
    assert!(found[0].1.ends_with("this is a lambda"), "{found:#?}");
}

#[test]
fn a_calc_that_gives_something_not_drawn_is_refused() {
    let text = program("calc name_text(name: String) -> String:\n    return name", "names.show_each(name_text)");
    let found = errors(&text);
    assert_eq!(found.first().map(|(code, ..)| *code), Some("E0746"), "{found:#?}");
    assert_eq!(found[0].1, "`show_each` draws each row as a `View` or a table's row (`List<View>`), and `name_text` gives `String`");
    assert!(found[0].2.as_deref().is_some_and(|hint| hint.contains("use `map`")), "{found:#?}");
}
