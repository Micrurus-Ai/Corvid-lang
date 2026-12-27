//! Holds `format` to money as another CLDR implementation writes it, for
//! every locale CLDR lists.
//!
//! `fixtures/node-currency-reference.tsv` is what Node's `Intl.NumberFormat`
//! prints; its first line names the ICU and CLDR versions, and
//! `scripts/currency_reference_from_node.mjs` writes it. Where Corvid
//! prints something else, `fixtures/corvid-differs-from-node.tsv` must say
//! what and why, so a difference is a recorded decision and never a
//! surprise: a value that differs with no line there fails, and so does a
//! line there that no longer differs.

use corvid_currency::{format, Currency, Locale};
use corvid_decimal::Decimal;
use std::collections::BTreeMap;

const REFERENCE: &str = include_str!("fixtures/node-currency-reference.tsv");
const DIFFERENCES: &str = include_str!("fixtures/corvid-differs-from-node.tsv");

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

#[test]
fn every_locale_writes_money_as_the_reference_does() {
    let mut reference = rows(REFERENCE);
    let header = reference.next().expect("the reference has a header line");
    let cases: Vec<(&str, Currency, Decimal)> = header[1..]
        .iter()
        .map(|case| {
            let (code, amount) = case.split_once(' ').expect("a case is a currency and an amount");
            (*case, Currency::parse(code).expect(code), Decimal::parse(amount).expect(amount))
        })
        .collect();

    // locale and case -> what Corvid prints there, and whether the line was needed.
    let mut differences: BTreeMap<(&str, &str), (&str, bool)> = BTreeMap::new();
    for row in rows(DIFFERENCES).skip(1) {
        assert_eq!(row.len(), 4, "a difference is locale, case, Corvid's value and the reason: {row:?}");
        assert!(!row[3].trim().is_empty(), "a difference says why: {row:?}");
        assert!(differences.insert((row[0], row[1]), (row[2], false)).is_none(), "listed twice: {row:?}");
    }

    let mut wrong = Vec::new();
    let mut locales = 0;
    for row in reference {
        let tag = row[0];
        assert_eq!(row.len(), cases.len() + 1, "{tag} has a value for every case");
        let locale = match Locale::parse(tag) {
            Ok(locale) => locale,
            Err(error) => {
                wrong.push(format!("{tag}\t(every case)\trefused: {error}"));
                continue;
            }
        };
        locales += 1;
        for ((case, currency, amount), node) in cases.iter().zip(&row[1..]) {
            let corvid = visible(&format(amount, *currency, &locale).unwrap_or_else(|error| format!("refused: {error}")));
            match differences.get_mut(&(tag, *case)) {
                Some((expected, used)) => {
                    *used = true;
                    if corvid == *node {
                        wrong.push(format!("{tag}\t{case}\tis listed as a difference, and now matches the reference: {corvid}"));
                    } else if corvid != *expected {
                        wrong.push(format!("{tag}\t{case}\t{corvid}\tlisted as {expected}; the reference has {node}"));
                    }
                }
                None if corvid != *node => wrong.push(format!("{tag}\t{case}\t{corvid}\tthe reference has {node}")),
                None => {}
            }
        }
    }
    for ((tag, case), (_, used)) in &differences {
        if !used {
            wrong.push(format!("{tag}\t{case}\tis listed as a difference, and the reference has no such locale or case"));
        }
    }

    assert!(locales > 900, "the reference covers CLDR's locales, and only {locales} were read");
    assert!(
        wrong.is_empty(),
        "{} values are not what the reference or the list of differences says:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
