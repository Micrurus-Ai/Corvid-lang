//! A `Secret` column sealed at rest (encryption at rest K3): what a
//! sealed value is bound to, sealing a secret for its place, and opening
//! a stored column back into a `Secret`. The one copy every engine uses,
//! so a row sealed by one is opened by the other.
//!
//! Opening answers a [`corvid_crypto::Secret`], never its text: what was
//! opened stays a value that cannot be printed, logged or traced.

use crate::db::DbValue;

/// What a sealed column is bound to: its table, column and row key, so a
/// value copied to another row or column does not open.
pub fn sealed_context(table: &str, column: &str, row_key: &str) -> Vec<u8> {
    format!("{table}/{column}/{row_key}").into_bytes()
}

/// A secret sealed as its column stores it.
pub fn seal_secret(key: &corvid_crypto::DataKey, secret: &corvid_crypto::Secret, context: &[u8]) -> Result<DbValue, String> {
    let text = secret
        .expose_text()
        .ok_or("a decoded key is not stored; store the secret's text it was decoded from")?;
    key.seal(text.as_bytes(), context).map(DbValue::Text).map_err(|e| e.to_string())
}

/// A sealed column opened for its row: `None` for an empty column of an
/// optional field, else the `Secret` it holds.
pub fn open_sealed(key: &corvid_crypto::Keyring, column: DbValue, nullable: bool, context: &[u8]) -> Result<Option<corvid_crypto::Secret>, String> {
    let sealed = match column {
        DbValue::Null if nullable => return Ok(None),
        DbValue::Text(sealed) => sealed,
        other => return Err(format!("the database holds {other:?} where a sealed Secret belongs")),
    };
    let opened = key.open(&sealed, context).map_err(|e| e.to_string())?;
    let text = String::from_utf8(opened.to_vec()).map_err(|_| "the sealed value is not text".to_string())?;
    Ok(Some(corvid_crypto::Secret::from_text(text)))
}

#[cfg(test)]
mod tests {
    use super::{open_sealed, seal_secret, sealed_context};
    use crate::db::DbValue;
    use std::sync::Arc;

    /// A fixed test key: 32 bytes of 0x07. Not a key anything uses.
    const TEST_KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

    fn keyring() -> corvid_crypto::Keyring {
        corvid_crypto::Keyring::new(Arc::new(corvid_crypto::DataKey::from_base64(TEST_KEY).unwrap()), None)
    }

    /// Sealed with the key above and the bytes the interpreter bound
    /// before the move, `format!("{}/{column}/{row_key}", table.name)`,
    /// written out: `Customer/stripe_key/1`.
    const SEALED_BEFORE_THE_MOVE: &str =
        "corvid:v1:c5976c25d1556249:km7uzwKBG7HYK8Fxr4dQp8QxmKV8EFGCEnPFGQE_4jpsBSzTo8kdGiETMH-XTAFUoXwTN7epzLI3KDH16hf1";

    #[test]
    fn the_bound_bytes_are_the_ones_rows_were_sealed_with() {
        assert_eq!(sealed_context("Customer", "stripe_key", "1"), b"Customer/stripe_key/1".to_vec());
    }

    #[test]
    fn a_value_sealed_before_the_move_still_opens() {
        let opened = open_sealed(&keyring(), DbValue::Text(SEALED_BEFORE_THE_MOVE.into()), false, &sealed_context("Customer", "stripe_key", "1"))
            .unwrap()
            .expect("a stored value");
        assert_eq!(opened.expose_text(), Some("sk_live_corvid_ada_51Hx"));
    }

    #[test]
    fn a_value_moved_to_another_row_or_column_does_not_open() {
        for context in [sealed_context("Customer", "stripe_key", "2"), sealed_context("Customer", "backup_key", "1")] {
            assert!(open_sealed(&keyring(), DbValue::Text(SEALED_BEFORE_THE_MOVE.into()), false, &context).is_err());
        }
    }

    #[test]
    fn a_sealed_secret_opens_for_its_place_and_an_empty_optional_column_is_none() {
        let context = sealed_context("Account", "token", "ada");
        let sealed = seal_secret(keyring().current(), &corvid_crypto::Secret::from_text("t0ken".to_string()), &context).unwrap();
        let opened = open_sealed(&keyring(), sealed, false, &context).unwrap().unwrap();
        assert_eq!(opened.expose_text(), Some("t0ken"));
        assert!(open_sealed(&keyring(), DbValue::Null, true, &context).unwrap().is_none());
        assert!(open_sealed(&keyring(), DbValue::Null, false, &context).unwrap_err().contains("where a sealed Secret belongs"));
    }
}
