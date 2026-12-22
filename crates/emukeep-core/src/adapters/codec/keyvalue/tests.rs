use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("f.ini", section, key)
}

fn ini(text: &str) -> Box<dyn Codec> {
    open(Format::Ini, "f.ini", text).unwrap()
}

fn qt(text: &str) -> Box<dyn Codec> {
    open(Format::QtIni, "qt-config.ini", text).unwrap()
}

fn retro(text: &str) -> Box<dyn Codec> {
    open(Format::RetroArchCfg, "retroarch.cfg", text).unwrap()
}

#[test]
fn an_empty_file_renders_empty() {
    assert_eq!(ini("").render(), "");
}

#[test]
fn a_file_with_every_quirk_renders_untouched() {
    let text = "\u{feff}; note\r\n[A]\r\n  k   =   v  \r\n\r\n# other\r\n[B]\r\nlast=1";
    assert_eq!(ini(text).render(), text);
}

#[test]
fn a_value_is_read_with_its_type() {
    let f = ini("[A]\nn = 5\nb = true\ns = hello world\n");
    assert_eq!(
        f.get(&key(Some("A"), "n")).unwrap(),
        Some(Value::Integer(5))
    );
    assert_eq!(
        f.get(&key(Some("A"), "b")).unwrap(),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        f.get(&key(Some("A"), "s")).unwrap(),
        Some(Value::String("hello world".into()))
    );
    assert_eq!(f.get(&key(Some("A"), "nope")).unwrap(), None);
    assert_eq!(f.get(&key(Some("B"), "n")).unwrap(), None);
}

#[test]
fn a_key_before_any_header_is_top_level() {
    let f = ini("top=1\n[A]\ntop=2\n");
    assert_eq!(f.get(&key(None, "top")).unwrap(), Some(Value::Integer(1)));
    assert_eq!(
        f.get(&key(Some("A"), "top")).unwrap(),
        Some(Value::Integer(2))
    );
}

#[test]
fn setting_changes_only_the_value_bytes() {
    let mut f = ini("[A]\nk   =   old  \nz = 1\n");
    f.set(&key(Some("A"), "k"), &Value::String("new".into()))
        .unwrap();
    assert_eq!(f.render(), "[A]\nk   =   new  \nz = 1\n");
}

#[test]
fn setting_the_held_value_changes_nothing() {
    let text = "[A]\nk = 1\nf = 1.0\nb = true\n";
    let mut f = ini(text);
    f.set(&key(Some("A"), "k"), &Value::Integer(1)).unwrap();
    f.set(&key(Some("A"), "f"), &Value::Float(1.0)).unwrap();
    f.set(&key(Some("A"), "b"), &Value::Boolean(true)).unwrap();
    assert_eq!(f.render(), text);
}

#[test]
fn a_missing_key_goes_after_the_last_entry_styled_like_it() {
    let mut f = ini("[A]\n  one   =  1\n\n[B]\nx = 1\n");
    f.set(&key(Some("A"), "two"), &Value::Integer(2)).unwrap();
    assert_eq!(
        f.render(),
        "[A]\n  one   =  1\n  two   =  2\n\n[B]\nx = 1\n"
    );
}

