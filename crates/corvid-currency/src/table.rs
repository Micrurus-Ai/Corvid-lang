//! The table of how each locale writes money, read once.
//!
//! `cldr_money.txt` is written from a pinned release of Unicode CLDR by
//! `scripts/currency_table_from_cldr.py` and is never edited by hand. That
//! script applies CLDR's rules (which pattern, which symbol, where a space
//! goes beside a symbol made of letters), so what is left to do here is
//! look a locale and a currency up. Its lines:
//!
//! - `fractions 2 <TAB> JPY=0 ...`: the digits after the point a currency
//!   shows, and each currency that shows another number.
//! - `currencies <TAB> AED ...`: every ISO 4217 code CLDR names.
//! - `spacing <TAB> text`: what `\s` in an affix stands for.
//! - `system arab <TAB> ٠١٢٣٤٥٦٧٨٩ [<TAB> flag]`: a numbering system's ten
//!   digits. `no-spacing`: its digits are not decimal digits to Unicode, so
//!   `\s` beside them is nothing. `own-marks`: CLDR's root gives it marks of
//!   its own, so a locale without a section for it cannot borrow its Latin one.
//! - `script de <TAB> Latn`, `script zh-TW <TAB> Hant`: the script a language
//!   is written in where a tag does not say, in general and in one region.
//! - `locale de-CH <TAB> de-Latn-CH ...`: a locale, and the keys it answers
//!   to: language, script, then region and variants where it has them. The
//!   root is `und`. A last field `= de` gives it the lines of `de`.
//! - `digits latn`: one numbering system of the locale above; its first is
//!   the one it uses when a tag names none.
//! - any other line is a way of writing an amount in that system: decimal
//!   mark, grouping mark, `last group,groups before it,least digits before
//!   grouping starts`, then what goes before and after a positive amount and
//!   before and after a negative one, with `¤` for the currency's symbol;
//!   then the currencies written so. `USD=$` has the symbol `$`, a bare
//!   `CHF` has its code, `PTE=` has nothing, and `*` is every currency no
//!   other line of the section names.
//!
//! In a field, `\u{hex}` is a character that cannot be seen and `\0` is the
//! empty text.

use std::collections::HashMap;
use std::sync::LazyLock;

const SOURCE: &str = include_str!("cldr_money.txt");

/// Where an affix has the currency's symbol.
pub(crate) const SYMBOL: char = '\u{a4}';
/// Where an affix has CLDR's spacing between a symbol and the digits. A
/// private-use character: the table writes it `\s`.
pub(crate) const SPACING: char = '\u{e000}';

pub(crate) type Code = [u8; 3];

/// One way of writing an amount: its marks, its grouping and its affixes.
#[derive(Debug)]
pub(crate) struct Style {
    pub decimal: String,
    pub group: String,
    /// The size of the last group of digits; 0 for no grouping.
    pub primary: usize,
    /// The size of the groups before it.
    pub secondary: usize,
    /// Grouping starts when the digits before the first mark would be at least this many.
    pub minimum: usize,
    pub positive_prefix: String,
    pub positive_suffix: String,
    pub negative_prefix: String,
    pub negative_suffix: String,
}

/// How a locale writes every currency in one numbering system.
#[derive(Debug)]
pub(crate) struct Section {
    pub system: &'static str,
    styles: Vec<Style>,
    /// The style of every currency `named` does not have; its symbol is its code.
    rest: usize,
    /// A currency with a symbol or a style of its own: the style, and the symbol.
    named: HashMap<Code, (usize, String)>,
}

impl Section {
    /// The style and the symbol `code` is written with.
    pub fn written<'a>(&'a self, code: &'a Code) -> (&'a Style, &'a str) {
        match self.named.get(code) {
            Some((style, symbol)) => (&self.styles[*style], symbol),
            None => (&self.styles[self.rest], std::str::from_utf8(code).expect("a currency code is ASCII letters")),
        }
    }
}

/// A numbering system's ten digits.
#[derive(Debug)]
pub(crate) struct System {
    pub digits: [char; 10],
    /// CLDR's spacing is put beside these digits.
    pub spacing: bool,
    /// CLDR's root has marks of its own for this system.
    pub own_marks: bool,
}

