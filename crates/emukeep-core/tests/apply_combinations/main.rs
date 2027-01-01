//! `apply` across every combination of the kinds of settings of every v1 target, and each single
//! step between them: a setting added to a combination, and one taken out of it.
//!
//! Each target has a table in `targets/`. A case that fails because of a defect not yet fixed is
//! listed in `known.rs`, which fails the test as much when a listed case passes.

#[path = "../support/mod.rs"]
mod support;

mod check;
mod complete;
mod judge;
mod known;
mod model;
mod selftest;
mod state;
mod targets;
mod world;

/// One test for each target, so that libtest runs them beside each other.
macro_rules! targets {
    ($($name:ident),* $(,)?) => {
        const TESTED: &[&str] = &[$(stringify!($name)),*];

        $(
            #[test]
            fn $name() {
                combinations_of(stringify!($name));
            }
        )*
    };
}

targets!(
    cemu,
    eden,
    dolphin,
    retroarch,
    azahar,
    pcsx2,
    duckstation,
    ryubing,
    rpcs3,
    shadps4,
    ppsspp,
    primehack,
    emudeck,
    esde,
);

fn combinations_of(name: &str) {
    let target = targets::all()
        .into_iter()
        .find(|target| target.name == name)
        .unwrap_or_else(|| panic!("no table for {name}"));
    let run = check::run(&target);
    println!(
        "{name}: {} cases, {} failing and listed or not, {} applies",
        run.cases.len(),
        run.cases.values().filter(|found| !found.is_empty()).count(),
        run.applies
    );
    let wrong = known::verdict(name, &run, known::ALL);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_v1_target_has_a_table_and_a_test() {
    let tables = targets::all();
    let missing = complete::missing_targets(&tables);
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    let names: Vec<_> = tables.iter().map(|table| table.name).collect();
    assert_eq!(names, TESTED);
}

#[test]
fn every_kind_an_adapter_supports_has_a_case() {
    let missing: Vec<_> = targets::all()
        .iter()
        .flat_map(|table| {
            let mut missing = complete::missing_kinds(table);
            missing.extend(complete::missing_systems(table));
            missing
        })
        .collect();
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
