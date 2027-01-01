#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerialForm {
    Ps3,
    Ps4,
}

impl SerialForm {
    fn fits(self, bytes: &[u8]) -> bool {
        bytes.len() == 9
            && match self {
                Self::Ps3 => bytes
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
                Self::Ps4 => {
                    bytes[..4].iter().all(u8::is_ascii_uppercase)
                        && bytes[4..].iter().all(u8::is_ascii_digit)
                }
            }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Ps3 => "nine capital letters or digits",
            Self::Ps4 => "four capital letters and five digits",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Serial(String);

impl Serial {
    pub fn parse(form: SerialForm, text: &str) -> Option<Self> {
        form.fits(text.as_bytes()).then(|| Self(text.to_owned()))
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

pub(super) fn problem(id: &str, target: &str, form: SerialForm, example: &str) -> Option<String> {
    if Serial::parse(form, id).is_some() {
        return None;
    }
    let form_text = format!(
        "{target} names a game by its serial, {}, such as {example}",
        form.describe()
    );
    let why = if id.is_empty() {
        "is empty".to_owned()
    } else if Serial::parse(form, &id.to_ascii_uppercase()).is_some() {
        "has lower-case letters".to_owned()
    } else {
        "is not a serial".to_owned()
    };
    Some(format!("`{id}` {why}: {form_text}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use SerialForm::{Ps3, Ps4};

    #[test]
    fn four_capital_letters_and_five_digits_are_a_serial_of_either_console() {
        for id in ["BLES00001", "CUSA00207", "NPUA80706", "BCUS98281"] {
            for form in [Ps3, Ps4] {
                assert_eq!(
                    Serial::parse(form, id).map(|s| s.as_str().to_owned()),
                    Some(id.to_owned())
                );
                assert_eq!(problem(id, "RPCS3", form, "BLES00001"), None, "{id}");
            }
        }
    }

    #[test]
    fn a_homebrew_ps3_serial_mixes_letters_and_digits_and_is_no_ps4_serial() {
        for id in ["NP0APOLLO", "B1ES00001", "BLES0000A", "BLESS0001"] {
            assert!(Serial::parse(Ps3, id).is_some(), "{id}");
            assert_eq!(Serial::parse(Ps4, id), None, "{id}");
            let reason = problem(id, "shadPS4", Ps4, "CUSA00207").expect(id);
            assert!(
                reason.contains("four capital letters and five digits, such as CUSA00207"),
                "{reason}"
            );
        }
    }

    #[test]
    fn a_length_other_than_nine_or_another_character_is_no_serial() {
        for id in [
            "",
            "BLE00001",
            "BLES0001",
            "BLES000001",
            "BLES00001 ",
            " BLES00001",
            "BLES-00001",
            "BLES00001.yml",
            "../BLES0001",
        ] {
            for (form, wording) in [
                (Ps3, "nine capital letters or digits"),
                (Ps4, "four capital letters and five digits"),
            ] {
                assert_eq!(Serial::parse(form, id), None, "{id:?}");
                let reason = problem(id, "RPCS3", form, "BLES00001").expect(id);
                assert!(reason.contains(&format!("`{id}`")), "{reason}");
                assert!(
                    reason.contains(&format!("{wording}, such as BLES00001")),
                    "{reason}"
                );
            }
        }
    }

    #[test]
    fn lower_case_letters_and_non_ascii_look_alikes_are_refused_and_the_first_is_named() {
        for form in [Ps3, Ps4] {
            assert_eq!(Serial::parse(form, "bles00001"), None);
            assert!(
                problem("bles00001", "shadPS4", form, "CUSA00207")
                    .unwrap()
                    .contains("lower-case")
            );
            assert_eq!(Serial::parse(form, "BLES\u{660}0001"), None);
            assert_eq!(Serial::parse(form, "\u{412}LES00001"), None);
            assert!(
                problem("", "RPCS3", form, "BLES00001")
                    .unwrap()
                    .contains("is empty")
            );
        }
    }
}
