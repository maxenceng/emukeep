//! What RPCS3 boots as it is, with a build on both sides of each boundary.

use super::*;
use crate::adapters::version::{Ability, Version};

fn version(text: &str) -> Version {
    rpcs3().unwrap().version(text).expect("an RPCS3 version")
}

#[test]
fn rpcs3_boots_decrypted_isos_from_build_18648_and_not_before() {
    let boots = |at: &str| rpcs3().unwrap().has(Ability::BootsIso, Some(&version(at)));

    assert!(!boots("0.0.39-18647"));
    assert!(boots("0.0.39-18648"));
    assert!(boots("0.0.42-19759-ffc50905"));
}

#[test]
fn rpcs3_boots_encrypted_isos_from_build_19185_and_not_before() {
    let boots = |at: &str| {
        rpcs3()
            .unwrap()
            .has(Ability::BootsEncryptedIso, Some(&version(at)))
    };

    assert!(!boots("0.0.40-19184"));
    assert!(boots("0.0.40-19185"));
    assert!(boots("0.0.42-19759-ffc50905"));
}

#[test]
fn an_rpcs3_whose_version_cannot_be_read_boots_neither() {
    assert!(!rpcs3().unwrap().has(Ability::BootsIso, None));
    assert!(!rpcs3().unwrap().has(Ability::BootsEncryptedIso, None));
}

#[test]
fn rpcs3_builds_are_numbered_builds() {
    assert_eq!(rpcs3().unwrap().scheme(), VersionScheme::NumberedBuild);
}
