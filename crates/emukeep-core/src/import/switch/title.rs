//! What a Switch file's name says: its title id and its version.

use crate::adapters::SwitchTitleId;

/// The first title id in `name`, bracketed or not: what launch reads from the same name.
pub fn title_id_in(name: &str) -> Option<SwitchTitleId> {
    SwitchTitleId::all_in(name).next()
}

/// The number in the first `[vNNN]` of `name`.
pub fn version_in(name: &str) -> Option<u64> {
    brackets(name).find_map(|inside| {
        let digits = inside.strip_prefix('v')?;
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    })
}

/// What is inside each `[...]` of `name`.
fn brackets(name: &str) -> impl Iterator<Item = &str> {
    name.split('[')
        .skip(1)
        .filter_map(|rest| rest.split_once(']').map(|(inside, _)| inside))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_id_is_the_first_in_the_name_in_brackets_or_not() {
        let id = |name| title_id_in(name).map(|id| id.as_str().to_owned());

        assert_eq!(
            id("Game [0100aaaa00000800][v131072].nsp").as_deref(),
            Some("0100AAAA00000800")
        );
        assert_eq!(
            id("Game 0100AAAA00000800 v131072.xci").as_deref(),
            Some("0100AAAA00000800")
        );
        assert_eq!(
            id("[Scene] Game [0100AAAA00000000].xci").as_deref(),
            Some("0100AAAA00000000")
        );
        assert_eq!(id("Game [v65536].nsp"), None);
        assert_eq!(id("Game [0100AAAA0000000].nsp"), None);
    }

    #[test]
    fn the_version_is_the_number_after_v_in_a_bracket() {
        assert_eq!(
            version_in("Game [0100AAAA00000800][v131072].nsp"),
            Some(131_072)
        );
        assert_eq!(version_in("Game [v0].nsp"), Some(0));
        assert_eq!(version_in("Game [0100AAAA00000800].nsp"), None);
        assert_eq!(version_in("Game [v].nsp"), None);
        assert_eq!(version_in("Game [v1.2].nsp"), None);
        assert_eq!(version_in("Game v65536.nsp"), None, "not in brackets");
    }
}
