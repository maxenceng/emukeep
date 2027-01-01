//! That no target and no kind of setting is left out. The targets are the registry's and the
//! README's rows (a generic target has no adapter of its own, so only the README says it is one of
//! v1). What a target supports is asked of its catalog and adapter, and for content by applying a
//! name that is not there and reading why it was refused.
//!
//! Nothing can say which of a target's keys are plug keys, which an adapter leaves out of what its
//! layout writes, so the targets that have some are listed here. Nothing says a key can be unset
//! either: a target that takes native entries needs an `unset` kind, or a refusal of one. Nor can
//! an adapter be asked which of its keys a combination would make two kinds share.

use std::collections::BTreeSet;

use emukeep_core::adapters::{AdapterRegistry, GameSettings};
use emukeep_core::intent::{
    AdapterKind, NativeKey, Target as Declared, TargetCatalog as _, TargetKind,
};

use crate::model::{Tag, Target};
use crate::targets::line;
use crate::world::{Ended, World};

/// The targets with a plug key, as the glossary lists them.
const PLUG_KEYS: [&str; 3] = ["dolphin", "pcsx2", "duckstation"];

const README: &str = include_str!("../../../../README.md");

/// What a refusal of content says when the target has no such thing. Any other answer, a success
/// included, counts as support, so a reason missing here asks for a case rather than hiding one.
const NO_SUCH_CONTENT: [&str; 9] = [
    "without a game is not supported",
    "placing content is not supported",
    "a mod or a cheat belongs to a game's title id",
    "graphic packs are global",
    "matches every patch by the serial of a game",
    "has nothing to turn on by name",
    "needs a named adapter",
    "has no per-game entries",
    "which only takes files it places",
];

/// The first cell of each row of the README's table headed `first`, as the intent names it.
fn rows(first: &str) -> impl Iterator<Item = String> {
    README
        .lines()
        .skip_while(move |line| !line.starts_with(&format!("| {first} |")))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| line.split('|').nth(1))
        .map(|cell| cell.trim().replace('-', "").to_lowercase())
}

pub fn missing_targets(tables: &[Target]) -> Vec<String> {
    let v1: BTreeSet<String> = AdapterRegistry::named_targets()
        .map(str::to_owned)
        .chain(rows("Emulator"))
        .chain(rows("Frontend"))
        .collect();
    v1.into_iter()
        .filter(|name| !tables.iter().any(|table| table.name == name))
        .map(|name| format!("no table for `{name}`"))
        .collect()
}

/// The layout systems `table`'s target renders that no kind of the table declares.
pub fn missing_systems(table: &Target) -> Vec<String> {
    let world = World::new(table);
    let systems = world
        .registry()
        .adapter(table.name, &Declared::bare(TargetKind::Emulator))
        .map_or(&[][..], |adapter| adapter.layout_systems());
    let declared: BTreeSet<&str> = table
        .kinds
        .iter()
        .filter(|kind| kind.tags.contains(&Tag::Layout))
        .flat_map(|kind| &kind.lines)
        .filter_map(|line| line.table.strip_prefix("layout."))
        .collect();
    systems
        .iter()
        .filter(|system| !declared.contains(*system))
        .map(|system| {
            format!(
                "`{}` renders `{system}` and has no layout of it",
                table.name
            )
        })
        .collect()
}

/// The kinds `table`'s target supports and no kind of the table has the tag of.
pub fn missing_kinds(table: &Target) -> Vec<String> {
    let has: BTreeSet<Tag> = table
        .kinds
        .iter()
        .flat_map(|kind| kind.tags.clone())
        .collect();
    let refuses_unset = table
        .refusals
        .iter()
        .flat_map(|refusal| &refusal.lines)
        .any(|line| line.line.contains("unset"));
    supported(table)
        .into_iter()
        .filter(|tag| !has.contains(tag) && !(*tag == Tag::Unset && refuses_unset))
        .map(|tag| format!("`{}` supports {tag:?} and has no case for it", table.name))
        .collect()
}

fn supported(table: &Target) -> BTreeSet<Tag> {
    let mut world = World::new(table);
    let registry = world.registry();
    let name = table.name;
    let kind = registry.kind(name);
    let adapter = registry
        .adapter(
            name,
            &Declared::bare(kind.map_or(TargetKind::Generic, TargetKind::from)),
        )
        .expect("an adapter");
    let mut found = BTreeSet::new();
    if registry.takes_native_entries(name) {
        found.extend([Tag::Native, Tag::Unset, Tag::Display]);
    }
    let per_game = match adapter.game_settings() {
        GameSettings::None => None,
        GameSettings::One(file) => Some(file),
        GameSettings::Several => Some("any"),
    };
    if let Some(file) = per_game
        && registry
            .game_key_problem(name, &NativeKey::new(file, Some("any"), "any"))
            .is_none()
    {
        found.insert(Tag::GameNative);
    }
    if !adapter.layout_systems().is_empty() {
        found.insert(Tag::Layout);
        if per_game.is_some() {
            found.insert(Tag::GameLayout);
        }
    }
    if PLUG_KEYS.contains(&name) {
        found.insert(Tag::PlugKey);
    }
    if adapter.renders_hotkeys() {
        found.insert(Tag::Hotkeys);
    }

    // A game id of the table's, else one no target takes, whose refusal counts as support.
    let game = table
        .kinds
        .iter()
        .flat_map(|kind| &kind.lines)
        .find_map(|line| line.table.strip_prefix("game."))
        .map_or("none", |rest| rest.split('.').next().unwrap_or(rest));
    let (file, top) = if kind == Some(AdapterKind::Frontend) {
        ("emukeep.toml".to_owned(), format!("frontend.{name}"))
    } else {
        (format!("emulators/{name}.toml"), String::new())
    };
    let file: &'static str = file.leak();
    let per_game_table = format!("game.{game}");
    world.put_files("not-there/file", "");
    for (tag, at, text) in [
        (Tag::Place, &top, "place = [\"not-there\"]"),
        (Tag::Enable, &top, "enable = [\"not-there\"]"),
        (Tag::GamePlace, &per_game_table, "place = [\"not-there\"]"),
        (Tag::GameEnable, &per_game_table, "enable = [\"not-there\"]"),
    ] {
        // A frontend has no games of its own.
        if kind == Some(AdapterKind::Frontend) && matches!(tag, Tag::GamePlace | Tag::GameEnable) {
            continue;
        }
        let original = world.original.clone();
        world.restore(&original);
        let ended = world.apply(0, 1, &[line(file, at, text)]);
        let none = matches!(&ended, Ended::Refused(reason)
            if NO_SUCH_CONTENT.iter().any(|says| reason.contains(says)));
        if !none {
            found.insert(tag);
        }
    }
    found
}
