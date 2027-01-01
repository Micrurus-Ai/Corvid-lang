//! Whether an amount fits the currency it is shown in: the checker follows
//! how many digits after the point a `Decimal` can have to each
//! `format_currency` call (docs/proposals/an-amount-the-page-cannot-show.md,
//! slice 3). One test per row of the proposal's table, and for a currency
//! chosen at run time.

use super::check;
use crate::errors::{TypeErrorKind, TypeWarningKind};

const RULED: &str = "
type Money = Decimal

type Invoice:
    customer: String
    amount: Decimal where at_most_places(2)
    rate: Decimal where at_most_places(4)
    loose: Decimal
    units: Money where at_most_places(0)
";

/// What `body` makes the checker say about money: each amount known never
/// to fit, as (places, currency, digits), and each amount not known to fit,
/// as its name and currency.
fn said(body: &str) -> (Vec<(u8, String, u8)>, Vec<(Option<String>, String)>) {
    let checked = check(&format!("{RULED}\n{body}"));
    let mut never = Vec::new();
    for error in &checked.errors {
        match &error.kind {
            TypeErrorKind::AmountNeverFitsCurrency { places, currency, digits, .. } => {
                never.push((*places, currency.clone(), *digits))
            }
            other => panic!("only money errors are expected, got {other:?} in\n{body}"),
        }
    }
    let unbounded = checked
        .warnings
        .iter()
        .filter_map(|warning| match &warning.kind {
            TypeWarningKind::AmountNotBoundedForCurrency { amount, currency, .. } => {
                Some((amount.clone(), currency.clone()))
            }
            _ => None,
        })
        .collect();
    (never, unbounded)
}

fn fits(body: &str) {
    assert_eq!(said(body), (vec![], vec![]), "nothing is said about\n{body}");
}

fn not_known(body: &str) -> Vec<(Option<String>, String)> {
    let (never, unbounded) = said(body);
    assert!(never.is_empty(), "no error for\n{body}\ngot {never:?}");
    assert_eq!(unbounded.len(), 1, "one warning for\n{body}");
    unbounded
}

fn never_fits(body: &str) -> (u8, String, u8) {
    let (never, unbounded) = said(body);
    assert!(unbounded.is_empty(), "no warning beside the error for\n{body}\ngot {unbounded:?}");
    assert_eq!(never.len(), 1, "one error for\n{body}");
    never[0].clone()
}

#[test]
fn a_number_written_in_the_source_has_the_places_it_is_written_with() {
    fits("agent main() -> String:\n    price: Decimal = 19.90\n    return price.format_currency(\"USD\", \"en-US\")\n");
    fits("agent main() -> String:\n    price: Decimal = 5\n    return price.format_currency(\"JPY\", \"ja-JP\")\n");
    assert_eq!(
        never_fits("agent main() -> String:\n    price: Decimal = 1.005\n    return price.format_currency(\"USD\", \"en-US\")\n"),
        (3, "USD".to_string(), 2)
    );
    assert_eq!(
        never_fits("agent main() -> String:\n    price: Decimal = 5.5\n    return price.format_currency(\"JPY\", \"ja-JP\")\n"),
        (1, "JPY".to_string(), 0)
    );
    // Trailing zeros count: a `Decimal` keeps its scale and prints it.
    assert_eq!(
        never_fits("agent main() -> String:\n    price: Decimal = 1.500\n    return price.format_currency(\"USD\", \"en-US\")\n"),
        (3, "USD".to_string(), 2)
    );
}

#[test]
fn a_field_or_parameter_with_at_most_places_has_at_most_that_many() {
    fits("agent main(i: Invoice) -> String:\n    return i.amount.format_currency(\"USD\", \"en-US\")\n");
    fits("agent main(i: Invoice) -> String:\n    return i.units.format_currency(\"JPY\", \"ja-JP\")\n");
    fits("agent main(amount: Decimal where at_most_places(2)) -> String:\n    return amount.format_currency(\"EUR\", \"de-DE\")\n");
    fits("agent main(amount: Decimal where between(0.01, 100000) and at_most_places(2)) -> String:\n    return amount.format_currency(\"USD\", \"en-US\")\n");
    // Up to four places is not known to fit two; two fit a currency of three.
    assert_eq!(
        not_known("agent main(i: Invoice) -> String:\n    return i.rate.format_currency(\"USD\", \"en-US\")\n"),
        [(Some("i.rate".to_string()), "USD".to_string())]
    );
    fits("agent main(i: Invoice) -> String:\n    return i.amount.format_currency(\"KWD\", \"en-US\")\n");
}

