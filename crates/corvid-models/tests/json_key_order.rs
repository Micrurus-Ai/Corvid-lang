//! Corvid writes JSON with sorted keys in every build. A dependency that
//! turns on serde_json's `preserve_order` changes `serde_json::Map` for
//! every crate in the build, so this is built with the local-model
//! backends, whose llguidance asked for it until it was vendored without
//! it (vendor/llguidance/CORVID.md).
#![cfg(feature = "gguf")]

#[test]
fn serde_json_has_no_preserve_order() {
    let mut object = serde_json::Map::new();
    object.insert("zeta".to_string(), 1.into());
    object.insert("alpha".to_string(), 2.into());
    assert_eq!(
        serde_json::Value::Object(object).to_string(),
        r#"{"alpha":2,"zeta":1}"#,
        "a crate in the build turned on serde_json's preserve_order; see vendor/llguidance/CORVID.md"
    );
}
