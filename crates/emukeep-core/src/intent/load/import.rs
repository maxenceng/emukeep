//! Reading the `[import.watch]` table of `emukeep.toml`: the folder each system's downloads are
//! read from.

use std::collections::BTreeMap;

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::{IMPORT_SYSTEMS, import_systems_text};
use super::{Loader, Source};

impl Loader<'_> {
    pub(super) fn import(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(table) = self.table(source, "import", value) else {
            return;
        };
        for (key, watch) in table.iter() {
            match key.get_ref().as_ref() {
                "watch" => self.watch(source, watch),
                "switch" => self.switch(source, watch),
                "tools" => self.tools(source, watch),
                other => self.problem(
                    source.place(key.span()),
                    format!("unknown key `{other}` in [import]: expected watch, switch or tools"),
                ),
            }
        }
    }

    fn switch(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(table) = self.table(source, "import.switch", value) else {
            return;
        };
        for (key, setting) in table.iter() {
            match key.get_ref().as_ref() {
                "keep_old_updates" => {
                    if let Some(keep) = self.boolean(source, "keep_old_updates", setting) {
                        self.keep_old_updates = keep;
                    }
                }
                other => self.problem(
                    source.place(key.span()),
                    format!("unknown key `{other}` in [import.switch]: expected keep_old_updates"),
                ),
            }
        }
    }

    fn tools(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(table) = self.table(source, "import.tools", value) else {
            return;
        };
        for (key, setting) in table.iter() {
            match key.get_ref().as_ref() {
                "nsz" => self.tool_path(source, "nsz", setting, |loader, path| {
                    loader.nsz = Some(path);
                }),
                "ps4-pkg-tool" => {
                    self.tool_path(source, "ps4-pkg-tool", setting, |loader, path| {
                        loader.ps4_pkg_tool = Some(path);
                    });
                }
                other => self.problem(
                    source.place(key.span()),
                    format!(
                        "unknown key `{other}` in [import.tools]: expected nsz or ps4-pkg-tool"
                    ),
                ),
            }
        }
    }

    /// A tool's path: absolute or under `~/`, handed to `keep`.
    fn tool_path(
        &mut self,
        source: &Source,
        name: &str,
        setting: &Spanned<DeValue<'_>>,
        keep: impl FnOnce(&mut Self, String),
    ) {
        let Some(path) = self.string(source, name, setting) else {
            return;
        };
        if path.starts_with('/') || path.starts_with("~/") {
            keep(self, path);
        } else {
            self.problem(
                source.place(setting.span()),
                format!("`{name}` names `{path}`: a path must start with / or ~/"),
            );
        }
    }

    fn watch(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(table) = self.table(source, "import.watch", value) else {
            return;
        };
        let mut listed = BTreeMap::new();
        for (system, folder) in table.iter() {
            let system = system.get_ref().to_string();
            if !IMPORT_SYSTEMS.contains(&system.as_str()) {
                self.problem(
                    source.place(folder.span()),
                    format!(
                        "`{system}` is no system `import` handles: expected {}",
                        import_systems_text()
                    ),
                );
                continue;
            }
            let Some(folder_text) = self.string(source, &system, folder) else {
                continue;
            };
            if !(folder_text.starts_with('/') || folder_text.starts_with("~/")) {
                self.problem(
                    source.place(folder.span()),
                    format!(
                        "`{system}` names `{folder_text}`: a watch folder must start with / or ~/"
                    ),
                );
                continue;
            }
            listed.insert(system, folder_text);
        }
        self.watch = Some(listed);
    }
}
