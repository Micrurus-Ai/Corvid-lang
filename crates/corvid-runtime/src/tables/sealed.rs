//! A `Secret` column sealed at rest (encryption at rest K3): what a
//! sealed value is bound to, sealing a secret for its place, and opening
//! a stored column back into a `Secret`. The one copy every engine uses,
//! so a row sealed by one is opened by the other.
//!
//! Opening answers a [`corvid_crypto::Secret`], never its text: what was
//! opened stays a value that cannot be printed, logged or traced.

use super::{ColumnKind, DeclaredTable};
use crate::db::DbValue;
use serde_json::Value as J;

/// Why a key made by `decode_base64_after` is not stored: it has no text.
pub(crate) const DECODED_KEY_NOT_STORED: &str = "a decoded key is not stored; store the secret's text it was decoded from";

/// How a built program writes, for its runtime alone, a `Secret` with no
/// text in a row it stores: an object, which no secret's text can be, so
/// [`Sealing::seal`] refuses it with [`DECODED_KEY_NOT_STORED`].
pub(crate) const DECODED_KEY_MARKER: &str = "corvid_decoded_key";

/// What a sealed column is bound to: its table, column and row key, so a
/// value copied to another row or column does not open.
pub fn sealed_context(table: &str, column: &str, row_key: &str) -> Vec<u8> {
    format!("{table}/{column}/{row_key}").into_bytes()
}

/// A secret sealed as its column stores it.
pub fn seal_secret(key: &corvid_crypto::DataKey, secret: &corvid_crypto::Secret, context: &[u8]) -> Result<DbValue, String> {
    let text = secret.expose_text().ok_or(DECODED_KEY_NOT_STORED)?;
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

/// The keyring a table's sealed columns are sealed and opened with, for a
/// built program's rows, which cross as JSON inside the runtime. A sealed
/// column's JSON is its secret's text, and is never written out.
pub(crate) struct Sealing {
    keyring: corvid_crypto::Keyring,
}

impl Sealing {
    /// The keyring of `table`'s database, or `None` when the table has no
    /// sealed column; the interpreter's words when its key is missing.
    pub(crate) fn for_table(runtime: &crate::Runtime, table: &DeclaredTable) -> Result<Option<Self>, String> {
        if !table.kinds.iter().any(|kind| matches!(kind, ColumnKind::Sealed)) {
            return Ok(None);
        }
        let Some(secret) = &table.database.encryption_key_secret else {
            return Err(format!("table `{}` has `Secret` columns, but its database declares no data key", table.name));
        };
        let keyring = runtime.data_keyring(&table.database.name, secret, table.database.encryption_previous_secret.as_deref())?;
        Ok(Some(Self { keyring }))
    }

    /// One sealed column of a row, from the secret's text in its JSON.
    pub(crate) fn seal(&self, table: &str, column: &str, row_key: &str, nullable: bool, json: &J) -> Result<DbValue, String> {
        let context = sealed_context(table, column, row_key);
        match json {
            J::Null if nullable => Ok(DbValue::Null),
            J::String(text) => seal_secret(self.keyring.current(), &corvid_crypto::Secret::from_text(text.clone()), &context),
            J::Object(marker) if marker.contains_key(DECODED_KEY_MARKER) => Err(DECODED_KEY_NOT_STORED.to_string()),
            other => Err(format!("{other} where the column holds a Secret")),
        }
    }

    /// One sealed column of a stored row, opened into the JSON a built
    /// program reads back as a `Secret`.
    pub(crate) fn open(&self, table: &str, column: &str, row_key: &str, nullable: bool, stored: DbValue) -> Result<J, String> {
        Ok(match open_sealed(&self.keyring, stored, nullable, &sealed_context(table, column, row_key))? {
            None => J::Null,
            Some(secret) => J::String(secret.expose_text().ok_or("a sealed value opened with no text")?.to_string()),
        })
    }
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
