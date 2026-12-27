//! The decimal and grouping marks a locale keeps for money alone.
//!
//! CLDR lets a locale write money with marks other than the ones it writes
//! plain numbers with: `<currencyDecimal>` and `<currencyGroup>` beside
//! `<decimal>` and `<group>`. Swiss French writes `1'234,5` and
//! `1'234.50 CHF`; Austrian German writes `1 234,5` and `€ 1.234,50`.
//!
//! `icu_experimental` 0.7.0 does not read those two elements. It reads only
//! the marks CLDR gives one currency in one locale (the `$` of the
//! Portuguese escudo), so it writes Swiss French money with a comma. The fix
//! is merged upstream and not yet released:
//! <https://github.com/unicode-org/icu4x/pull/8773>, for
//! <https://github.com/unicode-org/icu4x/issues/8300>.
//!
//! Until a release carries it, [`CompiledDataWithMoneySeparators`] is the
//! compiled CLDR data with that one gap filled, and it is the only place
//! the gap is filled. When `icu_experimental` is upgraded, the test
//! `the_formatter_alone_still_misses_money_separators` fails, and this file
//! and its table go.

use icu_decimal::provider::{DecimalDigitsV1, DecimalSymbolStrsBuilder, DecimalSymbols, DecimalSymbolsV1};
use icu_experimental::dimension::provider::currency::essentials::CurrencyEssentialsV1;
use icu_experimental::dimension::provider::currency::fractions::CurrencyFractionsV1;
use icu_experimental::dimension::provider::currency::no_currency::CurrencyPatternsNoCurrencyV1;
use icu_experimental::dimension::provider::currency::symbols::{CurrencyDecimalSymbolsV1, CurrencySymbolsV1};
use icu_provider::prelude::*;
use zerovec::VarZeroCow;

/// One locale's marks for money, where they differ from its marks for
/// plain numbers. `None` keeps the plain mark.
struct MoneySeparators {
    language: &'static str,
    region: &'static str,
    decimal: Option<&'static str>,
    group: Option<&'static str>,
}

/// Every `<currencyDecimal>` and `<currencyGroup>` in CLDR 49.0, the release
/// `icu_experimental` 0.7.0 carries: `common/main/fr_CH.xml` and
/// `common/main/de_AT.xml`, both under `<symbols numberSystem="latn">`.
/// `tests/node_reference.rs` holds what these produce to another CLDR
/// implementation, for every locale.
const MONEY_SEPARATORS: &[MoneySeparators] = &[
    MoneySeparators { language: "fr", region: "CH", decimal: Some("."), group: None },
    MoneySeparators { language: "de", region: "AT", decimal: None, group: Some(".") },
];

/// The numbering system every entry of [`MONEY_SEPARATORS`] is declared for.
const LATIN_DIGITS: &str = "latn";

/// ICU4X's compiled CLDR data, answering for a locale's money separators
/// as the unreleased upstream fix does.
pub(crate) struct CompiledDataWithMoneySeparators;

