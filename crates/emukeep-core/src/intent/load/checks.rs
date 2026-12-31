//! Checks across files, run once every file has been read.

use std::collections::BTreeMap;

use super::super::catalog::SemanticEntry;
use super::super::model::{Content, NativeKey, Scope, TargetKind};
use super::super::problem::{Place, Problem};
use super::Loader;

impl Loader<'_> {
    pub(super) fn check_generic_files(&mut self) {
        let mut found = Vec::new();
        for entry in &self.entries {
            if let Some(target) = self.targets.get(&entry.target)
                && (target.kind == TargetKind::Generic
                    || self.catalog.declares_paths(&entry.target))
                && !target.paths.contains_key(&entry.key.file)
                && !self
                    .broken_paths
                    .contains(&(entry.target.clone(), entry.key.file.clone()))
            {
                found.push((
                    entry.at.clone(),
                    format!(
                        "`{}` is not a file of `{}`: declare it in its [paths]",
                        entry.key.file, entry.target
                    ),
                ));
            }
        }
        for (at, message) in found {
            self.problem(at, message);
        }
    }

    /// A generic target places files only into a folder it declares.
    pub(super) fn check_generic_content_dirs(&mut self) {
        let mut found = Vec::new();
        for item in &self.content {
            if let Content::Place(path) = &item.content
                && let Some(target) = self.targets.get(&item.target)
                && target.kind == TargetKind::Generic
                && target.content_dir.is_none()
            {
                found.push((
                    item.at.clone(),
                    format!(
                        "`place` of `{}` needs a `content_dir`: declare the folder `{}` reads content from",
                        path.display(),
                        item.target
                    ),
                ));
            }
        }
        for (at, message) in found {
            self.problem(at, message);
        }
    }

    /// A layout is refused when none of the intent's targets renders its system: nothing would
    /// write it. An emulator file that did not parse or was refused counts as declared, so its own
    /// problem is not echoed here.
    pub(super) fn check_layout_renderers(&mut self) {
        let mut found = Vec::new();
        for layout in &self.layouts {
            let Some(renderers) = self.catalog.layout_renderers(&layout.system) else {
                continue;
            };
            let in_intent = renderers.iter().any(|target| {
                self.targets.contains_key(target.as_str())
                    || self.broken_targets.contains(target.as_str())
            });
            if in_intent {
                continue;
            }
            let message = if renderers.is_empty() {
                format!(
                    "no emulator emukeep knows renders layout `{}`",
                    layout.system
                )
            } else {
                format!(
                    "no emulator in the intent renders layout `{}`: add a file under emulators/ \
                     for {}",
                    layout.system,
                    renderers.join(" or ")
                )
            };
            found.push((layout.at.clone(), message));
        }
        for (at, message) in found {
            self.problem(at, message);
        }
    }

    pub(super) fn check_default_profile(&mut self) {
        if let Some(first) = self.profiles.first()
            && !self
                .profiles
                .iter()
                .any(|p| p.name == super::super::model::DEFAULT_PROFILE)
        {
            let at = first.at.clone();
            self.problem(at, "display profiles are defined but none is named `default`, which is used when none matches");
        }
    }

    pub(super) fn check_global_vs_profile(&mut self) {
        let globals: BTreeMap<(&str, &NativeKey), &Place> = self
            .entries
            .iter()
            .filter(|e| e.scope == Scope::Global)
            .map(|e| ((e.target.as_str(), &e.key), &e.at))
            .collect();
        let mut found = Vec::new();
        for entry in &self.entries {
            if let Scope::Profile(_) = entry.scope
                && let Some(global) = globals.get(&(entry.target.as_str(), &entry.key))
            {
                found.push(Problem {
                    at: entry.at.clone(),
                    message: format!(
                        "`{}` of `{}` is set {} and globally: a key set in a profile may not also be set globally",
                        entry.key, entry.target, entry.scope
                    ),
                    also: Some((*global).clone()),
                });
            }
        }
        self.problems.extend(found);
    }

    pub(super) fn check_native_vs_semantic(&mut self) {
        let semantic: Vec<(SemanticEntry<'_>, String, &Place)> = self
            .profiles
            .iter()
            .map(|p| {
                (
                    SemanticEntry::Profile(p),
                    format!("display profile `{}`", p.name),
                    &p.at,
                )
            })
            .chain(self.layouts.iter().map(|l| {
                (
                    SemanticEntry::Layout(l),
                    format!("layout `{}`", l.system),
                    &l.at,
                )
            }))
            .collect();
        let mut written: BTreeMap<&str, Vec<(NativeKey, &str, &Place)>> = BTreeMap::new();
        let mut found = Vec::new();
        for entry in &self.entries {
            // Per-game entries override semantic ones, as they override global ones.
            if matches!(entry.scope, Scope::Game { .. }) {
                continue;
            }
            // Every profile's semantic keys count, not only the entry's own profile's:
            // one owner per key, even across profiles that never apply together.
            let keys = written.entry(entry.target.as_str()).or_insert_with(|| {
                semantic
                    .iter()
                    .flat_map(|(sem, name, at)| {
                        self.catalog
                            .semantic_keys(&entry.target, *sem)
                            .into_iter()
                            .map(move |key| (key, name.as_str(), *at))
                    })
                    .collect()
            });
            for (key, name, at) in keys.iter() {
                if *key == entry.key {
                    found.push(Problem {
                        at: entry.at.clone(),
                        message: format!(
                            "`{}` of `{}` is set {} and also written by {name}: keep one of the two",
                            entry.key, entry.target, entry.scope
                        ),
                        also: Some((*at).clone()),
                    });
                }
            }
        }
        self.problems.extend(found);
    }

    /// A native entry on a key enabling rewrites, in an intent that enables content for the same
    /// target, is two inputs for one setting: keep one. Without an enabling, the native entry is
    /// the only way to set the key and is kept.
    pub(super) fn check_native_vs_enabling(&mut self) {
        let mut found = Vec::new();
        for entry in &self.entries {
            if matches!(entry.scope, Scope::Game { .. })
                || !self.catalog.enabling_owns(&entry.target, &entry.key)
            {
                continue;
            }
            let enabling = self.content.iter().find(|content| {
                content.target == entry.target && matches!(content.content, Content::Enable(_))
            });
            if let Some(enabling) = enabling {
                found.push(Problem {
                    at: entry.at.clone(),
                    message: format!(
                        "`{}` of `{}` is set {} and also rewritten by enabling content: keep one of the two",
                        entry.key, entry.target, entry.scope
                    ),
                    also: Some(enabling.at.clone()),
                });
            }
        }
        self.problems.extend(found);
    }

    /// An `enable` that chooses a preset category a display profile chooses too is two inputs for
    /// one preset: keep one. Categories are told apart by case, as a pack's author may not.
    pub(super) fn check_presets_vs_profiles(&mut self) {
        let mut found = Vec::new();
        for content in &self.content {
            let Content::Enable(enabling) = &content.content else {
                continue;
            };
            for profile in &self.profiles {
                let owned = self
                    .catalog
                    .semantic_presets(&content.target, SemanticEntry::Profile(profile));
                for category in enabling.presets.keys() {
                    if owned.iter().any(|own| own.eq_ignore_ascii_case(category)) {
                        found.push(Problem {
                            at: content.at.clone(),
                            message: format!(
                                "`{}` of `{}` chooses the `{category}` preset, which display profile `{}` chooses too: keep one of the two",
                                enabling.name, content.target, profile.name
                            ),
                            also: Some(profile.at.clone()),
                        });
                    }
                }
            }
        }
        self.problems.extend(found);
    }

    /// A key and the twin a write to it is copied to are two inputs for one setting: keep one.
    pub(super) fn check_mirrored_pairs(&mut self) {
        let mut found = Vec::new();
        for entry in &self.entries {
            let twin = match self.catalog.twin(&entry.target, &entry.key) {
                Ok(Some(twin)) => twin,
                Ok(None) => continue,
                Err(message) => {
                    found.push(Problem {
                        at: entry.at.clone(),
                        message,
                        also: None,
                    });
                    continue;
                }
            };
            for other in &self.entries {
                if other.target == entry.target && other.key == twin {
                    found.push(Problem {
                        at: other.at.clone(),
                        message: format!(
                            "`{}` of `{}` is written with `{}`, which the intent sets too: keep one of the two",
                            twin, entry.target, entry.key
                        ),
                        also: Some(entry.at.clone()),
                    });
                }
            }
        }
        self.problems.extend(found);
    }
}
