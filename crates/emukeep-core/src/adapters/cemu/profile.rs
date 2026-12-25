//! A game's own profile (`gameProfiles/<title id>.ini`) edited the way Cemu reads it. The INI
//! codec takes a section and a key as they are written, and Cemu ignores their case and reads a
//! section that is repeated in turn ([`ini`](super::ini)), so every key is first put in the
//! spelling of the line Cemu reads it from, and a value is judged by what Cemu reads in it: a
//! comment after it and its quotes are not part of it, and `1` is the boolean `true`.

use super::ini::{self, Section};
use crate::adapters::codec::{self, Codec, CodecError, Format, infer_value, same_as_text};
use crate::intent::{NativeKey, Value};

/// A game profile in memory.
pub(super) struct GameProfile {
    inner: Box<dyn Codec>,
}

impl GameProfile {
    pub fn open(file: &str, text: &str) -> Result<Self, CodecError> {
        Ok(Self {
            inner: codec::open(Format::Ini, file, text)?,
        })
    }

    /// The sections as Cemu reads the file now.
    fn sections(&self) -> Vec<Section> {
        ini::parse(self.inner.render())
    }

    /// The option of `key` Cemu reads: the first line of the name in the last section of that
    /// name that has one, as `(section, name, value)` spelled as the file has them.
    fn effective(&self, key: &NativeKey) -> Option<(String, String, String)> {
        let section = key.section.as_deref()?;
        self.sections()
            .into_iter()
            .rev()
            .filter(|candidate| candidate.is(section))
            .find_map(|candidate| {
                let (name, value) = candidate.find(&key.key)?.clone();
                Some((candidate.name, name, value))
            })
    }

    /// `key` with the section and the name spelled as the line Cemu reads it from; when the file
    /// has none, in the last section of that name as the file spells it, else as given.
    fn spelled(&self, key: &NativeKey) -> NativeKey {
        if let Some((section, name, _)) = self.effective(key) {
            return NativeKey::new(&key.file, Some(&section), &name);
        }
        let Some(wanted) = key.section.as_deref() else {
            return key.clone();
        };
        let section = self
            .sections()
            .into_iter()
            .rev()
            .find(|candidate| candidate.is(wanted))
            .map_or_else(|| wanted.to_owned(), |candidate| candidate.name);
        NativeKey::new(&key.file, Some(&section), &key.key)
    }
}

/// Whether Cemu reads `held` as `value`: a boolean is `true` or `1`, `false` or `0`, in any case.
fn holds(value: &Value, held: &str) -> bool {
    match value {
        Value::Boolean(flag) => {
            let words: [&str; 2] = if *flag { ["true", "1"] } else { ["false", "0"] };
            words.iter().any(|word| held.eq_ignore_ascii_case(word))
        }
        other => same_as_text(other, held),
    }
}

/// `value` as the line must hold it for Cemu to read it whole: text that Cemu would cut at a `#`
/// or a `;`, or trim, goes in double quotes, which Cemu drops. A quote has no escape, so text
/// holding one is refused.
fn written(key: &NativeKey, value: &Value) -> Result<Value, CodecError> {
    let Value::String(text) = value else {
        return Ok(value.clone());
    };
    if text.contains('"') {
        return Err(CodecError::new(
            &key.file,
            format!("{key} holds a double quote, which Cemu cannot read in a value"),
        ));
    }
    if text.contains(['#', ';']) || text.trim_matches([' ', '\t']) != text {
        return Ok(Value::String(format!("\"{text}\"")));
    }
    Ok(value.clone())
}

