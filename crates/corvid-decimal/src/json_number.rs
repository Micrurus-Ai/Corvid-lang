//! Serde for a `Decimal` held where readers expect a JSON number, such as
//! a declared cost in the AST and the ABI descriptor (`cost: $0.15`).
//!
//! Written as a number when that number reads back as exactly the same
//! amount, which every written price and budget does, so existing readers
//! see what they always saw. Any other amount is written as its decimal
//! text, so nothing is rounded on the way out. Both forms are read back.
//! Use it with `#[serde(with = "corvid_decimal::json_number")]`.

use crate::value::Decimal;
use serde::de::{self, Deserializer, Visitor};
use serde::Serializer;
use std::fmt;

pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    let number = value.to_float();
    match Decimal::from_float(number) {
        Ok(back) if back == *value => serializer.serialize_f64(number),
        _ => serializer.serialize_str(&value.to_string()),
    }
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
    deserializer.deserialize_any(AmountVisitor)
}

struct AmountVisitor;

impl<'de> Visitor<'de> for AmountVisitor {
    type Value = Decimal;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("an amount, as a number or decimal text")
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Decimal, E> {
        Decimal::from_float(value).map_err(E::custom)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Decimal, E> {
        Ok(Decimal::from_int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Decimal, E> {
        i64::try_from(value).map(Decimal::from_int).map_err(E::custom)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Decimal, E> {
        Decimal::parse(value).map_err(E::custom)
    }
}

/// One amount, with the rules above, for use inside an `Option` or a pair.
#[derive(Clone, Copy)]
struct Amount(Decimal);

impl serde::Serialize for Amount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize(&self.0, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize(deserializer).map(Amount)
    }
}

/// An optional amount: `null`, or an amount written as above. Use it with
/// `#[serde(default, with = "corvid_decimal::json_number::option")]`.
pub mod option {
    use super::{Amount, Decimal};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error> {
        value.map(Amount).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Decimal>, D::Error> {
        Ok(Option::<Amount>::deserialize(deserializer)?.map(|amount| amount.0))
    }
}

/// An optional pair of amounts, `[input, output]`, as a batch price is
/// written. Use it with
/// `#[serde(default, with = "corvid_decimal::json_number::option_pair")]`.
pub mod option_pair {
    use super::{Amount, Decimal};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<(Decimal, Decimal)>, serializer: S) -> Result<S::Ok, S::Error> {
        value.map(|(a, b)| (Amount(a), Amount(b))).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<(Decimal, Decimal)>, D::Error> {
        Ok(Option::<(Amount, Amount)>::deserialize(deserializer)?.map(|(a, b)| (a.0, b.0)))
    }
}

/// A recorded spend, such as lineage's `cost_usd`: written as above, and
/// read from a number, as recordings before exact money wrote it, or from
/// decimal text. A negative spend is a corrupt recording and is refused by
/// name, never read as $0. (JSON has no non-finite numbers, so a reader
/// never sees one.) Use it with
/// `#[serde(with = "corvid_decimal::json_number::spend")]`.
pub mod spend {
    use super::Decimal;
    use serde::{de, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
        super::serialize(value, serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
        let amount = super::deserialize(deserializer)?;
        if amount.is_negative() {
            return Err(de::Error::custom(format!("a spend of {amount} is negative: the recording is corrupt")));
        }
        Ok(amount)
    }
}

#[cfg(test)]
mod tests {
    use crate::Decimal;

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Priced {
        #[serde(with = "crate::json_number")]
        cost: Decimal,
    }

    fn priced(text: &str) -> Priced {
        Priced { cost: Decimal::parse(text).unwrap() }
    }

    #[test]
    fn a_written_amount_is_a_number_and_reads_back_exactly() {
        let json = serde_json::to_string(&priced("0.15")).unwrap();
        assert_eq!(json, r#"{"cost":0.15}"#);
        assert_eq!(serde_json::from_str::<Priced>(&json).unwrap(), priced("0.15"));
        assert_eq!(serde_json::from_str::<Priced>(r#"{"cost":2}"#).unwrap(), priced("2"));
    }

    #[test]
    fn an_amount_no_number_holds_is_text_never_rounded() {
        let long = "0.1234567890123456789012345678";
        let json = serde_json::to_string(&priced(long)).unwrap();
        assert_eq!(json, format!(r#"{{"cost":"{long}"}}"#));
        assert_eq!(serde_json::from_str::<Priced>(&json).unwrap(), priced(long));
    }

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Optional {
        #[serde(default, with = "crate::json_number::option")]
        read: Option<Decimal>,
        #[serde(default, with = "crate::json_number::option_pair")]
        batch: Option<(Decimal, Decimal)>,
    }

    #[test]
    fn optional_amounts_and_pairs_keep_the_same_rules() {
        let some = Optional { read: Some(Decimal::parse("0.075").unwrap()), batch: Some((Decimal::parse("0.5").unwrap(), Decimal::parse("0.1234567890123456789012345678").unwrap())) };
        let json = serde_json::to_string(&some).unwrap();
        assert_eq!(json, r#"{"read":0.075,"batch":[0.5,"0.1234567890123456789012345678"]}"#);
        assert_eq!(serde_json::from_str::<Optional>(&json).unwrap(), some);
        assert_eq!(serde_json::from_str::<Optional>("{}").unwrap(), Optional { read: None, batch: None });
        assert_eq!(serde_json::from_str::<Optional>(r#"{"read":null,"batch":null}"#).unwrap(), Optional { read: None, batch: None });
    }

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Recorded {
        #[serde(with = "crate::json_number::spend")]
        cost_usd: Decimal,
    }

    /// An old recording's number reads as the amount it was written from,
    /// the shortest decimal that reads back as it: 0.1 is exactly 0.1.
    #[test]
    fn a_recorded_spend_reads_an_old_number_exactly_and_refuses_a_negative_one() {
        let old: Recorded = serde_json::from_str(r#"{"cost_usd":0.1}"#).unwrap();
        assert_eq!(old.cost_usd, Decimal::parse("0.1").unwrap());
        assert_eq!(old.cost_usd.to_string(), "0.1");
        let text: Recorded = serde_json::from_str(r#"{"cost_usd":"0.3000000000000000001"}"#).unwrap();
        assert_eq!(text.cost_usd, Decimal::parse("0.3000000000000000001").unwrap());
        let error = serde_json::from_str::<Recorded>(r#"{"cost_usd":-0.5}"#).unwrap_err().to_string();
        assert!(error.contains("negative"), "{error}");
        assert!(serde_json::from_str::<Recorded>(r#"{"cost_usd":"-1"}"#).is_err());
    }
}
