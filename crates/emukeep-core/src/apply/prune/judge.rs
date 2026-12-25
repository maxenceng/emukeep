//! Judging one per-game file: what is redundant, what names a missing profile, and what the intent
//! pins, from what its adapter read.

use super::outcome::{FileOutcome, Missing, Redundant, Whole};
use super::pins::Pins;
use crate::adapters::{GameFile, Keys, Reading, WhenEmpty, Whole as Read};
use crate::intent::Value;

/// A file judged: what is found, and the keys to remove from it.
pub(super) struct Judged {
    pub outcome: FileOutcome,
    pub file: GameFile,
}

/// Judges `file` against what the intent pins. The keys to remove are removed from the file's
/// codec in memory; nothing is written.
pub(super) fn judge(mut file: GameFile, pins: &Pins<'_>) -> Result<Judged, String> {
    let mut outcome = FileOutcome {
        path: file.file.path.clone(),
        game: file.game.clone(),
        redundant: Vec::new(),
        missing: Vec::new(),
        whole: None,
        deleted: false,
        kept: None,
    };
    match std::mem::replace(
        &mut file.reading,
        Reading::Whole(Read::Differs(String::new())),
    ) {
        Reading::Whole(whole) => whole_file(&file, whole, pins, &mut outcome),
        Reading::Keys(keys) => keyed_file(&mut file, &keys, pins, &mut outcome)?,
    }
    Ok(Judged { outcome, file })
}

fn whole_file(file: &GameFile, whole: Read, pins: &Pins<'_>, outcome: &mut FileOutcome) {
    outcome.whole = Some(match whole {
        Read::Same { .. } if pins.reaches(file) => {
            Whole::Kept("the intent sets keys for this game, so the file is its own".to_owned())
        }
        Read::Same { as_file } => {
            outcome.deleted = true;
            Whole::Same { as_file }
        }
        Read::Differs(reason) => Whole::Kept(reason),
    });
}

fn keyed_file(
    file: &mut GameFile,
    keys: &Keys,
    pins: &Pins<'_>,
    outcome: &mut FileOutcome,
) -> Result<(), String> {
    let mut remove = Vec::new();
    for held in &keys.overrides {
        if pins.pinned(file, &held.key) {
            continue;
        }
        if let crate::adapters::Fallback::Reads(below) = &held.fallback
            && same(below, &held.value)
        {
            outcome.redundant.push(Redundant {
                key: held.key.clone(),
                value: held.value.clone(),
            });
            remove.push(held.key.clone());
        }
    }
    for reference in keys.references.iter().filter(|r| !r.exists) {
        let pinned = pins.pinned(file, &reference.key);
        outcome.missing.push(Missing {
            key: reference.key.clone(),
            profile: reference.profile.clone(),
            looked_in: reference.looked_in.clone(),
            pinned,
        });
        if !pinned {
            remove.push(reference.key.clone());
        }
    }
    if remove.is_empty() {
        return Ok(());
    }
    for key in &remove {
        file.file
            .codec
            .unset(key)
            .map_err(|err| format!("{}: {err}", file.file.path.display()))?;
    }
    if !file.file.codec.holds_settings() {
        match &keys.when_empty {
            WhenEmpty::Delete => outcome.deleted = true,
            WhenEmpty::Keep(reason) => outcome.kept = Some(reason.clone()),
        }
    }
    Ok(())
}

/// Whether two values are one: `1` and `1.0` are the same number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(i), Value::Float(f)) | (Value::Float(f), Value::Integer(i)) => {
            (*i as f64) == *f
        }
        _ => a == b,
    }
}
