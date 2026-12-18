use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("settings.xml", section, key)
}

fn xml(text: &str) -> Box<dyn Codec> {
    open(Format::Xml, "settings.xml", text).unwrap()
}

const CEMU: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<content>\r\n    <logflag>0</logflag>\r\n    <mlc_path>/path/to/mlc01</mlc_path>\r\n    <Audio>\r\n        <TVVolume>50</TVVolume>\r\n        <api>1</api>\r\n    </Audio>\r\n    <GraphicPack>\r\n        <Entry filename=\"a.txt\">\r\n            <preset>x</preset>\r\n        </Entry>\r\n        <Entry filename=\"b.txt\"/>\r\n    </GraphicPack>\r\n    <empty/>\r\n</content>\r\n";

const ESDE: &str = "<?xml version=\"1.0\"?>\n<bool name=\"ShowHidden\" value=\"false\" />\n<int name=\"MaxVRAM\" value=\"256\" />\n<string name=\"Theme\" value=\"linear &amp; co\" />\n";

#[test]
fn an_unedited_file_renders_untouched() {
    for text in [
        CEMU,
        ESDE,
        "",
        "<a/>",
        "\u{feff}<a>\n  <!-- c -->\n  <b>1</b>\n</a>",
        "<a><b>1</b></a>",
    ] {
        assert_eq!(xml(text).render(), text);
    }
}

#[test]
fn values_are_read_from_elements_attributes_and_name_value_pairs() {
    let f = xml(CEMU);
    assert_eq!(
        f.get(&key(Some("content"), "logflag")).unwrap(),
        Some(Value::Integer(0))
    );
    assert_eq!(
        f.get(&key(Some("content/Audio"), "TVVolume")).unwrap(),
        Some(Value::Integer(50))
    );
    assert_eq!(
        f.get(&key(Some("content/GraphicPack/Entry/0"), "@filename"))
            .unwrap(),
        Some(Value::String("a.txt".into()))
    );
    assert_eq!(
        f.get(&key(Some("content/GraphicPack/Entry/0"), "preset"))
            .unwrap(),
        Some(Value::String("x".into()))
    );
    assert_eq!(f.get(&key(Some("content"), "nope")).unwrap(), None);
    assert_eq!(f.get(&key(Some("content/Nope/Deeper"), "k")).unwrap(), None);
    let es = xml(ESDE);
    assert_eq!(
        es.get(&key(None, "ShowHidden")).unwrap(),
        Some(Value::Boolean(false))
    );
    assert_eq!(
        es.get(&key(None, "MaxVRAM")).unwrap(),
        Some(Value::Integer(256))
    );
    assert_eq!(
        es.get(&key(None, "Theme")).unwrap(),
        Some(Value::String("linear & co".into()))
    );
}

#[test]
fn setting_changes_only_the_value_bytes() {
    let mut f = xml(CEMU);
    f.set(&key(Some("content/Audio"), "TVVolume"), &Value::Integer(80))
        .unwrap();
    assert_eq!(f.render(), CEMU.replace("<TVVolume>50", "<TVVolume>80"));
    let mut es = xml(ESDE);
    es.set(&key(None, "Theme"), &Value::String("a<b".into()))
        .unwrap();
    assert_eq!(es.render(), ESDE.replace("linear &amp; co", "a&lt;b"));
}

#[test]
fn a_held_value_changes_nothing() {
    let mut f = xml(CEMU);
    f.set(&key(Some("content"), "logflag"), &Value::Integer(0))
        .unwrap();
    f.set(
        &key(Some("content/GraphicPack/Entry/0"), "@filename"),
        &Value::String("a.txt".into()),
    )
    .unwrap();
    assert_eq!(f.render(), CEMU);
    let mut es = xml(ESDE);
    es.set(&key(None, "Theme"), &Value::String("linear & co".into()))
        .unwrap();
    assert_eq!(es.render(), ESDE);
}

#[test]
fn an_attribute_is_replaced_in_its_own_quotes() {
    let mut f = xml("<a><b x='1' y=\"2\"/></a>");
    f.set(&key(Some("a/b"), "@x"), &Value::String("it's".into()))
        .unwrap();
    assert_eq!(f.render(), "<a><b x='it&apos;s' y=\"2\"/></a>");
}

#[test]
fn a_missing_attribute_is_added_after_the_last_one() {
    let mut f = xml("<a><b x='1'/></a>");
    f.set(&key(Some("a/b"), "@z"), &Value::Integer(3)).unwrap();
    assert_eq!(f.render(), "<a><b x='1' z='3'/></a>");
}

#[test]
fn a_self_closing_element_takes_a_text_value() {
    let mut f = xml("<a>\n  <b x=\"1\" />\n</a>");
    f.set(&key(Some("a"), "b"), &Value::String("v".into()))
        .unwrap();
    assert_eq!(f.render(), "<a>\n  <b x=\"1\">v</b>\n</a>");
}

