//! Holds `format` to money as ICU4C writes it, for every locale and every
//! currency.
//!
//! `fixtures/icu4c-currency-reference.txt` is what ICU4C prints, on the same
//! CLDR release as Corvid's own table; its first lines name the versions
//! and say how its lines are read, and
//! `scripts/currency_reference_from_icu4c.sh` writes it.
//!
//! Where Corvid prints something else, `fixtures/corvid-differs-from-icu4c.tsv`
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

const REFERENCE: &str = include_str!("fixtures/icu4c-currency-reference.txt");
const DIFFERENCES_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/corvid-differs-from-icu4c.tsv");

/// In the list of differences: every currency and amount of a locale that
/// is refused, or every amount of a currency that is.
const EVERY: &str = "*";
const REFUSED: &str = "refused";
const UNEXPLAINED: &str = "unexplained";
/// Where a line of the reference has the currency's symbol.
const SYMBOL: char = '\u{a4}';

/// The fixtures write a character that cannot be seen as `\u{hex}`.
/// `scripts/currency_reference_from_icu4c.cpp` has the same rule.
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

/// One value of the reference: an amount of a currency, and its text.
struct Expected<'a> {
    code: &'a str,
    amount: &'a str,
    text: String,
}

/// The reference, locale by locale, each value written out.
fn reference() -> Vec<(&'static str, Vec<Expected<'static>>)> {
    // A locale's own lines, by its tag; `locale A = B` is read from B's.
    let mut lines_of: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut same_as: Vec<(&str, Option<&str>)> = Vec::new();
    for line in REFERENCE.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
        if let Some(named) = line.strip_prefix("locale ") {
            match named.split_once(" = ") {
                Some((tag, other)) => same_as.push((tag, Some(other))),
                None => {
                    same_as.push((named, None));
                    lines_of.insert(named, Vec::new());
                }
            }
        } else {
            let (tag, _) = same_as.last().expect("the reference starts with a locale");
            lines_of.get_mut(tag).expect("a value line follows a locale with lines of its own").push(line);
        }
    }
    same_as
        .into_iter()
        .map(|(tag, other)| {
            let lines = &lines_of[other.unwrap_or(tag)];
            let mut values = Vec::new();
            for line in lines {
                let fields: Vec<&str> = line.split('\t').collect();
                assert!(fields.len() > 4, "{tag}: a line is two amounts, two texts and its currencies: {line}");
                for entry in &fields[4..] {
                    // Bare: the code is the symbol. `CODE=`: no symbol, and the text has no place for one.
                    let (code, symbol) = entry.split_once('=').unwrap_or((entry, entry));
                    for (amount, shape) in [(fields[0], fields[2]), (fields[1], fields[3])] {
                        values.push(Expected { code, amount, text: shape.replace(SYMBOL, symbol) });
                    }
                }
            }
            (tag, values)
        })
        .collect()
}

/// What Corvid prints wherever it is not what the reference has: locale,
/// currency and amount, to the value.
fn corvid_differences() -> BTreeMap<(String, String, String), String> {
    let mut differences = BTreeMap::new();
    let mut values = 0usize;
    let reference = reference();
    assert!(reference.len() > 900, "the reference covers CLDR's locales, and only {} were read", reference.len());
    for (tag, expected) in reference {
        values += expected.len();
        let Ok(locale) = Locale::parse(tag) else {
            differences.insert((tag.to_string(), EVERY.to_string(), EVERY.to_string()), REFUSED.to_string());
            continue;
        };
        for Expected { code, amount, text } in expected {
            let Ok(currency) = Currency::parse(code) else {
                differences.insert((tag.to_string(), code.to_string(), EVERY.to_string()), REFUSED.to_string());
                continue;
            };
            let amount_read = Decimal::parse(amount).expect(amount);
            let corvid = visible(&format(&amount_read, currency, &locale).unwrap_or_else(|error| format!("refused: {error}")));
            if corvid != text {
                differences.insert((tag.to_string(), code.to_string(), amount.to_string()), corvid);
            }
        }
    }
    assert!(values > 500_000, "the reference covers every currency in every locale, and only {values} values were read");
    differences
}

#[test]
#[ignore = "held from the commit that brings Corvid's own formatter: today's differs in 25,055 places"]
fn every_locale_writes_every_currency_as_the_reference_does() {
    let actual = corvid_differences();
    let listed_file = std::fs::read_to_string(DIFFERENCES_PATH).expect("the list of differences is beside the reference");

    // A reason is declared in the list's own header: `# reason <name>: <what it means>`.
    let reasons: BTreeSet<&str> = listed_file
        .lines()
        .filter_map(|line| line.strip_prefix("# reason "))
        .map(|line| line.split_once(':').expect("a reason is a name, a colon and what it means").0)
        .collect();
    // locale, currency and amount -> Corvid's value and the reason.
    let mut listed: BTreeMap<(String, String, String), (&str, &str)> = BTreeMap::new();
    for line in listed_file.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).skip(1) {
        let row: Vec<&str> = line.split('\t').collect();
        assert_eq!(row.len(), 5, "a difference is locale, currency, amount, Corvid's value and the reason: {row:?}");
        let key = (row[0].to_string(), row[1].to_string(), row[2].to_string());
        assert!(listed.insert(key, (row[3], row[4])).is_none(), "listed twice: {row:?}");
    }

    if std::env::var("CORVID_UPDATE_SNAPSHOTS").is_ok() {
        let mut file: String = listed_file.lines().take_while(|line| line.starts_with('#')).map(|line| format!("{line}\n")).collect();
        file.push_str("locale\tcurrency\tamount\tcorvid\treason\n");
        for (key, corvid) in &actual {
            let reason = listed.get(key).map_or(UNEXPLAINED, |(_, reason)| reason);
            file.push_str(&format!("{}\t{}\t{}\t{corvid}\t{reason}\n", key.0, key.1, key.2));
        }
        std::fs::write(DIFFERENCES_PATH, file).expect("the list of differences can be rewritten");
        return;
    }

    let mut wrong = Vec::new();
    for (key, corvid) in &actual {
        let (tag, code, amount) = key;
        match listed.get(key) {
            None => wrong.push(format!("{tag}\t{code}\t{amount}\t{corvid}\tdiffers from the reference and is not listed")),
            Some((expected, _)) if expected != corvid => wrong.push(format!("{tag}\t{code}\t{amount}\t{corvid}\tis listed as {expected}")),
            Some((_, reason)) if !reasons.contains(reason) || *reason == UNEXPLAINED => {
                wrong.push(format!("{tag}\t{code}\t{amount}\t{corvid}\tis listed with `{reason}`, which is not a reason the list declares"))
            }
            Some(_) => {}
        }
    }
    for (tag, code, amount) in listed.keys().filter(|key| !actual.contains_key(*key)) {
        wrong.push(format!("{tag}\t{code}\t{amount}\tis listed as a difference, and Corvid now prints what the reference has"));
    }
    let locales: BTreeSet<&String> = actual.keys().map(|(tag, _, _)| tag).collect();
    let refused = actual.keys().filter(|(_, code, _)| code == EVERY).count();
    assert!(
        wrong.is_empty(),
        "{} values are not what the reference or the list of differences says ({} differences in {} locales, {} of them \
         refused whole). If each is right, rerun with CORVID_UPDATE_SNAPSHOTS=1 and give every new line its reason. The first 60:\n{}",
        wrong.len(),
        actual.len(),
        locales.len(),
        refused,
        wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n")
    );
}
