//! `corvid keys new`: a fresh data key for encryption at rest, from the
//! operating system's random source, in the form `encryption: key(...)`
//! reads. Rotating means setting it as the new current key and naming the
//! old one `previous:` until every row is sealed again.

use anyhow::Result;

pub(crate) fn cmd_keys_new() -> Result<u8> {
    let key = corvid_crypto::DataKey::generate_base64().map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("{key}");
    eprintln!("store this in the secret your `encryption: key(secret(\"NAME\"))` names; to rotate, name the old one `previous: secret(\"OLD\")` until every row is sealed again under the new key; `corvid migrate rekey`, which does that, is encryption at rest K4b on the roadmap");
    Ok(0)
}
