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