impl DataProvider<CurrencyDecimalSymbolsV1> for CompiledDataWithMoneySeparators {
    /// The formatter asks here first for the marks to write an amount with,
    /// and uses the locale's plain marks when the answer is "not found".
    /// CLDR's order is: the currency's own marks in this locale, then the
    /// locale's marks for money, then its plain marks.
    fn load(&self, req: DataRequest) -> Result<DataResponse<CurrencyDecimalSymbolsV1>, DataError> {
        let own_to_the_currency =
            DataProvider::<CurrencyDecimalSymbolsV1>::load(&icu_experimental::provider::Baked, req).allow_identifier_not_found()?;
        if let Some(found) = own_to_the_currency {
            return Ok(found);
        }
        let not_found = || DataErrorKind::IdentifierNotFound.with_req(CurrencyDecimalSymbolsV1::INFO, req);

        let locale = req.id.locale;
        let for_money = MONEY_SEPARATORS
            .iter()
            .find(|entry| {
                locale.language.as_str() == entry.language
                    && locale.region.is_some_and(|region| region.as_str() == entry.region)
                    && locale.script.is_none_or(|script| script.as_str() == "Latn")
                    && locale.variant.is_none()
            })
            .ok_or_else(not_found)?;

        // The request names the numbering system and the currency
        // (`latn/CHF`), or the currency alone for the locale's own digits.
        let numbering_system = req.id.marker_attributes.as_str().split_once('/').map(|(system, _)| system);
        let plain: DataResponse<DecimalSymbolsV1> = icu_decimal::provider::Baked.load(DataRequest {
            id: DataIdentifierBorrowed::for_marker_attributes_and_locale(
                DataMarkerAttributes::try_from_str(numbering_system.unwrap_or("")).map_err(|_| not_found())?,
                locale,
            ),
            metadata: req.metadata,
        })?;
        let plain = plain.payload.get();
        if plain.numsys() != LATIN_DIGITS {
            return Err(not_found());
        }

        let strings = DecimalSymbolStrsBuilder {
            minus_sign_prefix: VarZeroCow::new_borrowed(plain.minus_sign_prefix()),
            minus_sign_suffix: VarZeroCow::new_borrowed(plain.minus_sign_suffix()),
            plus_sign_prefix: VarZeroCow::new_borrowed(plain.plus_sign_prefix()),
            plus_sign_suffix: VarZeroCow::new_borrowed(plain.plus_sign_suffix()),
            decimal_separator: VarZeroCow::new_borrowed(for_money.decimal.unwrap_or(plain.decimal_separator())),
            grouping_separator: VarZeroCow::new_borrowed(for_money.group.unwrap_or(plain.grouping_separator())),
            numsys: VarZeroCow::new_borrowed(plain.numsys()),
        }
        .build();
        Ok(DataResponse {
            metadata: Default::default(),
            payload: DataPayload::from_owned(DecimalSymbols { strings, grouping_sizes: plain.grouping_sizes }),
        })
    }
}

/// Everything else the formatter reads is the compiled data, unchanged.
macro_rules! unchanged_from {
    ($compiled:expr, $($marker:ty),+) => {$(
        impl DataProvider<$marker> for CompiledDataWithMoneySeparators {
            fn load(&self, req: DataRequest) -> Result<DataResponse<$marker>, DataError> {
                DataProvider::<$marker>::load(&$compiled, req)
            }
        }
    )+};
}

unchanged_from!(
    icu_experimental::provider::Baked,
    CurrencyEssentialsV1,
    CurrencySymbolsV1,
    CurrencyPatternsNoCurrencyV1,
    CurrencyFractionsV1
);
unchanged_from!(icu_decimal::provider::Baked, DecimalSymbolsV1, DecimalDigitsV1);

#[cfg(test)]
mod tests {
    use icu_experimental::dimension::currency::formatter::CurrencyFormatter;
    use icu_experimental::dimension::currency::CurrencyType;

    /// The reason this file exists. When this fails, the pinned
    /// `icu_experimental` reads `<currencyDecimal>` itself: delete this
    /// file, format with `CurrencyFormatter::try_new_symbol` again, and
    /// keep `tests/node_reference.rs` passing.
    #[test]
    fn the_formatter_alone_still_misses_money_separators() {
        let alone = |tag: &str, code: &str| {
            let locale: icu_locale_core::Locale = tag.parse().unwrap();
            let currency = CurrencyType::try_from_str(code).unwrap();
            let formatter = CurrencyFormatter::try_new_symbol(locale.into(), currency, Default::default()).unwrap();
            let text = formatter.format_fixed_decimal(&"1234.50".parse().unwrap()).to_string();
            text
        };
        assert_eq!(alone("fr-CH", "CHF"), "1'234,50\u{a0}CHF", "CLDR's mark for Swiss French money is a point");
        assert_eq!(alone("de-AT", "EUR"), "€\u{a0}1\u{a0}234,50", "CLDR's grouping mark for Austrian money is a point");
    }
}
