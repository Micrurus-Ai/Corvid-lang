//! The types an undefined type name is pointed to exist. The table of
//! names people bring from other languages
//! (`corvid_resolve::expected_types`) lives where the error is made, and
//! the types Corvid has are known here, so this is where the two are held
//! together: an entry that names a type Corvid does not have, or a name
//! that has since become a type of Corvid's own, fails.

use crate::types::Type;
use corvid_resolve::expected_types::EXPECTED_TYPES;

#[test]
fn every_type_an_entry_points_to_is_one_corvid_has() {
    for (names, say) in EXPECTED_TYPES {
        // Each single word in backticks is a type; longer code is an example.
        let pointed_to: Vec<&str> =
            say.split('`').skip(1).step_by(2).filter(|code| code.chars().all(|c| c.is_ascii_alphanumeric())).collect();
        assert!(!pointed_to.is_empty(), "{names:?} points to no type: {say}");
        for name in pointed_to {
            assert!(Type::compiler_known(name).is_some(), "{names:?} points to `{name}`, which is not a type");
        }
    }
}

#[test]
fn no_name_in_the_table_is_a_type_corvid_has() {
    for name in EXPECTED_TYPES.iter().flat_map(|(names, _)| names.iter()) {
        assert!(Type::compiler_known(name).is_none(), "`{name}` is a type now; take it out of the table");
    }
}
