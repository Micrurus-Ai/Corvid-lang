//! Serde for a `Decimal` held as its exact text, such as a bound a rule
//! was written with (`between(0.01, 100000.00)`).
//!
//! Always written as decimal text, so the scale is kept: `100000.00`
//! reads back as `100000.00`, where [`crate::json_number`] would write
//! the number `100000.0`. Use it with
//! `#[serde(with = "corvid_decimal::json_text")]`.

use crate::value::Decimal;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serializer};

pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.canonical_text())
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
    let text = String::deserialize(deserializer)?;
    Decimal::parse(&text).map_err(de::Error::custom)
}

#[cfg(test)]
mod tests {
    use crate::Decimal;

    #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
    struct Bound {
        #[serde(with = "crate::json_text")]
        at: Decimal,
    }

    #[test]
    fn a_bound_keeps_its_scale_through_json() {
        let bound = Bound { at: Decimal::parse("100000.00").unwrap() };
        let json = serde_json::to_string(&bound).unwrap();
        assert_eq!(json, r#"{"at":"100000.00"}"#);
        let back: Bound = serde_json::from_str(&json).unwrap();
        assert_eq!(back.at.to_string(), "100000.00");
        assert!(serde_json::from_str::<Bound>(r#"{"at":"1e3"}"#).is_err());
        assert!(serde_json::from_str::<Bound>(r#"{"at":100000.0}"#).is_err());
    }
}
