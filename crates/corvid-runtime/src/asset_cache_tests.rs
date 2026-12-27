//! The fixed-file cache rule (`asset_cache`), held apart from it so its
//! text stays the standard library's alone.

use crate::asset_cache::{answer, AssetAnswer};
use crate::asset_tag::digest;

#[test]
fn a_file_is_answered_with_its_tag_and_kept_only_while_checked() {
    let tag = digest(b"logo");
    let fresh = answer(&tag, false, None, &[]);
    assert_eq!(fresh, AssetAnswer { status: 200, etag: Some(format!("\"{tag}\"")), cache_control: "no-cache", sends_body: true });
}

#[test]
fn a_copy_the_browser_holds_is_answered_not_modified() {
    let tag = digest(b"logo");
    let quoted = format!("\"{tag}\"");
    for held in [quoted.clone(), format!("W/{quoted}"), format!("\"other\", {quoted}"), "*".to_string()] {
        let answered = answer(&tag, false, None, &[held.as_str()]);
        assert_eq!((answered.status, answered.sends_body), (304, false), "{held}");
        assert_eq!(answered.etag.as_deref(), Some(quoted.as_str()), "{held}");
    }
    assert_eq!(answer(&tag, false, None, &["\"other\""]).status, 200);
}

#[test]
fn a_versioned_script_is_kept_a_year_at_its_own_version_and_not_found_at_another() {
    let tag = digest(b"script");
    let own = format!("v={tag}");
    assert_eq!(answer(&tag, true, Some(&own), &[]).cache_control, "public, max-age=31536000, immutable");
    let other = answer(&tag, true, Some("v=old"), &[]);
    assert_eq!(other, AssetAnswer { status: 404, etag: None, cache_control: "no-store", sends_body: false });
    // With no version asked, it is checked each time like any file.
    assert_eq!(answer(&tag, true, None, &[]).cache_control, "no-cache");
    // An unversioned file ignores a version in the query.
    assert_eq!(answer(&tag, false, Some("v=old"), &[]).status, 200);
}

#[test]
fn the_rule_is_the_standard_librarys_alone() {
    assert!(crate::ASSET_CACHE_SOURCE.contains("pub fn answer("));
    assert!(!crate::ASSET_CACHE_SOURCE.contains("crate::"), "the module names nothing else in the crate");
    assert!(!crate::ASSET_CACHE_SOURCE.contains("use "), "the module uses only names it defines and the standard library's prelude");
}
