//! Holds `format` to money as another CLDR implementation writes it, for
//! every locale CLDR lists.
//!
//! `fixtures/node-currency-reference.tsv` is what Node's `Intl.NumberFormat`
//! prints; its first line names the ICU and CLDR versions, and
//! `scripts/currency_reference_from_node.mjs` writes it.
//!
//! Where Corvid prints something else, `fixtures/corvid-differs-from-node.tsv`
//! must say what it prints and give one of the reasons that file declares,
//! so a difference is a recorded decision and never a surprise. A value that
//! differs with no line there fails; so does a line there that no longer
//! differs, and a line with no declared reason.
//!
//! After a change to the formatter or its data, run this test with
//! `CORVID_UPDATE_SNAPSHOTS=1`. It rewrites the list of differences: lines
//! that still hold keep their reason, lines that no longer differ go, and a
//! new difference is written with the reason `unexplained`, which the test
//! refuses until a person has looked at it and named the reason.

use corvid_currency::{format, Currency, Locale};
use corvid_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};

const REFERENCE: &str = include_str!("fixtures/node-currency-reference.tsv");
const DIFFERENCES_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/corvid-differs-from-node.tsv");

/// In the list of differences: every case of the locale, which is refused.
const EVERY_CASE: &str = "*";
const REFUSED: &str = "refused";
const UNEXPLAINED: &str = "unexplained";

/// The fixtures write a character that cannot be seen as `\u{hex}`.
fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let hidden = c == '\\'
            || c.is_control()
            || (c.is_whitespace() && c != ' ')
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
        if hidden {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn rows(file: &str) -> impl Iterator<Item = Vec<&str>> {
    file.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).map(|line| line.split('\t').collect())
}

/// What Corvid prints wherever it is not what the reference has: locale and
/// case, to the value. A refused locale is one entry, for every case.
fn corvid_differences() -> BTreeMap<(String, String), String> {
    let mut reference = rows(REFERENCE);
    let header = reference.next().expect("the reference has a header line");
    let cases: Vec<(&str, Currency, Decimal)> = header[1..]
        .iter()
        .map(|case| {
            let (code, amount) = case.split_once(' ').expect("a case is a currency and an amount");
            (*case, Currency::parse(code).expect(code), Decimal::parse(amount).expect(amount))
        })
        .collect();

    let mut differences = BTreeMap::new();
    let mut locales = 0;
    for row in reference {
        let tag = row[0];
        locales += 1;
        assert_eq!(row.len(), cases.len() + 1, "{tag} has a value for every case");
        let Ok(locale) = Locale::parse(tag) else {
            differences.insert((tag.to_string(), EVERY_CASE.to_string()), REFUSED.to_string());
            continue;
        };
        for ((case, currency, amount), node) in cases.iter().zip(&row[1..]) {
            let corvid = visible(&format(amount, *currency, &locale).unwrap_or_else(|error| format!("refused: {error}")));
            if corvid != *node {
                differences.insert((tag.to_string(), case.to_string()), corvid);
            }
        }
    }
    assert!(locales > 900, "the reference covers CLDR's locales, and only {locales} were read");
    differences
}

#[test]
fn every_locale_writes_money_as_the_reference_does() {
    let actual = corvid_differences();
    let listed_file = std::fs::read_to_string(DIFFERENCES_PATH).expect("the list of differences is beside the reference");

    // A reason is declared in the list's own header: `# reason <name>: <what it means>`.
    let reasons: BTreeSet<&str> = listed_file
        .lines()
        .filter_map(|line| line.strip_prefix("# reason "))
        .map(|line| line.split_once(':').expect("a reason is a name, a colon and what it means").0)
        .collect();
    // locale and case -> Corvid's value and the reason.
    let mut listed: BTreeMap<(String, String), (&str, &str)> = BTreeMap::new();
    for row in rows(&listed_file).skip(1) {
        assert_eq!(row.len(), 4, "a difference is locale, case, Corvid's value and the reason: {row:?}");
        assert!(listed.insert((row[0].to_string(), row[1].to_string()), (row[2], row[3])).is_none(), "listed twice: {row:?}");
    }

    if std::env::var("CORVID_UPDATE_SNAPSHOTS").is_ok() {
        let mut file: String = listed_file.lines().take_while(|line| line.starts_with('#')).map(|line| format!("{line}\n")).collect();
        file.push_str("locale\tcase\tcorvid\treason\n");
        for (key, corvid) in &actual {
            let reason = listed.get(key).map_or(UNEXPLAINED, |(_, reason)| reason);
            file.push_str(&format!("{}\t{}\t{corvid}\t{reason}\n", key.0, key.1));
        }
        std::fs::write(DIFFERENCES_PATH, file).expect("the list of differences can be rewritten");
        return;
    }

    let mut wrong = Vec::new();
    for (key, corvid) in &actual {
        let (tag, case) = key;
        match listed.get(key) {
            None => wrong.push(format!("{tag}\t{case}\t{corvid}\tdiffers from the reference and is not listed")),
            Some((expected, _)) if expected != corvid => wrong.push(format!("{tag}\t{case}\t{corvid}\tis listed as {expected}")),
            Some((_, reason)) if !reasons.contains(reason) || *reason == UNEXPLAINED => {
                wrong.push(format!("{tag}\t{case}\t{corvid}\tis listed with `{reason}`, which is not a reason the list declares"))
            }
            Some(_) => {}
        }
    }
    for (tag, case) in listed.keys().filter(|key| !actual.contains_key(*key)) {
        wrong.push(format!("{tag}\t{case}\tis listed as a difference, and Corvid now prints what the reference has"));
    }
    assert!(
        wrong.is_empty(),
        "{} values are not what the reference or the list of differences says. If each is right, rerun with \
         CORVID_UPDATE_SNAPSHOTS=1 and give every new line its reason:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// What readiness item 679 was about. Each value is also in the reference;
/// they are named here so the two locales with marks of their own for money
/// are held even if the reference is regenerated or a line is listed.
#[test]
fn swiss_french_and_austrian_money_use_their_marks_for_money() {
    let formatted = |amount: &str, code: &str, tag: &str| {
        visible(&format(&Decimal::parse(amount).unwrap(), Currency::parse(code).unwrap(), &Locale::parse(tag).unwrap()).unwrap())
    };
    assert_eq!(formatted("1234567.50", "CHF", "fr-CH"), r"1'234'567.50\u{a0}CHF");
    assert_eq!(formatted("-1234.50", "EUR", "fr-CH"), r"-1'234.50\u{a0}€");
    assert_eq!(formatted("1234567.50", "EUR", "de-AT"), r"€\u{a0}1.234.567,50");
    assert_eq!(formatted("-1234.50", "CHF", "de-AT"), r"-CHF\u{a0}1.234,50");
    // A script that is the language's own changes nothing.
    assert_eq!(formatted("1234.50", "CHF", "fr-Latn-CH"), formatted("1234.50", "CHF", "fr-CH"));
    // Their neighbours have no marks of their own for money.
    assert_eq!(formatted("1234567.50", "CHF", "de-CH"), r"CHF\u{a0}1'234'567.50");
    assert_eq!(formatted("1234567.50", "EUR", "fr-FR"), r"1\u{202f}234\u{202f}567,50\u{a0}€");
    assert_eq!(formatted("1234567.50", "EUR", "de-DE"), r"1.234.567,50\u{a0}€");
}
