//! A PlayStation 3 or PlayStation 4 game's serial: four capital letters and five digits
//! (`BLES00001`, `CUSA00207`), which is the id RPCS3 and shadPS4 both name a game by.

/// A game's serial.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Serial(String);

impl Serial {
    /// `text` when it is four capital ASCII letters and five ASCII digits, nothing around them.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 9
            && bytes[..4].iter().all(u8::is_ascii_uppercase)
            && bytes[4..].iter().all(u8::is_ascii_digit);
        shaped.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Serial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why `id` is not a serial of `target`'s games, when it is not; the reason names `id` and the
/// form expected, with `example` as one that fits.
pub(super) fn problem(id: &str, target: &str, example: &str) -> Option<String> {
    if Serial::parse(id).is_some() {
        return None;
    }
    let form = format!(
        "{target} names a game by its serial, four capital letters and five digits, such as {example}"
    );
    let why = if id.is_empty() {
        "is empty".to_owned()
    } else if Serial::parse(&id.to_ascii_uppercase()).is_some() {
        "has lower-case letters".to_owned()
    } else {
        "is not a serial".to_owned()
    };
    Some(format!("`{id}` {why}: {form}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_capital_letters_and_five_digits_are_a_serial() {
        for id in ["BLES00001", "CUSA00207", "NPUA80706", "BCUS98281"] {
            assert_eq!(
                Serial::parse(id).map(|s| s.as_str().to_owned()),
                Some(id.to_owned())
            );
            assert_eq!(problem(id, "RPCS3", "BLES00001"), None, "{id}");
        }
    }

    #[test]
    fn a_different_count_of_letters_or_digits_is_no_serial() {
        for id in [
            "",
            "BLE00001",
            "BLESS0001",
            "BLES0001",
            "BLES000001",
            "BLES00001 ",
            " BLES00001",
            "BLES-00001",
            "BLES0000A",
            "B1ES00001",
            "BLES00001.yml",
            "../BLES0001",
        ] {
            assert_eq!(Serial::parse(id), None, "{id:?}");
            let reason = problem(id, "RPCS3", "BLES00001").expect(id);
            assert!(reason.contains(&format!("`{id}`")), "{reason}");
            assert!(
                reason.contains("four capital letters and five digits, such as BLES00001"),
                "{reason}"
            );
        }
    }

    #[test]
    fn lower_case_letters_and_non_ascii_look_alikes_are_refused_and_the_first_is_named() {
        assert_eq!(Serial::parse("bles00001"), None);
        assert!(
            problem("bles00001", "shadPS4", "CUSA00207")
                .unwrap()
                .contains("lower-case")
        );
        assert_eq!(Serial::parse("BLES\u{660}0001"), None);
        assert_eq!(Serial::parse("\u{412}LES00001"), None);
        assert!(
            problem("", "RPCS3", "BLES00001")
                .unwrap()
                .contains("is empty")
        );
    }
}
