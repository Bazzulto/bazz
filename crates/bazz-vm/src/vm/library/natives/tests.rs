//! The binding is complete: every member the declaration files declare
//! has a Rust function, and every function is bound to a declared member.

use super::table;

#[test]
fn every_declared_member_has_an_implementation_and_every_implementation_is_declared() {
    let declared = bazz_check::library::member_keys();
    let mut missing: Vec<&String> = declared
        .iter()
        .filter(|key| !table().contains_key(*key))
        .collect();
    let mut undeclared: Vec<&String> = table()
        .keys()
        .filter(|key| !declared.contains(key))
        .collect();
    missing.sort();
    undeclared.sort();
    assert!(
        missing.is_empty(),
        "declared in library/ but not implemented in bazz-vm: {missing:?}"
    );
    assert!(
        undeclared.is_empty(),
        "implemented in bazz-vm but declared nowhere in library/: {undeclared:?}"
    );
}