pub(crate) struct Table {
    default_fraction: u8,
    fractions: HashMap<Code, u8>,
    currencies: Vec<Code>,
    pub spacing: String,
    systems: HashMap<&'static str, System>,
    scripts: HashMap<&'static str, &'static str>,
    /// A key to its locale's sections.
    keys: HashMap<&'static str, usize>,
    /// Each locale's sections, its own numbering system first.
    locales: Vec<Vec<Section>>,
}

pub(crate) static TABLE: LazyLock<Table> = LazyLock::new(|| Table::read(SOURCE));

/// The key of the root locale.
pub(crate) const ROOT: &str = "und";

fn unescaped(field: &str) -> String {
    if field == "\\0" {
        return String::new();
    }
    let mut out = String::new();
    let mut rest = field;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('s') {
            out.push(SPACING);
            rest = after;
        } else {
            let hex = rest.strip_prefix("u{").and_then(|hex| hex.split_once('}')).expect("an escape in the table is \\s or \\u{hex}");
            out.push(u32::from_str_radix(hex.0, 16).ok().and_then(char::from_u32).expect("an escaped character in the table is a character"));
            rest = hex.1;
        }
    }
    out.push_str(rest);
    out
}

fn code_of(text: &str) -> Code {
    text.as_bytes().try_into().expect("a currency code in the table is three letters")
}