#[test]
fn a_rounded_amount_has_exactly_the_places_it_was_rounded_to() {
    fits("agent main(i: Invoice) -> String:\n    return (i.loose * 1.0825).round_half_even(2).format_currency(\"USD\", \"en-US\")\n");
    fits("agent main(i: Invoice) -> String:\n    return (i.loose / 3).round_floor(0).format_currency(\"JPY\", \"ja-JP\")\n");
    fits("agent main(i: Invoice) -> String:\n    tax = (i.loose * 0.2).round_half_up(2)\n    return tax.format_currency(\"GBP\", \"en-GB\")\n");
    assert_eq!(
        never_fits("agent main(i: Invoice) -> String:\n    return i.loose.round_half_even(3).format_currency(\"USD\", \"en-US\")\n"),
        (3, "USD".to_string(), 2)
    );
}

#[test]
fn a_sum_has_the_larger_places_and_a_product_the_two_added() {
    fits("agent main(a: Invoice, b: Invoice) -> String:\n    return (a.amount + b.amount - 1.5).format_currency(\"USD\", \"en-US\")\n");
    // A whole number changes nothing.
    fits("agent main(i: Invoice, count: Int) -> String:\n    return (i.amount * count * 3).format_currency(\"USD\", \"en-US\")\n");
    // Two places times four is at least four.
    assert_eq!(
        never_fits("agent main(price: Decimal where at_most_places(2)) -> String:\n    return (price * 1.0825).format_currency(\"USD\", \"en-US\")\n"),
        (4, "USD".to_string(), 2)
    );
    // Two places times two is at most four, perhaps fewer: not known.
    not_known("agent main(a: Invoice, b: Invoice) -> String:\n    return (a.amount * b.amount).format_currency(\"USD\", \"en-US\")\n");
}

#[test]
fn anything_else_is_not_known_and_named_in_the_warning() {
    assert_eq!(
        not_known("agent main(amount: Decimal) -> String:\n    return amount.format_currency(\"USD\", \"en-US\")\n"),
        [(Some("amount".to_string()), "USD".to_string())]
    );
    assert_eq!(
        not_known("agent main(i: Invoice) -> String:\n    return i.loose.format_currency(\"USD\", \"en-US\")\n"),
        [(Some("i.loose".to_string()), "USD".to_string())]
    );
    assert_eq!(
        not_known(
            "calc amount_of(text: String) -> Decimal:\n    return match text.parse_decimal():\n        Ok(amount) -> amount\n        Err(why) -> 0\n\nagent main(text: String) -> String:\n    return amount_of(text).format_currency(\"USD\", \"en-US\")\n"
        ),
        [(None, "USD".to_string())]
    );
}

#[test]
fn a_local_has_what_every_value_written_to_it_can_have() {
    // Rounded later: either value, so not known, and never an error.
    not_known("agent main() -> String:\n    x: Decimal = 1.005\n    x = x.round_half_even(2)\n    return x.format_currency(\"USD\", \"en-US\")\n");
    // A sum of ruled amounts in a loop stays within their places.
    fits(
        "agent main(invoices: List<Invoice>) -> String:\n    total: Decimal = 0\n    for i in invoices:\n        total = total + i.amount\n    return total.format_currency(\"USD\", \"en-US\")\n",
    );
    fits(
        "agent main(invoices: List<Invoice>) -> String:\n    total: Decimal = 0\n    for i in invoices:\n        total += i.amount\n    return total.format_currency(\"USD\", \"en-US\")\n",
    );
    // A write after the call in the source still counts: the loop comes
    // back to the call with it.
    not_known(
        "agent main(n: Int) -> String:\n    total: Decimal = 1.00\n    shown = \"\"\n    for i in [1, 2]:\n        shown = shown + total.format_currency(\"USD\", \"en-US\")\n        total = total * 1.5\n    return shown\n",
    );
    // A loop's variable is not followed.
    not_known("agent main(amounts: List<Decimal>) -> String:\n    shown = \"\"\n    for a in amounts:\n        shown = shown + a.format_currency(\"USD\", \"en-US\")\n    return shown\n");
}

