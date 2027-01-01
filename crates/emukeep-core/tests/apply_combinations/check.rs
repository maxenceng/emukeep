use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use crate::judge::{Increments, Step, judge_fresh, judge_step};
use crate::model::{Set, Target};
use crate::state::{self, Doc, Snapshot};
use crate::world::{Ended, World};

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
    pub cases: BTreeMap<Case, Vec<String>>,
    pub applies: usize,
}

struct Fresh {
    state: Snapshot,
    doc: Doc,
    problems: Vec<String>,
    ok: bool,
}

type Key = (Set, usize);

fn key(target: &Target, set: Set, pads: usize) -> Key {
    (set, if target.takes_pads(set) { pads } else { 1 })
}

fn spread<'a, T: Sync, R: Send>(
    worlds: &mut [World<'a>],
    items: &[T],
    work: impl Fn(&mut World<'a>, &T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = thread::scope(|scope| {
        let spawned: Vec<_> = worlds
            .iter_mut()
            .map(|world| {
                let (next, work) = (&next, &work);
                scope.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(at) else {
                            break;
                        };
                        done.push((at, work(world, item)));
                    }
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

fn increments(target: &Target, fresh: &BTreeMap<Key, Fresh>) -> Increments {
    (0..target.kinds.len())
        .flat_map(|bit| [1, 2].map(|pads| (bit, pads)))
        .filter_map(|(bit, pads)| {
            let alone = target.closure(1 << bit);
            let without = alone & !(1 << bit);
            let alone = fresh.get(&key(target, alone, pads))?;
            let without = fresh.get(&key(target, without, pads))?;
            let added = (alone.ok && without.ok).then(|| state::diff(&without.doc, &alone.doc));
            Some(((bit, pads), added))
        })
        .collect()
}

pub fn workers(limit: Option<&str>, available: usize) -> usize {
    limit
        .and_then(|limit| limit.parse().ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(available)
}

pub fn run(target: &Target) -> Run {
    let combinations = target.combinations();
    let keys: Vec<Key> = [1, 2]
        .into_iter()
        .flat_map(|pads| {
            combinations
                .iter()
                .copied()
                .filter(move |set| pads == 1 || target.takes_pads(*set))
                .map(move |set| (set, pads))
        })
        .collect();
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let limit = std::env::var("RUST_TEST_THREADS").ok();
    let available = thread::available_parallelism().map_or(1, usize::from);
    let workers = workers(limit.as_deref(), available);
    let mut worlds: Vec<World<'_>> = (0..workers.min(keys.len()))
        .map(|_| World::new(target))
        .collect();
    let original = worlds[0].original.clone();
    let before = state::read(&original);
    let states = spread(&mut worlds, &keys, |world, &(set, pads)| {
        world.restore(&world.original.clone());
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
    let increments = increments(target, &fresh);
    let judged = spread(&mut worlds, &keys, |world, &(from, pads)| {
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
            judge_fresh(
                target,
                (from, pads),
                &before,
                &start.doc,
                &increments,
                &mut problems,
            );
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
                let step = Step {
                    from,
                    to,
                    pads,
                    before: &before,
                    held: &start.state,
                    wanted: &wanted.state,
                    after: world.now(),
                };
                judge_step(target, &step, &mut problems);
            }
            cases.push((case(Some(from), to, None), problems));
        }
        for refusal in &target.refusals {
            let clashes = refusal.without.iter().any(|name| target.has(from, name));
            if clashes || !refusal.needs.iter().all(|name| target.has(from, name)) {
                continue;
            }
            let mut problems = Vec::new();
            let original = world.original.clone();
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
        applies: worlds.iter().map(|world| world.applies).sum(),
    }
}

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
