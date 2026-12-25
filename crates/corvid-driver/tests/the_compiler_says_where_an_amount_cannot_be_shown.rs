//! The compiler says where an amount cannot be shown
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 3).
//!
//! `format_currency` never rounds: an amount with more digits after the
//! point than its currency shows stops the program. An amount that always
//! has too many is a compile error, `E0519`, so neither `corvid run` nor
//! `corvid build` takes the program. An amount nothing bounds is a warning,
//! `W0501`, and the program still runs. Each fix the messages name runs on
//! the interpreter and as a built binary with the same answer.

#[path = "support/both_engines.rs"]
mod engines;
use corvid_driver::{analyze_with_config_at_path, compile_to_ir};
use engines::{both_engines, stopped_with};

const TYPES: &str = "
type Invoice:
    customer: String
    amount: Decimal where at_most_places(2)
    loose: Decimal
";

/// `body` after the types, with a `main` that hands it an invoice whose
/// loose amount is `loose`.
fn program(body: &str, loose: &str) -> String {
    format!("{TYPES}\n{body}\nagent main() -> String:\n    return shown(Invoice(\"Ada\", 12.50, {loose}))\n")
}

/// The codes the compiler gives `source`, errors and warnings together.
fn codes(source: &str) -> (bool, Vec<&'static str>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    let result = analyze_with_config_at_path(source, &path, None);
    let mut codes: Vec<&'static str> = result.diagnostics.iter().map(|d| d.code).collect();
    codes.extend(result.warnings.iter().map(|w| w.code));
    (result.ok(), codes)
}

#[test]
fn an_amount_that_never_fits_is_a_compile_error_on_both_engines() {
    let taxed = program("agent shown(i: Invoice) -> String:\n    return (i.amount * 1.0825).format_currency(\"USD\", \"en-US\")\n", "1.50");
    assert_eq!(codes(&taxed), (false, vec!["E0519"]));
    // `corvid run` and `corvid build` compile through the same front end.
    let refused = compile_to_ir(&taxed).expect_err("the program is refused before it runs");
    assert!(refused.iter().any(|d| d.code == "E0519"), "{refused:#?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_fixes_the_messages_name_run_on_both_engines() {
    // Rounded where it is shown.
    let rounded = program(
        "agent shown(i: Invoice) -> String:\n    return (i.amount * 1.0825).round_half_even(2).format_currency(\"USD\", \"en-US\")\n",
        "1.50",
    );
    assert_eq!(codes(&rounded), (true, vec![]));
    assert_eq!(both_engines(&rounded).await, Ok("$13.53".to_string()));
    // Rounded to the places of a currency chosen at run time.
    let chosen = program(
        "agent shown(i: Invoice) -> String:\n    yen: Currency = match \"JPY\".parse_currency():\n        Ok(code) -> code\n        Err(why) -> \"USD\"\n    return i.amount.round_half_even(yen.minor_digits()).format_currency(yen, \"ja-JP\")\n",
        "1.50",
    );
    assert_eq!(codes(&chosen), (true, vec![]));
    assert_eq!(both_engines(&chosen).await, Ok("￥12".to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_amount_chosen_or_opened_from_ruled_amounts_has_no_warning_and_runs_on_both_engines() {
    // Chosen by an `if`, and opened from an `Option` by a pattern: the
    // compiler follows the places through both, so nothing is said.
    let chosen = program(
        "agent shown(i: Invoice) -> String:\n    fee: Decimal = i.amount if i.amount > 10.00 else 0.00\n    maybe = Some(i.amount)\n    opened = match maybe:\n        Some(amount) -> amount\n        None -> 0.00\n    return fee.format_currency(\"USD\", \"en-US\") + \" \" + opened.format_currency(\"USD\", \"en-US\")\n",
        "1.50",
    );
    assert_eq!(codes(&chosen), (true, vec![]));
    assert_eq!(both_engines(&chosen).await, Ok("$12.50 $12.50".to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_amount_nothing_bounds_is_a_warning_and_still_runs() {
    let body = "agent shown(i: Invoice) -> String:\n    return i.loose.format_currency(\"USD\", \"en-US\")\n";
    assert_eq!(codes(&program(body, "1.50")), (true, vec!["W0501"]));
    // What the warning is about: the same program, given an amount with
    // three places, stops on both engines.
    assert_eq!(both_engines(&program(body, "1.50")).await, Ok("$1.50".to_string()));
    let stopped = both_engines(&program(body, "1.005")).await.unwrap_err();
    stopped_with(&stopped, "1.005 has more digits after the point than USD shows (2)");
}