/// What a route reads from its request is one value for the whole body, so
/// the line the warning itself says to write is not warned about there.
#[test]
fn a_requests_currency_fits_an_amount_rounded_to_its_own_places() {
    let route = |line: &str| {
        format!(
            "type Asked:
    amount: Decimal
    currency: Currency
    other: Currency

traces: none

server shop:
    timeout: 30s
    route GET \"/shown\" query Asked -> json String:
        return {line}
    route POST \"/shown\" body Asked -> json String:
        return {}
",
            line.replace("query.", "body.")
        )
    };
    fits(&route("query.amount.round_half_even(query.currency.minor_digits()).format_currency(query.currency, \"pl-PL\")"));
    for line in [
        "query.amount.format_currency(query.currency, \"pl-PL\")",
        "query.amount.round_half_even(query.other.minor_digits()).format_currency(query.currency, \"pl-PL\")",
    ] {
        let (never, unbounded) = said(&route(line));
        assert!(never.is_empty() && unbounded.len() == 2, "{line}: {never:?} {unbounded:?}");
    }
}

#[test]
fn a_currency_chosen_at_run_time_fits_an_amount_rounded_to_its_own_places() {
    fits("agent main(i: Invoice, currency: Currency) -> String:\n    return i.loose.round_half_even(currency.minor_digits()).format_currency(currency, \"en-US\")\n");
    fits(
        "agent main(i: Invoice, currency: Currency) -> String:\n    places = currency.minor_digits()\n    shown = i.loose.round_half_even(places)\n    return shown.format_currency(currency, \"en-US\")\n",
    );
    // An amount with no places fits every currency.
    fits("agent main(i: Invoice, currency: Currency) -> String:\n    return i.units.format_currency(currency, \"en-US\")\n");
    assert_eq!(
        not_known("agent main(i: Invoice, currency: Currency) -> String:\n    return i.amount.format_currency(currency, \"en-US\")\n"),
        [(Some("i.amount".to_string()), "currency".to_string())]
    );
    // Rounded to another currency's places.
    not_known(
        "agent main(i: Invoice, currency: Currency, other: Currency) -> String:\n    return i.loose.round_half_even(other.minor_digits()).format_currency(currency, \"en-US\")\n",
    );
    // A currency written once in the source is read through its name.
    fits("agent main(i: Invoice) -> String:\n    euro: Currency = \"EUR\"\n    return i.loose.round_half_even(euro.minor_digits()).format_currency(euro, \"de-DE\")\n");
    assert_eq!(
        never_fits("agent main(i: Invoice) -> String:\n    yen: Currency = \"JPY\"\n    return i.amount.round_half_even(2).format_currency(yen, \"ja-JP\")\n"),
        (2, "JPY".to_string(), 0)
    );
}

/// A table whose amounts are ruled, for the totals a query gives.
const SPENDING: &str = "
database money:
    engine: sqlite
    location: \"money.sqlite\"

table Expense in money:
    key id: Int numbered
    category: String
    amount: Decimal where at_most_places(2)
    rate: Decimal where at_most_places(4)
";

#[test]
fn a_total_of_a_ruled_column_has_at_most_the_columns_places() {
    // The sum of amounts of at most two places has at most two; no rows
    // give zero, which has none.
    fits(&format!(
        "{SPENDING}\nagent main() -> String:\n    return Expense.all().sum(e -> e.amount).format_currency(\"USD\", \"en-US\")\n"
    ));
    fits(&format!(
        "{SPENDING}\nagent main() -> String:\n    total = Expense.where(e -> e.category == \"food\").sum(e -> e.amount)\n    return total.format_currency(\"USD\", \"en-US\")\n"
    ));
    // Each group's total, read from the map and opened.
    fits(&format!(
        "{SPENDING}\nagent main() -> String:\n    return match Expense.all().sum_by(e -> e.category, e -> e.amount)[\"food\"]:\n        Some(total) -> total.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n"
    ));
    // A column of four places is still not known to fit two.
    not_known(&format!(
        "{SPENDING}\nagent main() -> String:\n    return Expense.all().sum(e -> e.rate).format_currency(\"USD\", \"en-US\")\n"
    ));
}