#[test]
fn a_key_added_to_an_empty_section_goes_under_its_header() {
    let mut f = ini("[A]\n[B]\nx = 1\n");
    f.set(&key(Some("A"), "k"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[A]\nk = 2\n[B]\nx = 1\n");
}

#[test]
fn a_key_added_at_the_end_of_a_file_with_no_final_newline_keeps_it_that_way() {
    let mut f = ini("[A]\nk = 1");
    f.set(&key(Some("A"), "j"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[A]\nk = 1\nj = 2");
}

#[test]
fn a_crlf_file_gets_crlf_lines() {
    let mut f = ini("[A]\r\nk = 1\r\n");
    f.set(&key(Some("A"), "j"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[A]\r\nk = 1\r\nj = 2\r\n");
}

#[test]
fn a_missing_section_is_added_at_the_end() {
    let mut f = ini("[A]\nk = 1\n\n[B]\nx = 1\n");
    f.set(&key(Some("C"), "n"), &Value::Boolean(false)).unwrap();
    assert_eq!(f.render(), "[A]\nk = 1\n\n[B]\nx = 1\n\n[C]\nn = false\n");
}

#[test]
fn a_missing_section_in_an_empty_file_is_the_whole_file() {
    let mut f = ini("");
    f.set(&key(Some("C"), "n"), &Value::Integer(1)).unwrap();
    assert_eq!(f.render(), "[C]\nn = 1\n");
}

#[test]
fn a_top_level_key_goes_before_the_first_header() {
    let mut f = ini("# c\n[A]\nk = 1\n");
    f.set(&key(None, "t"), &Value::Integer(1)).unwrap();
    assert_eq!(f.render(), "# c\nt = 1\n[A]\nk = 1\n");
}

#[test]
fn unsetting_removes_only_its_line() {
    let mut f = ini("[A]\n# keep\nk = 1\nj = 2\n");
    f.unset(&key(Some("A"), "k")).unwrap();
    assert_eq!(f.render(), "[A]\n# keep\nj = 2\n");
}

#[test]
fn unsetting_the_last_unterminated_line_leaves_the_rest() {
    let mut f = ini("[A]\nk = 1\nj = 2");
    f.unset(&key(Some("A"), "j")).unwrap();
    assert_eq!(f.render(), "[A]\nk = 1\n");
}

#[test]
fn unsetting_an_absent_key_changes_nothing() {
    let text = "[A]\nk = 1\n";
    let mut f = ini(text);
    f.unset(&key(Some("A"), "zz")).unwrap();
    f.unset(&key(Some("Z"), "k")).unwrap();
    assert_eq!(f.render(), text);
}

#[test]
fn a_header_without_its_bracket_is_refused_with_the_line() {
    let err = open(Format::Ini, "GFX.ini", "[A]\nk=1\n[B\n")
        .err()
        .unwrap();
    assert_eq!((err.file.as_str(), err.line), ("GFX.ini", Some(3)));
}

#[test]
fn a_stray_line_in_a_qt_file_is_refused_with_the_line() {
    let err = open(Format::QtIni, "qt-config.ini", "[A]\nk=1\nstray\n")
        .err()
        .unwrap();
    assert_eq!(err.line, Some(3));
}

#[test]
fn a_key_twice_is_refused_naming_both_lines_but_the_file_still_renders() {
    let text = "[A]\nk = 1\nj = 2\nk = 3\n";
    let mut f = ini(text);
    assert_eq!(f.render(), text);
    let err = f.set(&key(Some("A"), "k"), &Value::Integer(9)).unwrap_err();
    assert_eq!((err.line, err.also), (Some(2), Some(4)));
    assert!(f.unset(&key(Some("A"), "k")).is_err());
    assert_eq!(f.render(), text);
}

#[test]
fn the_same_key_in_two_sections_is_fine() {
    let mut f = ini("[A]\nk = 1\n[B]\nk = 1\n");
    f.set(&key(Some("B"), "k"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[A]\nk = 1\n[B]\nk = 2\n");
}

#[test]
fn a_dolphin_code_line_is_not_an_entry() {
    let text = "[Gecko]\n$Widescreen\n*note\n[Gecko_Enabled]\n$Widescreen\n";
    assert_eq!(ini(text).render(), text);
}

// RetroArch cfg

#[test]
fn retroarch_values_keep_their_quotes() {
    let mut f = retro("video_vsync = \"true\"\naudio_driver = \"pulse\"\n");
    assert_eq!(
        f.get(&key(None, "video_vsync")).unwrap(),
        Some(Value::Boolean(true))
    );
    f.set(&key(None, "video_vsync"), &Value::Boolean(false))
        .unwrap();
    assert_eq!(
        f.render(),
        "video_vsync = \"false\"\naudio_driver = \"pulse\"\n"
    );
}

#[test]
fn a_new_retroarch_key_is_quoted_like_the_others() {
    let mut f = retro("a = \"1\"\n");
    f.set(&key(None, "b"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "a = \"1\"\nb = \"2\"\n");
}

#[test]
fn a_new_retroarch_key_follows_unquoted_neighbours() {
    let mut f = retro("a = 1\n");
    f.set(&key(None, "b"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "a = 1\nb = 2\n");
}

#[test]
fn retroarch_has_no_sections() {
    let mut f = retro("a = \"1\"\n");
    assert!(f.set(&key(Some("S"), "b"), &Value::Integer(2)).is_err());
}

// Qt-INI

#[test]
fn setting_a_qt_key_writes_its_default_line_false() {
    let mut f = qt("[Audio]\nvolume=1\nvolume\\default=true\n");
    f.set(&key(Some("Audio"), "volume"), &Value::Integer(2))
        .unwrap();
    assert_eq!(f.render(), "[Audio]\nvolume=2\nvolume\\default=false\n");
}

#[test]
fn a_new_qt_key_gets_both_lines_in_the_files_order() {
    let mut after = qt("[A]\nx=1\nx\\default=false\n");
    after.set(&key(Some("A"), "y"), &Value::Integer(2)).unwrap();
    assert_eq!(
        after.render(),
        "[A]\nx=1\nx\\default=false\ny=2\ny\\default=false\n"
    );

    let mut before = qt("[A]\nx\\default=false\nx=1\n");
    before
        .set(&key(Some("A"), "y"), &Value::Integer(2))
        .unwrap();
    assert_eq!(
        before.render(),
        "[A]\nx\\default=false\nx=1\ny\\default=false\ny=2\n"
    );
}

#[test]
fn a_qt_key_without_a_default_line_gets_one() {
    let mut f = qt("[A]\nx=1\nz=2\n");
    f.set(&key(Some("A"), "x"), &Value::Integer(1)).unwrap();
    assert_eq!(f.render(), "[A]\nx=1\nx\\default=false\nz=2\n");
}

#[test]
fn unsetting_a_qt_key_removes_both_lines() {
    let mut f = qt("[A]\nx=1\nx\\default=false\ny=2\ny\\default=true\n");
    f.unset(&key(Some("A"), "x")).unwrap();
    assert_eq!(f.render(), "[A]\ny=2\ny\\default=true\n");
}

#[test]
fn a_matching_variant_keeps_its_bytes_and_a_different_one_becomes_a_number() {
    let text =
        "[Core]\ncpu=@Variant(\\0\\0\\0\\x81\\0\\0\\0\\0\\0\\0\\0\\x64)\ncpu\\default=false\n";
    let mut f = qt(text);
    assert_eq!(
        f.get(&key(Some("Core"), "cpu")).unwrap(),
        Some(Value::Integer(100))
    );
    f.set(&key(Some("Core"), "cpu"), &Value::Integer(100))
        .unwrap();
    assert_eq!(f.render(), text);
    f.set(&key(Some("Core"), "cpu"), &Value::Integer(150))
        .unwrap();
    assert_eq!(f.render(), "[Core]\ncpu=150\ncpu\\default=false\n");
}

#[test]
fn backslash_keys_are_plain_keys_and_quoted_values_stay_quoted() {
    let text = "[Controls]\nprofiles\\1\\button_a=\"button:1,engine:sdl\"\nprofiles\\1\\button_a\\default=false\n";
    let mut f = qt(text);
    assert_eq!(
        f.get(&key(Some("Controls"), "profiles\\1\\button_a"))
            .unwrap(),
        Some(Value::String("button:1,engine:sdl".into()))
    );
    f.set(
        &key(Some("Controls"), "profiles\\1\\button_a"),
        &Value::String("button:2,engine:sdl".into()),
    )
    .unwrap();
    assert_eq!(
        f.render(),
        "[Controls]\nprofiles\\1\\button_a=\"button:2,engine:sdl\"\nprofiles\\1\\button_a\\default=false\n"
    );
}

#[test]
fn a_qt_value_its_default_line_overrides_reads_as_absent() {
    let mut f = qt("[A]\nx=1\nx\\default=true\ny=2\ny\\default=false\nz=3\n");
    assert_eq!(f.get(&key(Some("A"), "x")).unwrap(), None);
    assert_eq!(
        f.get(&key(Some("A"), "y")).unwrap(),
        Some(Value::Integer(2))
    );
    assert_eq!(
        f.get(&key(Some("A"), "z")).unwrap(),
        Some(Value::Integer(3))
    );
    assert_eq!(
        f.get(&key(Some("A"), "x\\default")).unwrap(),
        Some(Value::Boolean(true))
    );
    f.set(&key(Some("A"), "x"), &Value::Integer(1)).unwrap();
    assert_eq!(
        f.get(&key(Some("A"), "x")).unwrap(),
        Some(Value::Integer(1))
    );
}

#[test]
fn a_default_line_is_edited_as_itself() {
    let mut f = qt("[A]\nx\\default=true\n");
    f.set(&key(Some("A"), "x\\default"), &Value::Boolean(false))
        .unwrap();
    assert_eq!(f.render(), "[A]\nx\\default=false\n");
}

#[test]
fn a_boolean_is_written_in_the_capitals_the_file_uses() {
    let mut f = ini("[A]\nOn = True\nOff = false\n");
    f.set(&key(Some("A"), "On"), &Value::Boolean(false))
        .unwrap();
    f.set(&key(Some("A"), "New"), &Value::Boolean(true))
        .unwrap();
    assert_eq!(f.render(), "[A]\nOn = False\nOff = false\nNew = true\n");
    let mut g = ini("[A]\nOn = True\n");
    g.set(&key(Some("A"), "New"), &Value::Boolean(false))
        .unwrap();
    g.set(&key(Some("A"), "On"), &Value::Boolean(true)).unwrap();
    assert_eq!(g.render(), "[A]\nOn = True\nNew = False\n");
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

#[test]
fn a_key_repeated_to_bind_it_more_than_once_reads_every_value() {
    let f = ini("[Pad1]\nCross = Keyboard/X\nCross = SDL-0/FaceSouth\nCircle = Keyboard/C\n");

    assert_eq!(
        f.get_all(&key(Some("Pad1"), "Cross")).unwrap(),
        [text("Keyboard/X"), text("SDL-0/FaceSouth")]
    );
    assert_eq!(f.get_all(&key(Some("Pad1"), "Missing")).unwrap(), []);
}

#[test]
fn a_key_is_made_to_hold_exactly_the_values_given_one_per_line_where_it_was() {
    let mut f = ini(
        "[Pad1]\nUp = a\nCross = Keyboard/X\nCross = SDL-0/FaceSouth\nCircle = c\n[Pad2]\nCross = other\n",
    );

    f.set_all(&key(Some("Pad1"), "Cross"), &[text("SDL-1/FaceSouth")])
        .unwrap();

    assert_eq!(
        f.render(),
        "[Pad1]\nUp = a\nCross = SDL-1/FaceSouth\nCircle = c\n[Pad2]\nCross = other\n"
    );
}

#[test]
fn values_a_key_holds_already_change_no_byte() {
    let original = "[Hotkeys]\r\nOpenPauseMenu = SDL-0/Back & SDL-0/RightStick\r\nOpenPauseMenu = SDL-0/Guide\r\n";
    let mut f = ini(original);

    f.set_all(
        &key(Some("Hotkeys"), "OpenPauseMenu"),
        &[text("SDL-0/Back & SDL-0/RightStick"), text("SDL-0/Guide")],
    )
    .unwrap();

    assert_eq!(f.render(), original);
}

#[test]
fn several_values_are_written_as_several_lines_and_a_missing_key_is_added() {
    let mut f = ini("[Pad1]\nUp = a\n");

    f.set_all(
        &key(Some("Pad1"), "Cross"),
        &[text("k"), text("SDL-0/FaceSouth")],
    )
    .unwrap();
    f.set_all(&key(Some("Pad1"), "Up"), &[text("a"), text("b")])
        .unwrap();

    assert_eq!(
        f.render(),
        "[Pad1]\nUp = a\nUp = b\nCross = k\nCross = SDL-0/FaceSouth\n"
    );
}

#[test]
fn no_values_removes_every_line_of_the_key() {
    let mut f = ini("[Pad1]\nCross = a\nUp = u\nCross = b\n");

    f.set_all(&key(Some("Pad1"), "Cross"), &[]).unwrap();

    assert_eq!(f.render(), "[Pad1]\nUp = u\n");
}

#[test]
fn a_format_that_has_one_value_per_key_refuses_several() {
    let mut f = qt("[Controls]\nbutton_a=1\n");

    assert!(
        f.set_all(&key(Some("Controls"), "button_a"), &[text("1"), text("2")])
            .is_err()
    );
    f.set_all(&key(Some("Controls"), "button_a"), &[text("2")])
        .unwrap();
    assert_eq!(
        f.render(),
        "[Controls]\nbutton_a=2\nbutton_a\\default=false\n"
    );
}
