//! The secrets this process knows it holds.
//!
//! A value is a secret because of what it is, not because of what its
//! environment variable is called. The runtime knows a value is a secret
//! when it reads it as one: a program's `secret("PAYMENTS_CREDENTIAL")`,
//! a connector's or a collector's declared `auth`, a column's key, a
//! model provider's key, a sign-in provider's client secret, and the
//! password inside an address it is told to connect to (a table's
//! database, a model server, a collector). Each is noted here at the
//! moment it is read, and every [`crate::redact::RedactionSet`] built
//! from the process ([`crate::redact::RedactionSet::from_env`]) replaces
//! it from then on, wherever it appears in text the runtime writes.
//!
//! The set only grows, and lives as long as the process: a secret read
//! once may appear in an error long after.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static KNOWN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// How many times the set has grown. A redaction set compares it with
/// the count it last built from, so it rebuilds only when a secret was
/// noted since.
static GROWN: AtomicU64 = AtomicU64::new(0);

/// Note `value` as a secret this process holds. A value shorter than
/// [`corvid_text::secret_names::MIN_SECRET_LEN`] characters is skipped, as a
/// redaction set skips it.
pub fn note(value: &str) {
    if value.chars().count() < corvid_text::secret_names::MIN_SECRET_LEN {
        return;
    }
    let mut known = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if known.insert(value.to_string()) {
        GROWN.fetch_add(1, Ordering::Release);
    }
}

/// Note the credentials inside `address`, a value the runtime is about to
/// connect to: its password, and the value of each query parameter whose
/// name says it holds a secret ([`corvid_text::secret_names::name_looks_secret`]).
pub fn note_address(address: &str) {
    for credential in corvid_text::address_credentials::address_credentials(address, &corvid_text::secret_names::name_looks_secret) {
        note(&credential);
    }
}

/// How many times the set has grown.
pub(crate) fn grown() -> u64 {
    GROWN.load(Ordering::Acquire)
}

/// Every secret noted so far.
pub(crate) fn all() -> Vec<String> {
    KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_noted_secret_is_kept_once_and_a_short_one_is_not() {
        let before = grown();
        note("fake-noted-secret-kept-once");
        note("fake-noted-secret-kept-once");
        note("abc");
        assert!(grown() > before);
        let all = all();
        assert_eq!(all.iter().filter(|value| value.as_str() == "fake-noted-secret-kept-once").count(), 1);
        assert!(!all.iter().any(|value| value == "abc"));
    }

    #[test]
    fn the_credentials_of_an_address_are_noted_and_its_host_is_not() {
        note_address("postgres://app:fake-password-in-a-noted-address@db.example/orders?api_key=fake-key-in-a-noted-address&page=20000000");
        note_address("host=db.example user=app password=fake-password-among-settings dbname=orders");
        let all = all();
        assert!(all.iter().any(|value| value == "fake-password-among-settings"));
        assert!(all.iter().any(|value| value == "fake-password-in-a-noted-address"));
        assert!(all.iter().any(|value| value == "fake-key-in-a-noted-address"));
        assert!(!all.iter().any(|value| value == "db.example" || value == "20000000"));
    }
}
