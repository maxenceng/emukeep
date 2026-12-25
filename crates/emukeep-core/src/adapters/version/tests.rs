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

fn dolphin(text: &str) -> Version {
    VersionScheme::YearMonth
        .parse(text)
        .expect("a Dolphin version")
}

#[test]
fn a_hotfix_follows_its_release_and_a_dev_build_follows_every_release_of_its_month() {
    assert!(dolphin("2412") < dolphin("2503"));
    assert!(dolphin("2503") < dolphin("2503a"));
    assert!(dolphin("2503a") < dolphin("2503b"));
    assert!(
        dolphin("2503b") < dolphin("2503-1"),
        "a dev build is built from master"
    );
    assert!(
        dolphin("2503-9") < dolphin("2503-10"),
        "counts compare as numbers"
    );
    assert!(dolphin("2503-999") < dolphin("2506"));
}

#[test]
fn dolphin_versions_are_a_release_month_with_an_optional_hotfix_letter_and_dev_build_count() {
    for text in [
        "",
        "25",
        "250",
        "25090",
        "2513",
        "2500",
        "2509A",
        "2509aa",
        "2509-",
        "2509-x",
        "v2509",
        "5.0-21088",
        "2509-1-dirty",
        " 2509",
    ] {
        assert_eq!(VersionScheme::YearMonth.parse(text), None, "{text:?}");
    }
}

#[test]
fn a_dolphin_version_is_written_back_as_it_was_read() {
    let round = |text: &str| {
        VersionScheme::YearMonth.format(&VersionScheme::YearMonth.parse(text).expect("a version"))
    };
    for text in ["2509", "2503a", "2509-123", "2503b-7", "2407"] {
        assert_eq!(round(text), text);
    }
}

fn tag(text: &str) -> Version {
    VersionScheme::DottedTag
        .parse(text)
        .expect("a dotted release tag")
}

#[test]
fn a_dotted_release_tag_parses_with_or_without_its_v() {
    assert_eq!(tag("v2.9.219"), tag("2.9.219"));
    assert!(tag("v2.9.219") < tag("v2.10"), "numbers compare as numbers");
    assert!(tag("v1.7.5816") < tag("v2.0.0"));
    assert_eq!(
        tag("v2.6.0"),
        tag("2.6"),
        "trailing zeros are not a difference"
    );
}

#[test]
fn a_dotted_release_tag_is_still_dotted_numbers_and_nothing_else() {
    for text in ["", "v", "vv2.0", "V2.0", "v2.0-rc1", "2..0", "v2.x", " 2.0"] {
        assert_eq!(VersionScheme::DottedTag.parse(text), None, "{text:?}");
    }
}

#[test]
fn a_dotted_release_tag_is_written_without_its_v() {
    assert_eq!(VersionScheme::DottedTag.format(&tag("v2.9.219")), "2.9.219");
}

fn build(text: &str) -> Version {
    VersionScheme::CommitsSinceTag
        .parse(text)
        .expect("a DuckStation version")
}

#[test]
fn a_build_of_commits_since_the_tag_parses_as_a_tag_a_describe_or_with_a_leading_v() {
    assert_eq!(build("0.1-13119-g77844bb79"), build("0.1-13119"));
    assert_eq!(build("v0.1-12640"), build("0.1-12640"));
}

#[test]
fn builds_order_by_their_commit_count_as_a_number() {
    assert!(build("0.1-999") < build("0.1-8722"));
    assert!(build("0.1-8721") < build("0.1-8722"));
    assert!(build("v0.1-12640") < build("0.1-13119-g77844bb79"));
}

#[test]
fn a_build_that_is_not_a_tag_a_count_and_an_optional_hash_is_not_a_version() {
    for text in [
        "",
        "0.1",
        "0.1-",
        "0.1-x",
        "0.1-13119-",
        "0.1-13119-77844bb79",
        "0.1-13119-gZZZ",
        "0.1-13119-g",
        "0.1-13119-dirty",
        "vv0.1-1",
        " 0.1-1",
        "2.9.219",
    ] {
        assert_eq!(VersionScheme::CommitsSinceTag.parse(text), None, "{text:?}");
    }
}

#[test]
fn a_build_is_written_as_its_tag_and_count_without_the_hash_or_the_v() {
    let format = |text: &str| VersionScheme::CommitsSinceTag.format(&build(text));
    assert_eq!(format("0.1-13119-g77844bb79"), "0.1-13119");
    assert_eq!(format("v0.1-12640"), "0.1-12640");
}

fn numbered(text: &str) -> Version {
    VersionScheme::NumberedBuild
        .parse(text)
        .expect("an RPCS3 version")
}

#[test]
fn a_numbered_build_parses_with_or_without_its_commit() {
    assert_eq!(numbered("0.0.42-19759-ffc50905"), numbered("0.0.42-19759"));
}

#[test]
fn numbered_builds_order_by_their_build_number_whatever_the_release_says() {
    assert!(numbered("0.0.39-18648") < numbered("0.0.40-19185"));
    assert!(numbered("0.0.40-19184") < numbered("0.0.40-19185"));
    assert!(numbered("0.0.40-999") < numbered("0.0.39-18648"));
}

#[test]
fn a_numbered_build_that_is_not_a_release_a_number_and_an_optional_commit_is_not_a_version() {
    for text in [
        "",
        "0.0.42",
        "0.0.42-",
        "0.0.42-x",
        "0.0.42-19759-",
        "0.0.42-19759-xyz",
        "0.0.42-19759-ffc50905-dirty",
        "v0.0.42-19759",
        "-19759",
        " 0.0.42-1",
    ] {
        assert_eq!(VersionScheme::NumberedBuild.parse(text), None, "{text:?}");
    }
}

#[test]
fn a_numbered_build_is_written_as_its_release_and_number_without_the_commit() {
    let format = |text: &str| VersionScheme::NumberedBuild.format(&numbered(text));
    assert_eq!(format("0.0.42-19759-ffc50905"), "0.0.42-19759");
}
