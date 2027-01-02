use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Set, Target};
use crate::state::{self, At, Diff, Doc, Snapshot};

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

pub struct Step<'a> {
    pub from: Set,
    pub to: Set,
    pub pads: usize,
    pub before: &'a Doc,
    pub held: &'a Snapshot,
    pub wanted: &'a Snapshot,
    pub after: &'a Snapshot,
}

pub fn judge_step(target: &Target, step: &Step<'_>, problems: &mut Vec<String>) {
    let added = step.from & !step.to == 0;
    if added && step.after == step.wanted {
        return;
    }
    let mut names = state::differing(step.after, step.held);
    names.extend(state::differing(step.wanted, step.held));
    let read = |state: &Snapshot| {
        let mut judged = state.clone();
        judged.retain(|name, _| names.contains(name));
        state::read(&judged)
    };
    let [after, held, wanted] = [step.after, step.held, step.wanted].map(read);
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
        let right = if added || target.undoes(step.from & !step.to, at) {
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
