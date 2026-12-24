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
                other => self.problem(
                    source.place(key.span()),
                    format!("unknown key `{other}` in [import]: expected watch"),
                ),
            }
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
