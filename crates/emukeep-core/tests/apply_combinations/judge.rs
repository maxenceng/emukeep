//! What is wrong with an apply's files: a combination on the untouched home, judged against the
//! expected values and against what its kinds write one at a time, and a step from one combination to
//! another.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Set, Target};
use crate::state::{self, At, Diff, Doc, Snapshot};

/// What each kind writes beside the kinds it requires, by the kind's place and the pads; `None`
/// when one of the two combinations did not apply, which is a failing case of its own.
pub type Increments = BTreeMap<(usize, usize), Option<Diff>>;

fn owned(target: &Target, set: Set, at: &At) -> bool {
    target.names(set).iter().any(|name| {
        target.kinds[target.index(name)]
            .owns
            .iter()
            .any(|(file, key)| {
                matches(file, &at.0)
                    && (at.1.is_empty() || at.1 == state::ENDS || matches(key, &at.1))
            })
    })
}

/// Whether `text` is `pattern`, where `*` is any text.
pub fn matches(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            let Some(rest) = text.strip_prefix(head) else {
                return false;
            };
            if !tail.contains('*') {
                return rest.ends_with(tail);
            }
            (0..=rest.len())
                .filter(|at| rest.is_char_boundary(*at))
                .any(|at| matches(tail, &rest[at..]))
        }
    }
}

pub fn judge_fresh(
    target: &Target,
    (set, pads): (Set, usize),
    before: &Doc,
    doc: &Doc,
    increments: &Increments,
    problems: &mut Vec<String>,
) {
    let expected = target.expected_of(set, pads);
    for wanted in &expected {
        let found = state::value(doc, &(wanted.file.clone(), wanted.key.clone()));
        if !wanted.holds(found) {
            problems.push(format!(
                "{} {} is {found:?}, not {:?}",
                wanted.file, wanted.key, wanted.want
            ));
        }
    }
    let changed = state::diff(before, doc);
    for (at, value) in &changed {
        // No kind may change how a file that has lines ends them.
        if at.1 == state::ENDS && state::value(before, at).is_some() && value.is_some() {
            problems.push(format!("the line ends of {} became {value:?}", at.0));
        }
        if !owned(target, set, at) {
            problems.push(format!(
                "a stray change to {} {}: {:?} became {value:?}",
                at.0,
                at.1,
                state::value(before, at),
            ));
        }
    }
    // What the kinds write one at a time, over the untouched home: a later kind's over an
    // earlier's.
    let mut composed: BTreeMap<&At, Option<&Vec<String>>> = BTreeMap::new();
    for bit in 0..target.kinds.len() {
        if set & (1 << bit) == 0 {
            continue;
        }
        let Some(added) = &increments[&(bit, if target.takes_pads(set) { pads } else { 1 })] else {
            return;
        };
        composed.extend(added.iter().map(|(at, value)| (at, value.as_ref())));
    }
    let decided: BTreeSet<At> = expected
        .iter()
        .filter(|wanted| !wanted.among)
        .map(|wanted| (wanted.file.clone(), wanted.key.clone()))
        .collect();
    let keys: BTreeSet<&At> = changed.keys().chain(composed.keys().copied()).collect();
    for at in keys {
        let want = composed
            .get(at)
            .copied()
            .unwrap_or_else(|| state::value(before, at));
        let found = state::value(doc, at);
        if found != want && !decided.contains(at) {
            problems.push(format!(
                "{} {} is {found:?} together, and {want:?} from its kinds one at a time",
                at.0, at.1,
            ));
        }
    }
}

/// One step: the intent of `to` applied on the home the intent of `from` left.
pub struct Step<'a> {
    pub from: Set,
    pub to: Set,
    pub pads: usize,
    /// The untouched home.
    pub before: &'a Doc,
    /// The home as `from` left it.
    pub held: &'a Snapshot,
    /// The home `to` leaves when applied to the untouched one.
    pub wanted: &'a Snapshot,
    /// The home after the step.
    pub after: &'a Snapshot,
}

/// After a step: what `to` writes on the untouched home is in the files, and every other key is as
/// it was, so a setting taken out keeps its value. A key that the untouched home's value is wanted
/// of may hold that value again only when a kind that stays is expected to write it there.
pub fn judge_step(target: &Target, step: &Step<'_>, problems: &mut Vec<String>) {
    let added = step.from & !step.to == 0;
    if added && step.after == step.wanted {
        return;
    }
    // A file with the same contents in all three states has nothing to judge.
    let mut names = state::differing(step.after, step.held);
    names.extend(state::differing(step.wanted, step.held));
    let read = |state: &Snapshot| {
        let mut judged = state.clone();
        judged.retain(|name, _| names.contains(name));
        state::read(&judged)
    };
    let [after, held, wanted] = [step.after, step.held, step.wanted].map(read);
    // `after` against `held` and against `wanted` has every key that can be wrong.
    let keys: BTreeSet<At> = state::diff(&held, &after)
        .into_keys()
        .chain(state::diff(&wanted, &after).into_keys())
        .collect();
    let rewritten: BTreeSet<At> = target
        .expected_of(step.to, step.pads)
        .into_iter()
        .map(|wanted| (wanted.file.clone(), wanted.key.clone()))
        .collect();
    for at in &keys {
        let found = state::value(&after, at);
        let want = state::value(&wanted, at);
        let was = state::value(&held, at);
        let right = if added {
            found == want
        } else if want != state::value(step.before, at) {
            found == want || (found == was && target.keeps(at, found))
        } else {
            found == was || (found == want && rewritten.contains(at))
        };
        if !right {
            problems.push(format!(
                "{} {} is {found:?}: it held {was:?}, and this intent applied alone gives {want:?}",
                at.0, at.1,
            ));
        }
    }
}
