//! What only a generic target declares besides its `[paths]`: the process that tells it runs
//! the folder it reads content from, and the commands that start it.

use std::borrow::Cow;

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::{FirstRunStart, ProcessSpec, TargetKind};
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
        // A named adapter that declares paths has a first run only when it says so itself.
        let generic = self
            .targets
            .get(target)
            .is_some_and(|t| t.kind == TargetKind::Generic)
            || (name != "first_run" && self.catalog.declares_paths(target));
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
        } else if name == "first_run" {
            let start = self.first_run(source, key, value);
            if let Some(t) = self.targets.get_mut(target) {
                t.first_run = start;
            }
        } else if let Some(spec) = self.process(source, key, value)
            && let Some(t) = self.targets.get_mut(target)
        {
            t.process = Some(spec);
        }
    }

    /// `[first_run]`: exactly one of `command` and `flatpak`.
    fn first_run(
        &mut self,
        source: &Source,
        key: &Spanned<Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<FirstRunStart> {
        let table = self.table(source, "first_run", value)?;
        let mut command = None;
        let mut flatpak = None;
        let mut ok = true;
        for (field, value) in table.iter() {
            match field.get_ref().as_ref() {
                "command" => {
                    let argv = self.strings(source, "command", value);
                    let empty = argv
                        .as_ref()
                        .is_some_and(|argv| argv.first().is_none_or(String::is_empty));
                    if empty {
                        self.problem(
                            source.place(value.span()),
                            "`command` needs a program: write [program, arguments...]",
                        );
                    }
                    ok &= argv.is_some() && !empty;
                    command = argv.map(FirstRunStart::Command);
                }
                "flatpak" => {
                    let app = self.string(source, "flatpak", value);
                    let empty = app.as_ref().is_some_and(String::is_empty);
                    if empty {
                        self.problem(source.place(value.span()), "`flatpak` needs an app id");
                    }
                    ok &= app.is_some() && !empty;
                    flatpak = app.map(FirstRunStart::Flatpak);
                }
                other => {
                    ok = false;
                    self.problem(
                        source.place(field.span()),
                        format!(
                            "unknown key `{other}` in [first_run]: expected command or flatpak"
                        ),
                    );
                }
            }
        }
        if !ok {
            return None;
        }
        let problem = match (command, flatpak) {
            (Some(start), None) | (None, Some(start)) => return Some(start),
            (Some(_), Some(_)) => "[first_run] has both `command` and `flatpak`: give one of them",
            (None, None) => {
                "[first_run] needs a `command` (a program and its arguments) or a `flatpak` app id"
            }
        };
        self.problem(source.place(key.span()), problem);
        None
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
