//! `corvid keys new` prints one fresh data key, and only the key, on
//! stdout, so it can be piped into a secret store.

use std::process::Command;

fn new_key() -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["keys", "new"]).output().expect("run corvid keys new");
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn keys_new_prints_a_fresh_data_key_and_nothing_else() {
    let (first, second) = (new_key(), new_key());
    let key = first.trim_end();
    assert_eq!(first, format!("{key}\n"), "one line on stdout");
    corvid_crypto::DataKey::from_base64(key).expect("a 32-byte data key in base64");
    assert_ne!(first, second, "each key is new");
}
