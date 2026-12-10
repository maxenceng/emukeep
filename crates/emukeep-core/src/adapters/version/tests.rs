use super::*;

fn v(text: &str) -> Version {
    VersionScheme::Dotted.parse(text).expect("a version")
}

fn range(from: Option<&str>, until: Option<&str>) -> VersionRange {
    VersionRange {
        from: from.map(v),
        until: until.map(v),
    }
}

#[test]
fn a_range_holds_its_lower_bound_and_not_its_upper_bound() {
    let range = range(Some("1.0"), Some("2.0"));
    assert!(!range.contains(&v("0.9")));
    assert!(range.contains(&v("1.0")), "the lower bound is inside");
    assert!(range.contains(&v("1.9.9")));
    assert!(!range.contains(&v("2.0")), "the upper bound is outside");
    assert!(!range.contains(&v("2.1")));
}

#[test]
fn an_open_bound_holds_everything_on_its_side() {
    assert!(range(None, Some("2.0")).contains(&v("0.0.1")));
    assert!(!range(None, Some("2.0")).contains(&v("2.0")));
    assert!(range(Some("1.0"), None).contains(&v("99")));
    assert!(!range(Some("1.0"), None).contains(&v("0.9")));
    assert!(range(None, None).contains(&v("3")));
}

#[test]
fn trailing_zeros_do_not_make_a_version_different() {
    assert_eq!(v("2.6"), v("2.6.0"));
    assert!(v("2.6") < v("2.6.1"));
    assert!(v("2.10") > v("2.9"), "numbers compare as numbers, not text");
}

#[test]
fn text_that_is_not_dotted_numbers_is_not_a_version() {
    for text in ["", "v1.0", "1..0", "1.x", "1.0-rc1", " 1.0"] {
        assert_eq!(VersionScheme::Dotted.parse(text), None, "{text:?}");
    }
}

fn eden(text: &str) -> Version {
    VersionScheme::DottedRc
        .parse(text)
        .expect("an Eden version")
}

#[test]
fn a_release_candidate_comes_before_its_release_and_after_the_release_before() {
    assert!(eden("0.0.3") < eden("0.0.4-rc1"));
    assert!(eden("0.0.4-rc1") < eden("0.0.4-rc2"));
    assert!(eden("0.0.4-rc3") < eden("0.0.4"));
    assert!(eden("0.0.4") < eden("0.1.0-rc1"));
    assert!(eden("0.0.10") > eden("0.0.9"));
}

#[test]
fn eden_versions_are_three_numbers_and_an_optional_release_candidate() {
    assert_eq!(eden("v0.2.1"), eden("0.2.1"), "a leading v is a tag's");
    for text in [
        "",
        "0.2",
        "0.2.1.1",
        "0.2.1-beta",
        "0.2.1-rc",
        "0.0.4-rc2.test",
        "v",
    ] {
        assert_eq!(VersionScheme::DottedRc.parse(text), None, "{text:?}");
    }
}

#[test]
fn ranges_overlap_when_they_share_a_version_and_not_when_they_only_touch() {
    let a = range(Some("1"), Some("2"));
    assert!(!a.overlaps(&range(Some("2"), Some("3"))));
    assert!(!range(Some("2"), None).overlaps(&a));
    assert!(a.overlaps(&range(Some("1.5"), Some("3"))));
    assert!(a.overlaps(&range(None, Some("1.1"))));
    assert!(a.overlaps(&range(None, None)));
    assert!(range(None, Some("2")).overlaps(&range(None, Some("1"))));
}

#[test]
fn a_version_is_written_back_as_its_scheme_reads_it() {
    let round =
        |scheme: VersionScheme, text: &str| scheme.format(&scheme.parse(text).expect("a version"));
    assert_eq!(round(VersionScheme::Dotted, "2.6.1"), "2.6.1");
    assert_eq!(round(VersionScheme::Dotted, "2.6.0"), "2.6");
    assert_eq!(round(VersionScheme::Dotted, "0.0"), "0");
    assert_eq!(round(VersionScheme::DottedRc, "v0.2.1"), "0.2.1");
    assert_eq!(round(VersionScheme::DottedRc, "0.0.4-rc3"), "0.0.4-rc3");
    assert_eq!(round(VersionScheme::DottedRc, "0.0.0"), "0.0.0");
}