#[test]
fn the_least_or_greatest_of_a_ruled_column_has_its_places() {
    fits(&format!(
        "{SPENDING}\nagent main() -> String:\n    return match Expense.all().max(e -> e.amount):\n        Some(most) -> most.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n"
    ));
    fits(&format!(
        "{SPENDING}\nagent main() -> String:\n    least = Expense.all().min(e -> e.amount)\n    return match least:\n        Some(amount) -> amount.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n"
    ));
}

#[test]
fn a_choice_between_amounts_has_the_places_of_either() {
    // Two places or three: not known, and never an error.
    assert_eq!(
        not_known("agent main(urgent: Bool) -> String:\n    fee: Decimal = 1.25 if urgent else 0.125\n    return fee.format_currency(\"USD\", \"en-US\")\n"),
        [(Some("fee".to_string()), "USD".to_string())]
    );
    // Four places either way: always too many.
    assert_eq!(
        never_fits("agent main(urgent: Bool) -> String:\n    fee: Decimal = 1.2500 if urgent else 0.1250\n    return fee.format_currency(\"USD\", \"en-US\")\n"),
        (4, "USD".to_string(), 2)
    );
    // Two ruled amounts, or a whole number.
    fits("agent main(a: Invoice, b: Invoice, pick: Int) -> String:\n    chosen = match pick:\n        1 -> a.amount\n        2 -> b.amount\n        _ -> 0\n    return chosen.format_currency(\"USD\", \"en-US\")\n");
}

#[test]
fn an_amount_opened_from_an_option_has_the_places_of_the_amount_inside() {
    fits("agent main(i: Invoice) -> String:\n    maybe = Some(i.amount)\n    return match maybe:\n        Some(amount) -> amount.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n");
    // With a default of its own.
    fits("agent main(i: Invoice, has: Bool) -> String:\n    maybe = Some(i.amount) if has else None\n    shown = match maybe:\n        Some(amount) -> amount\n        None -> 0.00\n    return shown.format_currency(\"USD\", \"en-US\")\n");
    // Opened with `?`.
    fits("agent shown(i: Invoice) -> Option<String>:\n    maybe = Some(i.amount)\n    amount = maybe?\n    return Some(amount.format_currency(\"USD\", \"en-US\"))\n");
    // An option of an unruled amount stays not known.
    not_known("agent main(i: Invoice) -> String:\n    return match Some(i.loose):\n        Some(amount) -> amount.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n");
    // A list is a shared cell that can change in place, so a read from a
    // list held in a local is not followed.
    not_known("agent main(i: Invoice) -> String:\n    amounts = [i.amount]\n    return match amounts.first():\n        Some(amount) -> amount.format_currency(\"USD\", \"en-US\")\n        None -> \"none\"\n");
}

#[test]
fn the_messages_say_what_is_wrong_and_the_line_that_fixes_it() {
    let checked = check(&format!(
        "{RULED}\nagent main(price: Decimal where at_most_places(2), i: Invoice) -> String:\n    return (price * 1.0825).format_currency(\"USD\", \"en-US\") + i.loose.format_currency(\"USD\", \"en-US\")\n"
    ));
    let [error] = checked.errors.as_slice() else { panic!("one error: {:?}", checked.errors) };
    assert_eq!(error.kind.code(), "E0519");
    assert_eq!(
        error.kind.message(),
        "this amount always has at least 4 digits after the point and USD shows 2 digits, so `format_currency` would stop the program every time this runs: it never rounds"
    );
    assert_eq!(
        error.kind.hint().as_deref(),
        Some("round it first, with the rounding you mean, such as `(...).round_half_even(2)`; for a currency chosen at run time, round to `currency.minor_digits()`")
    );
    let warnings: Vec<_> = checked.warnings.iter().filter(|w| w.kind.code() == "W0501").collect();
    let [warning] = warnings.as_slice() else { panic!("one warning: {:?}", checked.warnings) };
    assert_eq!(
        warning.message(),
        "nothing bounds how many digits after the point `i.loose` has, and `format_currency` stops the program when an amount has more than USD shows (2 digits)"
    );
    assert_eq!(
        warning.hint().as_deref(),
        Some("round it where it is shown, such as `i.loose.round_half_even(2)`, or put `at_most_places(2)` on the field or parameter it comes from")
    );
}

