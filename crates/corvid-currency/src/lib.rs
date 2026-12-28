//! Currency formatting for Corvid's `Decimal`, with Unicode CLDR data.
//!
//! Every rule lives here once: the checker validates `Currency` and
//! `Locale` literals with [`Currency::parse`] and [`Locale::parse`], and
//! the interpreter and the native runtime format with [`format`], so
//! the tiers cannot disagree on a digit or a symbol.
//!
//! The data is Corvid's own table, written from a pinned CLDR release by
//! `scripts/currency_table_from_cldr.py` and read by `table`. Every value
//! it produces, for every currency in every locale, is held to what ICU4C
//! prints on the same CLDR release by `tests/icu4c_reference.rs`.
//!
//! Formatting never rounds. An amount with more fractional digits than
//! the currency's minor unit is an error that asks the program to
//! round first with a declared mode, because a formatter that rounded
//! would be a second, hidden rounding policy on an invoice.

mod currency;
mod error;
mod format;
mod locale;
mod table;

pub use currency::Currency;
pub use error::CurrencyError;
pub use format::format;
pub use locale::Locale;
