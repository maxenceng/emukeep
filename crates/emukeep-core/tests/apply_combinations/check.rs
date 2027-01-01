//! Running a target's combinations and single steps, and judging each apply. What is expected of
//! a combination is composed from what each of its kinds writes alone, in the order the table lists
//! them, and the probes say which value wins where two kinds meet.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::model::{Set, Target};
use crate::state::{self, At, Diff, Doc, Snapshot};
use crate::world::{Ended, World};

/// One apply the run judged: a combination applied to the untouched home (`from` is `None`), a
/// step from the state one combination left, or a forbidden combination.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Case {
    pub pads: usize,
    pub from: Option<Vec<&'static str>>,
    pub to: Vec<&'static str>,
    pub forbidden: Option<&'static str>,
}

impl std::fmt::Display for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} pad(s): ", self.pads)?;
        if let Some(from) = &self.from {
            write!(f, "{{{}}} -> ", from.join(", "))?;
        }
        write!(f, "{{{}}}", self.to.join(", "))?;
        if let Some(name) = self.forbidden {
            write!(f, " with forbidden `{name}`")?;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Run {
    /// Every case judged, with what is wrong with it.
    pub cases: BTreeMap<Case, Vec<String>>,
    pub applies: usize,
}

/// A combination applied to the untouched home.
struct Fresh {
    state: Snapshot,
    doc: Doc,
    problems: Vec<String>,
    ok: bool,
}

/// A combination and the pads connected: 2 only for one the second pad is run for.
type Key = (Set, usize);

fn key(target: &Target, set: Set, pads: usize) -> Key {
    (set, if target.takes_pads(set) { pads } else { 1 })
}

/// `work` on each of `items`, spread over as many workers as the machine runs at once, each with
/// a home of its own.
fn spread<T: Sync, R: Send>(
    target: &Target,
    applies: &AtomicUsize,
    items: &[T],
    work: impl Fn(&mut World<'_>, &T) -> R + Sync,
) -> Vec<R> {
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = thread::scope(|scope| {
        let spawned: Vec<_> = (0..workers.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut world = World::new(target);
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(at) else {
                            break;
                        };
                        done.push((at, work(&mut world, item)));
                    }
                    applies.fetch_add(world.applies, Ordering::Relaxed);
                    done
                })
            })
            .collect();
        spawned
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker"))
            .collect()
    });
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, result)| result).collect()
}

pub fn run(target: &Target) -> Run {
    let applies = AtomicUsize::new(0);
    let original = World::new(target).original.clone();
    let before = state::read(&original);
    let keys: Vec<Key> = [1, 2]
        .into_iter()
        .flat_map(|pads| {
            target
                .combinations()
                .into_iter()
                .filter(move |set| pads == 1 || target.takes_pads(*set))
                .map(move |set| (set, pads))
        })
        .collect();
    let states = spread(target, &applies, &keys, |world, &(set, pads)| {
        world.restore(&original);
        let mut problems = Vec::new();
        let ok = applied(world, set, pads, None, &mut problems);
        let state = world.now().clone();
        let doc = state::read(&state);
        Fresh {
            state,
            doc,
            problems,
            ok,
        }
    });
    let fresh: BTreeMap<Key, Fresh> = keys.iter().copied().zip(states).collect();
    let judged = spread(target, &applies, &keys, |world, &(from, pads)| {
        let mut cases = Vec::new();
        let start = &fresh[&(from, pads)];
        let case = |from: Option<Set>, to: Set, forbidden| Case {
            pads,
            from: from.map(|set| target.names(set)),
            to: target.names(to),
            forbidden,
        };
        let mut problems = start.problems.clone();
        if start.ok {
            judge_fresh(target, (from, pads), &before, &fresh, &mut problems);
        }
        cases.push((case(None, from, None), problems));
        if !start.ok {
            return cases;
        }
        for bit in 0..target.kinds.len() {
            let to = from ^ (1 << bit);
            if target.closure(to) != to {
                continue;
            }
            let wanted = &fresh[&key(target, to, pads)];
            world.restore(&start.state);
            let mut problems = Vec::new();
            if applied(world, to, pads, Some(&wanted.state), &mut problems) && wanted.ok {
                let states = (start, wanted);
                judge_step(
                    target,
                    (from, to),
                    &before,
                    states,
                    world.now(),
                    &mut problems,
                );
            }
            cases.push((case(Some(from), to, None), problems));
        }
        for refusal in &target.refusals {
            let clashes = refusal.without.iter().any(|name| target.has(from, name));
            if clashes || !refusal.needs.iter().all(|name| target.has(from, name)) {
                continue;
            }
            // Refused on a home an apply has written, and on the untouched one.
            let mut problems = Vec::new();
            for state in [&start.state, &original] {
                world.restore(state);
                match world.apply(from, pads, &refusal.lines) {
                    Ended::Refused(reason) if reason.contains(refusal.says) => {
                        let written = state::differing(state, world.now());
                        if !written.is_empty() {
                            problems.push(format!("a refused apply wrote {written:?}"));
                        }
                    }
                    other => {
                        let other = match other {
                            Ended::Refused(reason) => format!("refused with {reason}"),
                            Ended::Written | Ended::Unchanged => "not refused".to_owned(),
                        };
                        problems.push(format!("expected `{}`: {other}", refusal.says));
                        break;
                    }
                }
            }
            cases.push((case(None, from, Some(refusal.name)), problems));
        }
        cases
    });
    Run {
        cases: judged.into_iter().flatten().collect(),
        applies: applies.into_inner(),
    }
}