#[test]
fn a_missing_element_goes_last_in_its_parent_indented_like_its_neighbours() {
    let mut f = xml(CEMU);
    f.set(&key(Some("content/Audio"), "Channels"), &Value::Integer(2))
        .unwrap();
    assert_eq!(
        f.render(),
        CEMU.replace(
            "<api>1</api>\r\n",
            "<api>1</api>\r\n        <Channels>2</Channels>\r\n"
        )
    );
}

#[test]
fn a_missing_top_level_element_goes_after_the_last_one() {
    let mut f = xml(ESDE);
    f.set(&key(None, "Volume"), &Value::Integer(5)).unwrap();
    assert_eq!(
        f.render(),
        format!("{ESDE}<int name=\"Volume\" value=\"5\"/>\n")
    );
}

#[test]
fn a_missing_element_in_an_empty_one() {
    let mut f = xml(CEMU);
    f.set(&key(Some("content/empty"), "k"), &Value::Boolean(true))
        .unwrap();
    assert_eq!(
        f.render(),
        CEMU.replace(
            "    <empty/>\r\n",
            "    <empty>\r\n        <k>true</k>\r\n    </empty>\r\n"
        )
    );
    let mut g = xml("<a>\n  <b></b>\n</a>");
    g.set(&key(Some("a/b"), "k"), &Value::Integer(1)).unwrap();
    assert_eq!(g.render(), "<a>\n  <b>\n    <k>1</k>\n  </b>\n</a>");
}

#[test]
fn a_missing_section_is_created_nested() {
    let mut f = xml("<a>\n  <b>1</b>\n</a>\n");
    f.set(&key(Some("a/x/y"), "k"), &Value::Integer(7)).unwrap();
    assert_eq!(
        f.render(),
        "<a>\n  <b>1</b>\n  <x>\n    <y>\n      <k>7</k>\n    </y>\n  </x>\n</a>\n"
    );
}

#[test]
fn a_key_added_to_an_empty_file() {
    let mut f = xml("");
    f.set(&key(None, "k"), &Value::Integer(1)).unwrap();
    assert_eq!(f.render(), "<k>1</k>\n");
}

#[test]
fn unsetting_removes_the_element_lines_only() {
    let mut f = xml(CEMU);
    f.unset(&key(Some("content"), "mlc_path")).unwrap();
    assert_eq!(
        f.render(),
        CEMU.replace("    <mlc_path>/path/to/mlc01</mlc_path>\r\n", "")
    );
    let mut es = xml(ESDE);
    es.unset(&key(None, "MaxVRAM")).unwrap();
    assert_eq!(
        es.render(),
        ESDE.replace("<int name=\"MaxVRAM\" value=\"256\" />\n", "")
    );
}

#[test]
fn unsetting_an_element_that_shares_its_line_removes_just_the_element() {
    let mut f = xml("<a><b>1</b><c>2</c></a>");
    f.unset(&key(Some("a"), "b")).unwrap();
    assert_eq!(f.render(), "<a><c>2</c></a>");
}

#[test]
fn unsetting_an_attribute_takes_its_leading_space() {
    let mut f = xml("<a><b x=\"1\" y=\"2\"/></a>");
    f.unset(&key(Some("a/b"), "@x")).unwrap();
    assert_eq!(f.render(), "<a><b y=\"2\"/></a>");
}

#[test]
fn unsetting_an_absent_key_changes_nothing() {
    let mut f = xml(CEMU);
    f.unset(&key(Some("content"), "zz")).unwrap();
    f.unset(&key(Some("content/Nope"), "zz")).unwrap();
    f.unset(&key(Some("content/Audio"), "@zz")).unwrap();
    assert_eq!(f.render(), CEMU);
}

#[test]
fn a_plain_value_will_not_replace_elements() {
    let mut f = xml(CEMU);
    let err = f
        .set(&key(Some("content"), "Audio"), &Value::Integer(1))
        .unwrap_err();
    assert!(err.line.is_some());
    assert_eq!(f.render(), CEMU);
}

#[test]
fn a_path_through_a_plain_value_is_refused() {
    let mut f = xml("<a><b>1</b></a>");
    assert!(f.set(&key(Some("a/b/c"), "k"), &Value::Integer(1)).is_err());
    assert!(f.set(&key(Some("a/b"), "k"), &Value::Integer(1)).is_err());
    assert_eq!(f.render(), "<a><b>1</b></a>");
}

#[test]
fn a_key_twice_is_refused_naming_both_lines_and_the_file_still_renders() {
    let text = "<a>\n  <k>1</k>\n  <j>2</j>\n  <k>3</k>\n</a>\n";
    let mut f = xml(text);
    assert_eq!(f.render(), text);
    let err = f.set(&key(Some("a"), "k"), &Value::Integer(9)).unwrap_err();
    assert_eq!((err.line, err.also), (Some(2), Some(4)));
    assert!(f.unset(&key(Some("a"), "k")).is_err());
    assert_eq!(f.render(), text);
}

