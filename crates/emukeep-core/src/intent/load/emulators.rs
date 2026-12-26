//! Reading `emulators/*.toml`: targets, native entries, games, `[paths]` and content.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::super::catalog::AdapterKind;
use super::super::model::{
    Content, ContentRef, Enabling, FileFormat, GenericFile, NativeEntry, NativeKey, Scope, Setting,
    Target, TargetKind,
};
use super::super::problem::Place;
use super::fields::{is_unset_marker, scalar};
use super::{EMULATORS_DIR, FILES_DIR, Item, Loader, SHARED_FILE, Source};

impl Loader<'_> {
    pub(super) fn load_emulators(&mut self) {
        let dir = self.dir.join(EMULATORS_DIR);
        let listing = match std::fs::read_dir(&dir) {
            Ok(listing) => listing,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
            Err(err) => {
                let at = Place {
                    file: PathBuf::from(EMULATORS_DIR),
                    line: 1,
                };
                self.problem(at, format!("cannot be read: {err}"));
                return;
            }
        };
        let mut names = Vec::new();
        for entry in listing {
            match entry {
                Ok(entry) => names.push(entry.file_name()),
                Err(err) => {
                    let at = Place {
                        file: PathBuf::from(EMULATORS_DIR),
                        line: 1,
                    };
                    self.problem(at, format!("an entry cannot be read: {err}"));
                }
            }
        }
        names.sort();
        for name in names {
            let file = Path::new(EMULATORS_DIR).join(&name);
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let stem = name
                .strip_suffix(".toml")
                .filter(|_| dir.join(&*name).is_file());
            let Some(target) = stem.map(str::to_owned) else {
                self.problem(
                    Place { file, line: 1 },
                    "only <emulator>.toml files belong in emulators/",
                );
                continue;
            };
            match self.read(file) {
                Some(source) => self.load_emulator(&target, &source),
                None => {
                    self.broken_targets.insert(target);
                }
            }
        }
    }

    fn load_emulator(&mut self, target: &str, source: &Source) {
        let Ok(table) = DeTable::parse(&source.text) else {
            return;
        };
        let table = table.get_ref();
        let paths = table.iter().find(|(k, _)| k.get_ref() == "paths");
        let kind = match (self.catalog.kind(target), paths) {
            (Some(AdapterKind::Frontend), _) => {
                self.problem(
                    source.top(),
                    format!(
                        "`{target}` is a frontend: its entries go under [frontend.{target}] in {SHARED_FILE}"
                    ),
                );
                self.broken_targets.insert(target.to_owned());
                return;
            }
            (Some(_), Some((key, _))) if !self.catalog.declares_paths(target) => {
                self.problem(
                    source.place(key.span()),
                    format!(
                        "`{target}` has a named adapter, which knows its files: [paths] is only for targets the generic file adapter handles"
                    ),
                );
                self.broken_targets.insert(target.to_owned());
                return;
            }
            (Some(kind), _) => kind.into(),
            (None, None) => {
                self.problem(
                    source.top(),
                    format!(
                        "no named adapter is `{target}`: rename the file to a known emulator, or declare its files in [paths] for the generic file adapter"
                    ),
                );
                self.broken_targets.insert(target.to_owned());
                return;
            }
            (None, Some(_)) => TargetKind::Generic,
        };
        let mut paths_out = BTreeMap::new();
        if let Some(item) = paths {
            paths_out = self.paths(source, target, item.1);
        }
        let mut declared = Target::new(kind);
        declared.paths = paths_out;
        self.targets.insert(target.to_owned(), declared);

        for (key, value) in table.iter() {
            match key.get_ref().as_ref() {
                "paths" => {}
                "process" | "content_dir" | "start" | "first_run" => {
                    self.generic_setting(source, target, (key, value));
                }
                "launch" => self.launch_table(source, target, value),
                "place" | "enable" => {
                    self.content_item(source, target, &Scope::Global, (key, value))
                }
                "game" if kind == TargetKind::Generic => self.problem(
                    source.place(key.span()),
                    format!("`{target}` is a generic target, which has no per-game entries"),
                ),
                "game" => self.games(source, target, value),
                file => self.native_file(source, target, &Scope::Global, file, value),
            }
        }
    }

    fn paths(
        &mut self,
        source: &Source,
        target: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> BTreeMap<String, GenericFile> {
        let mut out = BTreeMap::new();
        let Some(table) = self.table(source, "[paths]", value) else {
            return out;
        };
        for (name, spec) in table.iter() {
            let at = source.place(name.span());
            let declared = (target.to_owned(), name.get_ref().to_string());
            let Some(spec_table) =
                self.table(source, &format!("paths.\"{}\"", name.get_ref()), spec)
            else {
                self.broken_paths.insert(declared);
                continue;
            };
            let mut path = None;
            let mut format = None;
            let mut has_path = false;
            let mut has_format = false;
            for (field, value) in spec_table.iter() {
                match field.get_ref().as_ref() {
                    "path" => {
                        has_path = true;
                        path = self.string(source, "path", value);
                    }
                    "format" => {
                        has_format = true;
                        format = self.string(source, "format", value).and_then(|f| {
                            let parsed = match f.as_str() {
                                "ini" => Some(FileFormat::Ini),
                                "yaml" => Some(FileFormat::Yaml),
                                "json" => Some(FileFormat::Json),
                                "toml" => Some(FileFormat::Toml),
                                _ => None,
                            };
                            if parsed.is_none() {
                                self.problem(
                                    source.place(value.span()),
                                    format!(
                                        "unknown format `{f}`: expected ini, yaml, json or toml"
                                    ),
                                );
                            }
                            parsed
                        });
                    }
                    other => self.problem(
                        source.place(field.span()),
                        format!(
                            "unknown key `{other}` in a [paths] entry: expected path and format"
                        ),
                    ),
                }
            }
            match (path, format) {
                (Some(path), Some(format)) => {
                    out.insert(name.get_ref().to_string(), GenericFile { path, format });
                }
                _ => {
                    self.broken_paths.insert(declared);
                    if !has_path {
                        self.problem(at.clone(), "a [paths] entry needs a `path`");
                    }
                    if !has_format {
                        self.problem(at, "a [paths] entry needs a `format`");
                    }
                }
            }
        }
        out
    }

    fn games(&mut self, source: &Source, target: &str, value: &Spanned<DeValue<'_>>) {
        let DeValue::Table(games) = value.get_ref() else {
            self.problem(
                source.place(value.span()),
                "`game` must be a table of games by native id",
            );
            return;
        };
        for (id, game) in games.iter() {
            if let Some(reason) = self.catalog.game_id_problem(target, id.get_ref()) {
                self.problem(
                    source.place(id.span()),
                    format!("game `{}` of `{target}`: {reason}", id.get_ref()),
                );
                continue;
            }
            let DeValue::Table(fields) = game.get_ref() else {
                self.problem(
                    source.place(id.span()),
                    format!("game `{}` must be a table", id.get_ref()),
                );
                continue;
            };
            let mut label = None;
            for (field, value) in fields.iter() {
                if field.get_ref() == "label" {
                    label = self.string(source, "label", value);
                }
            }
            let scope = Scope::Game {
                id: id.get_ref().to_string(),
                label,
            };
            for (field, value) in fields.iter() {
                match field.get_ref().as_ref() {
                    "label" => {}
                    "launch" => self.game_launch_table(source, (target, id), value),
                    "place" | "enable" => self.content_item(source, target, &scope, (field, value)),
                    file => self.native_file(source, target, &scope, file, value),
                }
            }
        }
    }

    /// One logical file's table: sectionless keys directly, and sections one level down.
    pub(super) fn native_file(
        &mut self,
        source: &Source,
        target: &str,
        scope: &Scope,
        file: &str,
        value: &Spanned<DeValue<'_>>,
    ) {
        let table = match value.get_ref() {
            DeValue::Table(table) if !is_unset_marker(table) => table,
            _ => {
                self.problem(
                    source.place(value.span()),
                    format!("`{file}` must be a table: names at this level are logical files"),
                );
                return;
            }
        };
        for (key, value) in table.iter() {
            match value.get_ref() {
                DeValue::Table(section) if !is_unset_marker(section) => {
                    for (inner, value) in section.iter() {
                        let native = NativeKey::new(file, Some(key.get_ref()), inner.get_ref());
                        self.native_entry(source, target, scope, native, inner, value);
                    }
                }
                _ => {
                    let native = NativeKey::new(file, None, key.get_ref());
                    self.native_entry(source, target, scope, native, key, value);
                }
            }
        }
    }

    fn native_entry(
        &mut self,
        source: &Source,
        target: &str,
        scope: &Scope,
        key: NativeKey,
        name: &Spanned<std::borrow::Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) {
        if !self.catalog.takes_native_entries(target) {
            self.problem(
                source.place(name.span()),
                format!(
                    "`{target}` takes content files only: `{key}` is a native entry, which has nothing to write in it; `place` files from files/ instead"
                ),
            );
            return;
        }
        if matches!(scope, Scope::Game { .. })
            && let Some(reason) = self.catalog.game_key_problem(target, &key)
        {
            self.problem(source.place(name.span()), reason);
            return;
        }
        let setting = match value.get_ref() {
            DeValue::Table(table) if is_unset_marker(table) => Setting::Unset,
            DeValue::Table(_) => {
                self.problem(
                    source.place(value.span()),
                    format!("`{key}` is a table: sections nest one level, and only `{{ unset = true }}` is a table value"),
                );
                return;
            }
            other => match scalar(other) {
                Ok(value) => Setting::Set(value),
                Err(kind) => {
                    self.problem(
                        source.place(value.span()),
                        format!("`{key}` is {kind}, which is not a value emukeep writes: use a string, number or boolean"),
                    );
                    return;
                }
            },
        };
        self.entries.push(NativeEntry {
            target: target.to_owned(),
            scope: scope.clone(),
            key,
            setting,
            at: source.place(name.span()),
        });
    }

    pub(super) fn content_item(
        &mut self,
        source: &Source,
        target: &str,
        scope: &Scope,
        (key, value): Item<'_>,
    ) {
        let kind = key.get_ref().to_string();
        let DeValue::Array(items) = value.get_ref() else {
            self.problem(
                source.place(value.span()),
                format!("`{kind}` must be a list of strings"),
            );
            return;
        };
        for item in items.iter() {
            let Some((text, presets)) = self.content_name(source, &kind, item) else {
                continue;
            };
            let at = source.place(item.span());
            if text.is_empty() {
                self.problem(at, format!("`{kind}` entries must not be empty"));
                continue;
            }
            if !presets.is_empty() && !self.catalog.takes_presets(target) {
                self.problem(
                    at,
                    format!(
                        "`{text}` names presets, which `{target}` has none to choose: leave `presets` out"
                    ),
                );
                continue;
            }
            if let Scope::Game { id, .. } = scope
                && let Some(reason) = self.catalog.game_content_problem(target, id)
            {
                self.problem(
                    at,
                    format!("`{kind}` of `{text}` for game `{id}` of `{target}`: {reason}"),
                );
                continue;
            }
            let generic = self
                .targets
                .get(target)
                .is_some_and(|t| t.kind == TargetKind::Generic);
            if kind == "enable" && generic {
                self.problem(
                    at,
                    format!(
                        "`enable` of `{text}` needs a named adapter: a generic target has no format knowledge to turn it on; `place` the file instead"
                    ),
                );
                continue;
            }
            let content = if kind == "place" {
                let path = PathBuf::from(&text);
                let escapes = path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
                let names_a_file = path.components().any(|c| matches!(c, Component::Normal(_)));
                if escapes || !names_a_file {
                    self.problem(
                        at,
                        format!("`{text}` escapes {FILES_DIR}/: give a relative path inside it"),
                    );
                    continue;
                }
                // Resolved, so a symlink under files/ cannot reach outside it.
                let files = self.dir.join(FILES_DIR);
                let resolved = files.canonicalize().and_then(|files| {
                    files
                        .join(&path)
                        .canonicalize()
                        .map(|placed| (files, placed))
                });
                match resolved {
                    Err(_) => {
                        self.problem(at, format!("{FILES_DIR}/{text} does not exist"));
                        continue;
                    }
                    Ok((files, placed)) if !placed.starts_with(&files) => {
                        self.problem(
                            at,
                            format!("`{text}` escapes {FILES_DIR}/ through a symlink: place the file itself"),
                        );
                        continue;
                    }
                    Ok(_) => {}
                }
                Content::Place(path)
            } else {
                Content::Enable(Enabling {
                    name: text,
                    presets,
                })
            };
            self.content.push(ContentRef {
                target: target.to_owned(),
                scope: scope.clone(),
                content,
                at,
            });
        }
    }

    /// The name an `enable` or a `place` item gives, and the presets an `enable` table gives with
    /// it: `{ name = "...", presets = { <category> = "<preset>" } }` beside the plain string.
    fn content_name(
        &mut self,
        source: &Source,
        kind: &str,
        item: &Spanned<DeValue<'_>>,
    ) -> Option<(String, BTreeMap<String, String>)> {
        let table = match item.get_ref() {
            DeValue::Table(table) if kind == "enable" => table,
            _ => {
                return self
                    .string(source, kind, item)
                    .map(|name| (name, BTreeMap::new()));
            }
        };
        let (mut name, mut presets) = (None, BTreeMap::new());
        for (field, value) in table.iter() {
            match field.get_ref().as_ref() {
                "name" => name = self.string(source, "name", value),
                "presets" => presets = self.presets(source, value),
                other => self.problem(
                    source.place(field.span()),
                    format!(
                        "unknown key `{other}` in an `enable` table: expected name and presets"
                    ),
                ),
            }
        }
        if !table.iter().any(|(field, _)| field.get_ref() == "name") {
            self.problem(
                source.place(item.span()),
                "an `enable` table needs a `name`",
            );
        }
        name.map(|name| (name, presets))
    }

    /// The category → preset table of an `enable` table.
    fn presets(
        &mut self,
        source: &Source,
        value: &Spanned<DeValue<'_>>,
    ) -> BTreeMap<String, String> {
        let mut presets = BTreeMap::new();
        let Some(table) = self.table(source, "presets", value) else {
            return presets;
        };
        for (category, preset) in table.iter() {
            let label = format!("presets.\"{}\"", category.get_ref());
            match self.string(source, &label, preset) {
                Some(text) if text.is_empty() => self.problem(
                    source.place(preset.span()),
                    format!("`{label}` must not be empty: name the preset to choose"),
                ),
                Some(text) => {
                    presets.insert(category.get_ref().to_string(), text);
                }
                None => {}
            }
        }
        presets
    }
}