/// Applies `set` to the home as it is, then again: it must succeed, and the second time report
/// unchanged and change no byte. The home is left as the first apply left it. `false` when the
/// first did not succeed. A home the first apply leaves as `verified`, which this intent has been
/// applied to again already, is not applied to a second time.
fn applied(
    world: &mut World<'_>,
    set: Set,
    pads: usize,
    verified: Option<&Snapshot>,
    problems: &mut Vec<String>,
) -> bool {
    let before = world.now().clone();
    let first = world.apply(set, pads, &[]);
    let after = world.now().clone();
    match first {
        Ended::Refused(reason) => {
            problems.push(format!("apply did not succeed: {reason}"));
            return false;
        }
        Ended::Unchanged if before != after => problems.push(format!(
            "apply reported unchanged and changed {:?}",
            state::differing(&before, &after)
        )),
        Ended::Written if before == after => {
            problems.push("apply reported written and changed no file".to_owned());
        }
        Ended::Written | Ended::Unchanged => {}
    }
    if verified == Some(&after) {
        return true;
    }
    match world.apply(set, pads, &[]) {
        Ended::Unchanged => {}
        other => problems.push(format!("the second apply was not unchanged: {other:?}")),
    }
    let changed = state::differing(&after, world.now());
    if !changed.is_empty() {
        problems.push(format!("the second apply changed {changed:?}"));
        world.restore(&after);
    }
    true
}

fn owned(target: &Target, set: Set, at: &At) -> bool {
    target.names(set).iter().any(|name| {
        target.kinds[target.index(name)]
            .owns
            .iter()
            .any(|(file, key)| matches(file, &at.0) && (at.1.is_empty() || matches(key, &at.1)))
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
            (0..=rest.len())
                .filter(|at| rest.is_char_boundary(*at))
                .any(|at| matches(tail, &rest[at..]))
        }
    }
}

fn judge_fresh(
    target: &Target,
    (set, pads): Key,
    before: &Doc,
    fresh: &BTreeMap<Key, Fresh>,
    problems: &mut Vec<String>,
) {
    let doc = &fresh[&(set, pads)].doc;
    let probes = target.probes_of(set, pads);
    for probe in &probes {
        let found = doc.get(&(probe.file.clone(), probe.key.clone()));
        if found != probe.want.as_ref() {
            problems.push(format!(
                "{} {} is {found:?}, not {:?}",
                probe.file, probe.key, probe.want
            ));
        }
    }
    for at in state::diff(before, doc).keys() {
        if !owned(target, set, at) {
            problems.push(format!(
                "a stray change to {} {}: {:?} became {:?}",
                at.0,
                at.1,
                before.get(at),
                doc.get(at)
            ));
        }
    }
    // What each kind adds to the kinds it requires, laid over the untouched home.
    let mut composed = before.clone();
    for bit in 0..target.kinds.len() {
        if set & (1 << bit) == 0 {
            continue;
        }
        let alone = target.closure(1 << bit);
        let without = alone & !(1 << bit);
        let (alone, without) = (
            &fresh[&key(target, alone, pads)],
            &fresh[&key(target, without, pads)],
        );
        if !(alone.ok && without.ok) {
            // The kind alone is a failing case of its own.
            return;
        }
        let added: Diff = state::diff(&without.doc, &alone.doc);
        state::overlay(&mut composed, &added);
    }
    let decided: BTreeSet<At> = probes
        .iter()
        .map(|probe| (probe.file.clone(), probe.key.clone()))
        .collect();
    for at in state::diff(&composed, doc).keys() {
        if !decided.contains(at) {
            problems.push(format!(
                "{} {} is {:?} together, and {:?} from its kinds one at a time",
                at.0,
                at.1,
                doc.get(at),
                composed.get(at)
            ));
        }
    }
}

/// After a step from the state `start` to the intent `wanted` was applied for: what it writes on
/// the untouched home is in the files, and every other key is as it was, so a setting taken out
/// keeps its value.
fn judge_step(
    target: &Target,
    (from, to): (Set, Set),
    before: &Doc,
    (start, wanted): (&Fresh, &Fresh),
    after: &Snapshot,
    problems: &mut Vec<String>,
) {
    let added = from & !to == 0;
    if added && *after == wanted.state {
        return;
    }
    // A file with the same bytes in all three states has nothing to judge.
    let mut names = state::differing(after, &start.state);
    names.extend(state::differing(&wanted.state, &start.state));
    let [after, held, wanted] = [after, &start.state, &wanted.state]
        .map(|state| state::read_those(state, |name| names.contains(name)));
    let keys: BTreeSet<&At> = after
        .keys()
        .chain(held.keys())
        .chain(wanted.keys())
        .collect();
    for at in keys {
        let (found, want) = (after.get(at), wanted.get(at));
        let right = if added {
            found == want
        } else if want != before.get(at) {
            found == want || (found == held.get(at) && target.keeps(at, found))
        } else {
            found == held.get(at) || (found == want && owned(target, to, at))
        };
        if !right {
            problems.push(format!(
                "{} {} is {found:?}: it held {:?}, and this intent applied alone gives {want:?}",
                at.0,
                at.1,
                held.get(at)
            ));
        }
    }
}
