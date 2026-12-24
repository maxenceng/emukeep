use super::*;

fn discs(files: &[&str]) -> Vec<Disc> {
    files.iter().map(|file| Disc::new(file)).collect()
}

fn names(set: &DiscSet) -> Vec<&str> {
    set.discs().iter().map(|disc| disc.file.as_str()).collect()
}

#[test]
fn exactly_two_discs_matching_in_every_tag_are_a_set_named_after_the_first() {
    let grouping = group(discs(&[
        "Chrono Cross (USA) (Disc 2).chd",
        "Chrono Cross (USA) (Disc 1).chd",
    ]));

    assert_eq!(grouping.uncertain, []);
    assert_eq!(grouping.sets.len(), 1);
    let set = &grouping.sets[0];
    assert_eq!(set.name(), "Chrono Cross (USA)");
    assert_eq!(
        names(set),
        [
            "Chrono Cross (USA) (Disc 1).chd",
            "Chrono Cross (USA) (Disc 2).chd"
        ]
    );
    assert_eq!(set.first().stem(), "Chrono Cross (USA) (Disc 1)");
}

#[test]
fn a_lone_first_disc_is_no_set_and_nothing_to_report() {
    let grouping = group(discs(&["Rayman (USA).chd", "Crash (USA) (Disc 1).chd"]));

    assert_eq!(grouping, Grouping::default());
}

#[test]
fn lettered_discs_number_from_a() {
    let grouping = group(discs(&["G (Japan) (Disc B).chd", "G (Japan) (Disc A).chd"]));

    assert_eq!(grouping.sets.len(), 1);
    assert_eq!(
        names(&grouping.sets[0]),
        ["G (Japan) (Disc A).chd", "G (Japan) (Disc B).chd"]
    );
}

#[test]
fn a_set_that_starts_at_disc_2_is_uncertain_for_want_of_a_first_disc() {
    let grouping = group(discs(&["G (USA) (Disc 2).chd", "G (USA) (Disc 3).chd"]));

    assert_eq!(grouping.sets, []);
    assert_eq!(grouping.uncertain.len(), 1);
    assert_eq!(grouping.uncertain[0].title, "G (USA)");
    assert_eq!(
        grouping.uncertain[0].reason,
        "there is no first disc (Disc 1)"
    );
    assert_eq!(
        grouping.uncertain[0].files,
        ["G (USA) (Disc 2).chd", "G (USA) (Disc 3).chd"]
    );
}

#[test]
fn a_gap_at_disc_2_is_uncertain_and_names_the_missing_disc() {
    let grouping = group(discs(&["G (USA) (Disc 1).chd", "G (USA) (Disc 3).chd"]));

    assert_eq!(grouping.sets, []);
    assert_eq!(grouping.uncertain[0].reason, "(Disc 2) is missing");
}

#[test]
fn a_gap_in_letters_names_the_missing_letter() {
    let grouping = group(discs(&["G (USA) (Disc A).chd", "G (USA) (Disc C).chd"]));

    assert_eq!(grouping.uncertain[0].reason, "(Disc B) is missing");
}

#[test]
fn numbers_mixed_with_letters_are_uncertain() {
    let grouping = group(discs(&["G (USA) (Disc A).chd", "G (USA) (Disc 2).chd"]));

    assert_eq!(grouping.sets, []);
    assert_eq!(
        grouping.uncertain[0].reason,
        "it mixes numbered and lettered discs"
    );
}

#[test]
fn a_disc_present_twice_is_uncertain() {
    let grouping = group(discs(&[
        "G (USA) (Disc 1).chd",
        "G (USA) (Disc 1).cue",
        "G (USA) (Disc 2).chd",
    ]));

    assert_eq!(grouping.sets, []);
    assert_eq!(grouping.uncertain[0].reason, "(Disc 1) appears twice");
}

#[test]
fn different_subtitles_make_an_uncertain_set_never_a_merge() {
    let grouping = group(discs(&[
        "Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd",
        "Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd",
    ]));

    assert_eq!(grouping.sets, []);
    assert_eq!(grouping.uncertain.len(), 1);
    let uncertain = &grouping.uncertain[0];
    assert_eq!(uncertain.title, "Armored Core - Nexus (Japan)");
    assert_eq!(uncertain.files.len(), 2);
    assert_eq!(
        uncertain.reason,
        "the discs carry different tags after the disc tag: (Disc 1) (Evolution), (Disc 2) (Revolution)"
    );
}

#[test]
fn a_tag_on_only_some_discs_is_a_difference_too() {
    let grouping = group(discs(&[
        "V (Japan) (Disc 1) (2M).chd",
        "V (Japan) (Disc 2).chd",
    ]));

    assert_eq!(grouping.sets, []);
    assert_eq!(grouping.uncertain.len(), 1);
}

#[test]
fn two_whole_editions_of_one_title_are_two_sets() {
    let grouping = group(discs(&[
        "G (USA) (Disc 1) (Rev 1).chd",
        "G (USA) (Disc 2) (Rev 1).chd",
        "G (USA) (Disc 1) (Rev 2).chd",
        "G (USA) (Disc 2) (Rev 2).chd",
    ]));

    assert_eq!(grouping.uncertain, []);
    let mut set_names: Vec<&str> = grouping.sets.iter().map(DiscSet::name).collect();
    set_names.sort_unstable();
    assert_eq!(set_names, ["G (USA) (Rev 1)", "G (USA) (Rev 2)"]);
}

#[test]
fn the_tags_before_the_disc_tag_must_match_too() {
    let grouping = group(discs(&["G (USA) (Disc 1).chd", "G (Europe) (Disc 2).chd"]));

    assert_eq!(
        grouping.sets,
        [],
        "a USA disc 1 and a Europe disc 2 are not one game"
    );
    assert_eq!(
        grouping.uncertain.len(),
        1,
        "the Europe disc 2 alone has no first disc"
    );
    assert_eq!(grouping.uncertain[0].files, ["G (Europe) (Disc 2).chd"]);
}

#[test]
fn a_set_the_intent_lists_keeps_the_order_given_and_needs_two_discs() {
    let set = DiscSet::listed("Game", discs(&["b.chd", "a.chd"])).unwrap();

    assert_eq!(names(&set), ["b.chd", "a.chd"]);
    assert_eq!(set.name(), "Game");
    assert_eq!(DiscSet::listed("Game", discs(&["a.chd"])), None);
}

#[test]
fn a_sheet_moves_with_its_tracks_and_the_playlist_lists_the_sheet() {
    let disc = Disc {
        file: "G (Disc 1).cue".to_owned(),
        tracks: vec!["G (Disc 1) (Track 1).bin".to_owned()],
    };

    assert_eq!(
        disc.files().collect::<Vec<_>>(),
        ["G (Disc 1).cue", "G (Disc 1) (Track 1).bin"]
    );
    assert_eq!(disc.stem(), "G (Disc 1)");
}