#[test]
fn several_same_named_sections_need_a_number() {
    let mut f = xml(CEMU);
    let err = f
        .set(
            &key(Some("content/GraphicPack/Entry"), "preset"),
            &Value::Integer(1),
        )
        .unwrap_err();
    assert_eq!((err.line, err.also), (Some(10), Some(13)));
    f.set(
        &key(Some("content/GraphicPack/Entry/1"), "preset"),
        &Value::String("y".into()),
    )
    .unwrap();
    assert!(f.render().contains(
        "<Entry filename=\"b.txt\">\r\n            <preset>y</preset>\r\n        </Entry>"
    ));
}

#[test]
fn a_broken_file_is_refused_with_name_and_line() {
    let err = open(Format::Xml, "settings.xml", "<a>\n  <b>\n</a>\n")
        .err()
        .unwrap();
    assert_eq!((err.file.as_str(), err.line), ("settings.xml", Some(3)));
}

#[test]
fn a_number_one_past_the_last_sibling_adds_the_next_one_like_the_others() {
    let mut f = xml(CEMU);
    f.set(
        &key(Some("content/GraphicPack/Entry/2"), "@filename"),
        &Value::String("c.txt".into()),
    )
    .unwrap();
    assert_eq!(
        f.render(),
        CEMU.replace(
            "<Entry filename=\"b.txt\"/>\r\n",
            "<Entry filename=\"b.txt\"/>\r\n        <Entry filename=\"c.txt\"/>\r\n"
        )
    );
    assert_eq!(
        f.get(&key(Some("content/GraphicPack/Entry/2"), "@filename"))
            .unwrap(),
        Some(Value::String("c.txt".into()))
    );
}

#[test]
fn a_new_sibling_takes_its_children_in_the_order_they_are_set() {
    let mut f = xml("<a>\n  <e n=\"1\"/>\n</a>");
    for (number, name, value) in [(0, "category", "Res"), (0, "preset", "1080p")] {
        f.set(
            &key(Some(&format!("a/e/0/p/{number}")), name),
            &Value::String(value.into()),
        )
        .unwrap();
    }
    assert_eq!(
        f.render(),
        "<a>\n  <e n=\"1\">\n    <p>\n      <category>Res</category>\n      <preset>1080p</preset>\n    </p>\n  </e>\n</a>"
    );
}

#[test]
fn a_missing_section_with_a_numbered_element_is_created_with_its_attribute() {
    let mut f = xml("<a>\n  <b>1</b>\n</a>\n");
    f.set(
        &key(Some("a/list/entry/0"), "@name"),
        &Value::String("x".into()),
    )
    .unwrap();
    assert_eq!(
        f.render(),
        "<a>\n  <b>1</b>\n  <list>\n    <entry name=\"x\"/>\n  </list>\n</a>\n"
    );
}

#[test]
fn a_number_past_the_next_one_is_refused() {
    let mut f = xml(CEMU);
    let err = f
        .set(
            &key(Some("content/GraphicPack/Entry/3"), "@filename"),
            &Value::String("c.txt".into()),
        )
        .unwrap_err();
    assert!(err.to_string().contains("no `Entry` number 3"), "{err}");
    assert_eq!(f.render(), CEMU);
}

#[test]
fn a_document_counts_same_named_elements_and_reads_text_as_written() {
    let doc = XmlDocument::open(
        "settings.xml",
        "<a><e x=\"007\"><c>1.50</c></e><e><c>x</c></e><o/></a>",
    )
    .unwrap();
    assert_eq!(doc.count(Some("a"), "e").unwrap(), 2);
    assert_eq!(doc.count(Some("a"), "o").unwrap(), 1);
    assert_eq!(doc.count(Some("a"), "none").unwrap(), 0);
    assert_eq!(doc.count(Some("none/deeper"), "e").unwrap(), 0);
    // `get` infers a number from its text, which loses how it was written.
    assert_eq!(
        doc.text(&key(Some("a/e/0"), "c")).unwrap(),
        Some("1.50".to_owned())
    );
    assert_eq!(
        doc.text(&key(Some("a/e/0"), "@x")).unwrap(),
        Some("007".to_owned())
    );
    assert_eq!(doc.text(&key(Some("a/e/1"), "@x")).unwrap(), None);
    assert_eq!(doc.text(&key(Some("a/none"), "c")).unwrap(), None);
}

#[test]
fn a_number_that_names_no_element_is_refused_and_changes_nothing() {
    for (text, section) in [
        ("<content>\n  <List/>\n</content>\n", "content/List/Entry/1"),
        ("<content>\n</content>\n", "content/List/Entry/5"),
        ("<content>\n</content>\n", "content/List/1/Entry"),
        ("<content>\n</content>\n", "content/0/0"),
        ("<content>\n</content>\n", "content/List/0/0"),
    ] {
        for key in ["x", "@x"] {
            let mut doc = XmlDocument::open("settings.xml", text).expect("an XML file");

            let set = doc.set(
                &NativeKey::new("settings.xml", Some(section), key),
                &Value::String("y".into()),
            );

            assert!(set.is_err(), "{section} {key}");
            assert_eq!(doc.render(), text, "{section} {key}");
        }
    }
}