impl Codec for GameProfile {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open("", text)?))
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        Ok(self.effective(key).map(|(_, _, value)| infer_value(&value)))
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        if self
            .effective(key)
            .is_some_and(|(_, _, held)| holds(value, &held))
        {
            return Ok(());
        }
        let spelled = self.spelled(key);
        self.inner.set(&spelled, &written(key, value)?)
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        // A line Cemu does not read first is read once this one is gone: all of them go.
        let lines = self.inner.render().lines().count();
        for _ in 0..=lines {
            if self.effective(key).is_none() {
                break;
            }
            let spelled = self.spelled(key);
            self.inner.unset(&spelled)?;
        }
        Ok(())
    }

    fn render(&self) -> &str {
        self.inner.render()
    }

    fn keys(&self) -> Vec<NativeKey> {
        self.inner.keys()
    }

    fn holds_settings(&self) -> bool {
        self.inner.holds_settings()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(text: &str) -> GameProfile {
        GameProfile::open("gameProfile.ini", text).expect("an INI file")
    }

    fn key(section: &str, key: &str) -> NativeKey {
        NativeKey::new("gameProfile.ini", Some(section), key)
    }

    const TEXT: &str = "# TLoZ\n\n[graphics]\nGraphics_API = 1 ; vulkan\naccurateShaderMul = true\n\n[CPU]\ncpuMode = 4\n";

    #[test]
    fn a_key_is_found_in_the_spelling_of_the_file_and_edited_in_place() {
        let mut file = profile(TEXT);

        assert_eq!(
            file.get(&key("Graphics", "graphics_api")).expect("read"),
            Some(Value::Integer(1)),
            "the comment is not part of the value"
        );
        file.set(&key("Graphics", "graphics_api"), &Value::Integer(0))
            .expect("set");

        assert_eq!(
            file.render(),
            TEXT.replace("Graphics_API = 1 ; vulkan", "Graphics_API = 0")
        );
    }

    #[test]
    fn a_value_cemu_reads_as_the_one_wanted_changes_no_byte() {
        let mut file = profile(TEXT);
        file.set(&key("graphics", "Graphics_Api"), &Value::Integer(1))
            .expect("set");
        file.set(&key("Graphics", "ACCURATESHADERMUL"), &Value::Boolean(true))
            .expect("set");
        assert_eq!(file.render(), TEXT);
        let mut numeric = profile("[Graphics]\nflag = 1\nother = FALSE\n");
        numeric
            .set(&key("Graphics", "flag"), &Value::Boolean(true))
            .expect("set");
        numeric
            .set(&key("Graphics", "other"), &Value::Boolean(false))
            .expect("set");
        assert_eq!(numeric.render(), "[Graphics]\nflag = 1\nother = FALSE\n");
    }

    #[test]
    fn text_cemu_would_cut_or_trim_is_quoted_and_reads_back_whole() {
        for text in ["Pad #1", "a;b", " padded "] {
            let mut file = profile("[Controller]\n");
            let controller = key("Controller", "controller1");
            let value = Value::String(text.into());

            file.set(&controller, &value).expect("set");

            assert_eq!(
                file.render(),
                format!("[Controller]\ncontroller1 = \"{text}\"\n")
            );
            assert_eq!(file.get(&controller).expect("read"), Some(value.clone()));
            let before = file.render().to_owned();
            file.set(&controller, &value).expect("set again");
            assert_eq!(file.render(), before);
        }
    }

    #[test]
    fn text_with_a_double_quote_is_refused_and_changes_nothing() {
        let mut file = profile("[Controller]\n");

        let refused = file.set(
            &key("Controller", "controller1"),
            &Value::String("my \"pad\"".into()),
        );

        assert!(refused.is_err());
        assert_eq!(file.render(), "[Controller]\n");
    }

    #[test]
    fn a_section_header_with_a_comment_after_it_is_the_section() {
        let mut file = profile("[Graphics] # mine\nk = 1\n");

        file.set(&key("graphics", "k"), &Value::Integer(2))
            .expect("set");

        assert_eq!(file.render(), "[Graphics] # mine\nk = 2\n");
    }

    #[test]
    fn a_new_key_goes_in_the_section_as_the_file_spells_it() {
        let mut file = profile(TEXT);

        file.set(
            &key("GRAPHICS", "precompiledShaders"),
            &Value::Boolean(false),
        )
        .expect("set");
        file.set(&key("Audio", "disableAudio"), &Value::Boolean(true))
            .expect("set");

        assert_eq!(
            file.render(),
            "# TLoZ\n\n[graphics]\nGraphics_API = 1 ; vulkan\naccurateShaderMul = true\nprecompiledShaders = false\n\n[CPU]\ncpuMode = 4\n\n[Audio]\ndisableAudio = true\n"
        );
    }

    #[test]
    fn the_last_section_of_a_name_is_the_one_cemu_reads_and_the_first_line_of_a_key() {
        let text = "[Graphics]\nk = 1\n[graphics]\nk = 2\n";
        let mut file = profile(text);
        assert_eq!(
            file.get(&key("Graphics", "K")).expect("read"),
            Some(Value::Integer(2))
        );

        file.set(&key("Graphics", "k"), &Value::Integer(3))
            .expect("set");

        assert_eq!(file.render(), "[Graphics]\nk = 1\n[graphics]\nk = 3\n");
    }

    #[test]
    fn an_unset_takes_every_line_cemu_would_read_the_key_from() {
        let mut file = profile("[Graphics]\nk = 1\n[graphics]\nK = 2\nother = 3\n");

        file.unset(&key("Graphics", "k")).expect("unset");

        assert_eq!(file.render(), "[Graphics]\n[graphics]\nother = 3\n");
        assert_eq!(file.get(&key("Graphics", "k")).expect("read"), None);
        file.unset(&key("Graphics", "k"))
            .expect("an absent key changes nothing");
    }

    #[test]
    fn a_key_repeated_with_one_spelling_in_a_section_is_refused() {
        let mut file = profile("[Graphics]\nk = 1\nk = 2\n");

        assert!(file.set(&key("Graphics", "k"), &Value::Integer(3)).is_err());
        assert_eq!(file.render(), "[Graphics]\nk = 1\nk = 2\n");
    }
}