impl Table {
    fn read(source: &'static str) -> Table {
        let mut table = Table {
            default_fraction: 0,
            fractions: HashMap::new(),
            currencies: Vec::new(),
            spacing: String::new(),
            systems: HashMap::new(),
            scripts: HashMap::new(),
            keys: HashMap::new(),
            locales: Vec::new(),
        };
        // A locale by its own tag, for `= tag`.
        let mut by_tag: HashMap<&str, usize> = HashMap::new();
        for line in source.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
            let fields: Vec<&'static str> = line.split('\t').collect();
            let (kind, name) = fields[0].split_once(' ').unwrap_or((fields[0], ""));
            match kind {
                "fractions" => {
                    table.default_fraction = name.parse().expect("the usual digits after the point");
                    for entry in &fields[1..] {
                        let (code, digits) = entry.split_once('=').expect("a currency and its digits");
                        table.fractions.insert(code_of(code), digits.parse().expect("digits after the point"));
                    }
                }
                "currencies" => table.currencies = fields[1..].iter().map(|code| code_of(code)).collect(),
                "spacing" => table.spacing = unescaped(fields[1]),
                "system" => {
                    let digits: Vec<char> = fields[1].chars().collect();
                    let system = System {
                        digits: digits.try_into().expect("a numbering system in the table has ten digits"),
                        spacing: fields.get(2) != Some(&"no-spacing"),
                        own_marks: fields.get(2) == Some(&"own-marks"),
                    };
                    table.systems.insert(name, system);
                }
                "script" => {
                    table.scripts.insert(name, fields[1]);
                }
                "locale" => {
                    // `= tag`: this locale is written as that one is, and its keys name that one.
                    let shared = fields.last().and_then(|last| last.strip_prefix("= "));
                    let index = match shared {
                        Some(other) => by_tag[other],
                        None => {
                            table.locales.push(Vec::new());
                            table.locales.len() - 1
                        }
                    };
                    by_tag.insert(name, index);
                    for key in fields[1..].iter().filter(|key| !key.starts_with("= ")) {
                        table.keys.insert(*key, index);
                    }
                }
                "digits" => {
                    let sections = table.locales.last_mut().expect("a section follows a locale");
                    sections.push(Section { system: name, styles: Vec::new(), rest: usize::MAX, named: HashMap::new() });
                }
                _ => {
                    let section = table.locales.last_mut().and_then(|sections| sections.last_mut()).expect("a style follows a section");
                    assert!(fields.len() > 7, "a style is seven fields and its currencies: {line}");
                    let mut sizes = fields[2].split(',').map(|size| size.parse::<usize>().expect("a grouping size"));
                    let mut size = || sizes.next().expect("three grouping sizes");
                    let style = section.styles.len();
                    section.styles.push(Style {
                        decimal: unescaped(fields[0]),
                        group: unescaped(fields[1]),
                        primary: size(),
                        secondary: size(),
                        minimum: size(),
                        positive_prefix: unescaped(fields[3]),
                        positive_suffix: unescaped(fields[4]),
                        negative_prefix: unescaped(fields[5]),
                        negative_suffix: unescaped(fields[6]),
                    });
                    for entry in &fields[7..] {
                        if *entry == "*" {
                            section.rest = style;
                        } else {
                            let (code, symbol) = match entry.split_once('=') {
                                Some((code, symbol)) => (code, unescaped(symbol)),
                                None => (*entry, entry.to_string()),
                            };
                            section.named.insert(code_of(code), (style, symbol));
                        }
                    }
                }
            }
        }
        for sections in &table.locales {
            assert!(!sections.is_empty() && sections.iter().all(|section| section.rest != usize::MAX), "every section says how most currencies are written");
        }
        table
    }

    /// Whether CLDR names this currency.
    pub fn has_currency(&self, code: &Code) -> bool {
        self.currencies.binary_search(code).is_ok()
    }

    /// The digits after the point a currency shows.
    pub fn fraction_digits(&self, code: &Code) -> u8 {
        self.fractions.get(code).copied().unwrap_or(self.default_fraction)
    }

    /// The script a language is written in, in a region or in none; `None`
    /// for a language the table has no locale of.
    pub fn script(&self, language: &str, region: Option<&str>) -> Option<&'static str> {
        region.and_then(|region| self.scripts.get(format!("{language}-{region}").as_str())).or_else(|| self.scripts.get(language)).copied()
    }

    /// The locale a key names.
    pub fn locale(&self, key: &str) -> Option<usize> {
        self.keys.get(key).copied()
    }

    pub fn sections(&self, locale: usize) -> &[Section] {
        &self.locales[locale]
    }

    /// A numbering system and its name as the table holds it.
    pub fn system(&self, name: &str) -> Option<(&'static str, &System)> {
        self.systems.get_key_value(name).map(|(name, system)| (*name, system))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table is the one `scripts/currency_table_from_cldr.py` writes for
    /// the release it is pinned to. The zip it reads is 76 MB and is not
    /// fetched by a test: this holds the header, and
    /// `tests/icu4c_reference.rs` holds every value the table produces.
    #[test]
    fn the_table_names_the_release_its_generator_is_pinned_to() {
        let generator = include_str!("../../../scripts/currency_table_from_cldr.py");
        let pinned = |name: &str| {
            let line = generator.lines().find(|line| line.starts_with(name)).unwrap_or_else(|| panic!("the generator sets {name}"));
            line.split('"').nth(1).expect("a pin is a quoted text").to_string()
        };
        let version = pinned("CLDR_VERSION = ");
        let mut header = SOURCE.lines();
        assert_eq!(header.next().unwrap(), format!("# How each locale writes money: Unicode CLDR {version}, from cldr-{version}-json-full.zip"));
        assert_eq!(header.next().unwrap(), format!("# sha256 {}", pinned("CLDR_ZIP_SHA256 = ")));
        assert!(header.next().unwrap().contains("do not edit by hand"));
    }

    #[test]
    fn a_field_is_read_with_what_cannot_be_seen() {
        assert_eq!(unescaped("\\0"), "");
        assert_eq!(unescaped("-\u{a4}\\s"), format!("-\u{a4}{SPACING}"));
        assert_eq!(unescaped("\\u{200f}#\\u{a0}"), "\u{200f}#\u{a0}");
    }

    #[test]
    fn the_table_has_every_part() {
        let table = &*TABLE;
        assert!(table.has_currency(b"USD") && !table.has_currency(b"XYZ"));
        assert_eq!((table.fraction_digits(b"USD"), table.fraction_digits(b"JPY"), table.fraction_digits(b"KWD")), (2, 0, 3));
        assert_eq!(table.script("zh", Some("TW")), Some("Hant"));
        assert_eq!(table.script("zh", Some("SG")), Some("Hans"));
        assert_eq!(table.script("tlh", None), None);
        assert!(table.locale(ROOT).is_some() && table.locale("de-Latn-CH").is_some());
        assert_eq!(table.spacing, "\u{a0}");
        assert!(table.system("latn").unwrap().1.spacing && !table.system("hanidec").unwrap().1.spacing);
    }
}