/// `x.abs()` has the digits after the point `x` has: a refund shown
/// without its sign needs no rounding the amount itself did not need. It
/// was not followed, so a literal with one place drew the warning.
#[test]
fn the_absolute_value_of_an_amount_has_the_places_the_amount_has() {
    fits("agent main() -> String:\n    owed: Decimal = -12.5\n    return owed.abs().format_currency(\"USD\", \"en-US\")\n");
    fits("agent main(i: Invoice) -> String:\n    return i.amount.abs().format_currency(\"USD\", \"en-US\")\n");
    fits("agent main(i: Invoice) -> String:\n    return (i.amount - i.amount).abs().format_currency(\"USD\", \"en-US\")\n");
    // What is not known to fit is still not known to fit without its sign.
    assert_eq!(not_known("agent main(i: Invoice) -> String:\n    return i.loose.abs().format_currency(\"USD\", \"en-US\")\n").len(), 1);
    assert_eq!(
        never_fits("agent main() -> String:\n    owed: Decimal = -1.005\n    return owed.abs().format_currency(\"USD\", \"en-US\")\n"),
        (3, "USD".to_string(), 2)
    );
}

/// An amount with a rule that allows more places than the currency shows
/// is told what the rule allows: "nothing bounds" was not true of it.
#[test]
fn an_amount_bounded_above_its_currency_is_told_its_bound() {
    let checked = check(&format!("{RULED}
agent main(i: Invoice) -> String:
    return i.amount.format_currency(\"JPY\", \"ja-JP\")
"));
    let warned: Vec<String> = checked.warnings.iter().filter(|w| w.kind.code() == "W0501").map(|w| w.message()).collect();
    assert_eq!(warned, ["`i.amount` can have up to 2 digits after the point, and `format_currency` stops the program when an amount has more than JPY shows (no digits)"]);
}

/// A chain of sums is checked in the time it takes to read it, on its own
/// and inside a loop that carries it round. Each line more once doubled the
/// work, so forty of them did not finish.
#[test]
fn a_long_chain_of_amounts_is_checked_quickly() {
    let chain = |indent: &str| -> String { (1..=60).map(|n| format!("{indent}x{n} = x{0} + x{0}
", n - 1)).collect() };
    let started = std::time::Instant::now();
    let (never, may) = said(&format!("agent show() -> String:
    x0: Decimal = 1.25
{}    return x60.format_currency(\"USD\", \"en-US\")
", chain("    ")));
    assert!(never.is_empty() && may.is_empty(), "two places plus two places is two: {never:?} {may:?}");
    let (never, may) = said(&format!(
        "agent show() -> String:
    x0: Decimal = 1.25
    for n in [1, 2]:
{}        x0 = x60
    return x0.format_currency(\"USD\", \"en-US\")
",
        chain("        ")
    ));
    assert!(never.is_empty() && may.is_empty(), "carried round a loop it is still two: {never:?} {may:?}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
}

/// A total of many amounts, each under a name of its own, takes the time it
/// takes to read them: working out one name looks at no other's answer.
#[test]
fn a_total_of_many_named_amounts_is_checked_quickly() {
    let took = |amounts: usize| {
        let named: String = (0..amounts).map(|n| format!("    x{n}: Decimal = 1.25
    total += x{n}
")).collect();
        let body = format!("agent show() -> String:
    total: Decimal = 0
{named}    return total.format_currency(\"USD\", \"en-US\")
");
        let started = std::time::Instant::now();
        fits(&body);
        started.elapsed()
    };
    let (few, many) = (took(2_000), took(20_000));
    assert!(many < few * 40 + std::time::Duration::from_secs(1), "ten times the amounts took {many:?} against {few:?}");
}

/// A loop's variable may have the name of a request's value, and holds
/// another currency on each pass: the amount kept from the pass before was
/// rounded to another currency's places.
#[test]
fn a_loop_variable_named_as_a_requests_value_is_not_one_value() {
    let source = "type Asked:\n    amount: Decimal\n    currency: Currency\n\ntype Basket:\n    items: List<Asked>\n\ntraces: none\n\nserver shop:\n    timeout: 30s\n    route POST \"/shown\" body Basket -> json String:\n        shown = \"\"\n        kept: Decimal = 0\n        for body in body.items:\n            shown = kept.format_currency(body.currency, \"en-US\")\n            kept = body.amount.round_half_even(body.currency.minor_digits())\n        return shown\n";
    assert_eq!(not_known(source), [(Some("kept".to_string()), "body.currency".to_string())]);
}
