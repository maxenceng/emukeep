//! Reading the `[multidisc.groups.<system>]` tables of `emukeep.toml`: discs the user lists as one
//! game, which `merge-discs` merges in the order listed.

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::DiscGroup;
use super::{Loader, Source};

impl Loader<'_> {
    pub(super) fn multidisc(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(table) = self.table(source, "multidisc", value) else {
            return;
        };
        for (key, groups) in table.iter() {
            match key.get_ref().as_ref() {
                "groups" => self.disc_systems(source, groups),
                other => self.problem(
                    source.place(key.span()),
                    format!("unknown key `{other}` in [multidisc]: expected groups"),
                ),
            }
        }
    }

    fn disc_systems(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(systems) = self.table(source, "multidisc.groups", value) else {
            return;
        };
        for (system, groups) in systems.iter() {
            let system = system.get_ref().to_string();
            let Some(groups) = self.table(source, &format!("multidisc.groups.{system}"), groups)
            else {
                continue;
            };
            for (name, discs) in groups.iter() {
                if let Some(group) = self.disc_group(source, &system, name, discs) {
                    self.claim_discs(&group);
                    self.disc_groups.push(group);
                }
            }
        }
    }

    fn disc_group(
        &mut self,
        source: &Source,
        system: &str,
        name: &Spanned<std::borrow::Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<DiscGroup> {
        let name_text = name.get_ref().to_string();
        let at = source.place(name.span());
        if !plain(&name_text) {
            self.problem(
                at,
                format!(
                    "`{name_text}` is not a folder name: it names `Game.m3u`, so it holds no `/`"
                ),
            );
            return None;
        }
        let DeValue::Array(items) = value.get_ref() else {
            self.problem(
                source.place(value.span()),
                format!("`{name_text}` must be a list of file names"),
            );
            return None;
        };
        let mut discs: Vec<String> = Vec::new();
        let mut ok = true;
        for item in items.iter() {
            let Some(file) = self.string(source, &name_text, item) else {
                ok = false;
                continue;
            };
            if !plain(&file) {
                self.problem(
                    source.place(item.span()),
                    format!("`{file}` is not a file name: list the files as they are in the system's folder"),
                );
                ok = false;
            } else if discs.contains(&file) {
                self.problem(
                    source.place(item.span()),
                    format!("`{name_text}` lists `{file}` twice"),
                );
                ok = false;
            } else {
                discs.push(file);
            }
        }
        if ok && discs.len() < 2 {
            self.problem(
                at,
                format!("`{name_text}` lists one disc: a set has at least two"),
            );
            return None;
        }
        ok.then(|| DiscGroup {
            system: system.to_owned(),
            name: name_text,
            discs,
            at: source.place(name.span()),
        })
    }

    /// Refuses a file a group of the same system already lists.
    fn claim_discs(&mut self, group: &DiscGroup) {
        for file in &group.discs {
            let earlier = self
                .disc_groups
                .iter()
                .find(|other| other.system == group.system && other.discs.contains(file))
                .map(|other| other.at.clone());
            if let Some(also) = earlier {
                self.problems.push(super::super::problem::Problem {
                    at: group.at.clone(),
                    message: format!(
                        "`{file}` is listed in two groups of {}: a disc belongs to one set",
                        group.system
                    ),
                    also: Some(also),
                });
            }
        }
    }
}

/// A name that is one component of a path.
fn plain(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\'])
}
