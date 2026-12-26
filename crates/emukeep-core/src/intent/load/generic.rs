//! What only a generic target declares besides its `[paths]`: the process that tells it runs
//! and the folder it reads content from, and the command that starts it.

use std::borrow::Cow;

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::{ProcessSpec, TargetKind};
use super::{Loader, Source};

impl Loader<'_> {
    /// `process` or `content_dir` of `target`, refused when a named adapter knows better.
    pub(super) fn generic_setting(
        &mut self,
        source: &Source,
        target: &str,
        (key, value): (&Spanned<Cow<'_, str>>, &Spanned<DeValue<'_>>),
    ) {
        let name = key.get_ref().to_string();
        let generic = self
            .targets
            .get(target)
            .is_some_and(|t| t.kind == TargetKind::Generic)
            || self.catalog.declares_paths(target);
        if !generic {
            self.problem(
                source.place(key.span()),
                format!(
                    "`{name}` is only for targets the generic file adapter handles: `{target}` has a named adapter, which knows its own"
                ),
            );
            return;
        }
        if name == "content_dir" {
            let dir = self.string(source, "content_dir", value).filter(|dir| {
                let rooted = dir.starts_with('/') || dir == "~" || dir.starts_with("~/");
                if !rooted {
                    self.problem(
                        source.place(value.span()),
                        format!("content_dir `{dir}` is relative: start it with `/` or `~/`"),
                    );
                }
                rooted
            });
            if let (Some(dir), Some(t)) = (dir, self.targets.get_mut(target)) {
                t.content_dir = Some(dir);
            }
        } else if name == "start" {
            self.start_command(source, target, value);
        } else if let Some(spec) = self.process(source, key, value)
            && let Some(t) = self.targets.get_mut(target)
        {
            t.process = Some(spec);
        }
    }

    fn process(
        &mut self,
        source: &Source,
        key: &Spanned<Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<ProcessSpec> {
        let table = self.table(source, "process", value)?;
        let mut spec = ProcessSpec {
            name: None,
            flatpak: None,
        };
        let mut ok = true;
        for (field, value) in table.iter() {
            match field.get_ref().as_ref() {
                "name" => {
                    spec.name = self.string(source, "name", value);
                    ok &= spec.name.is_some();
                }
                "flatpak" => {
                    spec.flatpak = self.string(source, "flatpak", value);
                    ok &= spec.flatpak.is_some();
                }
                other => {
                    ok = false;
                    self.problem(
                        source.place(field.span()),
                        format!("unknown key `{other}` in [process]: expected name and flatpak"),
                    );
                }
            }
        }
        if ok && spec.name.is_none() && spec.flatpak.is_none() {
            self.problem(
                source.place(key.span()),
                "[process] needs a `name`, a `flatpak` app id, or both",
            );
            ok = false;
        }
        ok.then_some(spec)
    }
}
