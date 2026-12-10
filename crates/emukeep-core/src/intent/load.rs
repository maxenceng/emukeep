//! Turning an intent dir into an [`Intent`], or into every problem found.
//!
//! Each file is parsed with spans, walked into entries, and problems are collected rather than
//! returned early, so one run reports everything. A file with a TOML syntax error contributes its
//! syntax errors and nothing else, so the checks across files never report a ghost of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::catalog::{AdapterKind, SemanticEntry, TargetCatalog};
use super::model::{
    Aspect, Content, ContentRef, Device, DisplayProfile, Element, FileFormat, GenericFile,
    GpuClass, Intent, Layout, NativeEntry, NativeKey, NintendoButtons, ProfileMatch, RenderTarget,
    Scope, Setting, Target, TargetKind, Value,
};
use super::problem::{Place, Problem};

const SHARED_FILE: &str = "emukeep.toml";
const EMULATORS_DIR: &str = "emulators";
const FILES_DIR: &str = "files";

/// Loads the intent dir at `dir`. Either the whole intent, or every problem found in it.
pub fn load(dir: &Path, catalog: &dyn TargetCatalog) -> Result<Intent, Vec<Problem>> {
    let mut loader = Loader {
        dir,
        catalog,
        problems: Vec::new(),
        targets: BTreeMap::new(),
        broken_targets: BTreeSet::new(),
        broken_paths: BTreeSet::new(),
        entries: Vec::new(),
        profiles: Vec::new(),
        layouts: Vec::new(),
        content: Vec::new(),
    };
    // Emulator files first: they declare the generic targets profiles may name.
    loader.load_emulators();
    loader.load_shared();
    loader.check_generic_files();
    loader.check_default_profile();
    loader.check_global_vs_profile();
    loader.check_native_vs_semantic();

    if loader.problems.is_empty() {
        Ok(Intent {
            targets: loader.targets,
            entries: loader.entries,
            profiles: loader.profiles,
            layouts: loader.layouts,
            content: loader.content,
        })
    } else {
        let mut problems = loader.problems;
        problems.sort_by(|a, b| a.at.cmp(&b.at));
        Err(problems)
    }
}

/// One file's text, to turn byte spans into line numbers.
struct Source {
    file: PathBuf,
    text: String,
}

impl Source {
    fn place(&self, span: std::ops::Range<usize>) -> Place {
        let end = span.start.min(self.text.len());
        Place {
            file: self.file.clone(),
            line: self.text.as_bytes()[..end]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1,
        }
    }

    fn top(&self) -> Place {
        Place {
            file: self.file.clone(),
            line: 1,
        }
    }
}

type Item<'a> = (
    &'a Spanned<std::borrow::Cow<'a, str>>,
    &'a Spanned<DeValue<'a>>,
);

struct Loader<'a> {
    dir: &'a Path,
    catalog: &'a dyn TargetCatalog,
    problems: Vec<Problem>,
    targets: BTreeMap<String, Target>,
    /// Emulator files that did not parse: other files naming them are not refused for it.
    broken_targets: BTreeSet<String>,
    /// Generic files declared in a refused [paths] entry: entries naming them are not refused for it.
    broken_paths: BTreeSet<(String, String)>,
    entries: Vec<NativeEntry>,
    profiles: Vec<DisplayProfile>,
    layouts: Vec<Layout>,
    content: Vec<ContentRef>,
}

impl Loader<'_> {
    fn problem(&mut self, at: Place, message: impl Into<String>) {
        self.problems.push(Problem {
            at,
            message: message.into(),
            also: None,
        });
    }

    /// Reads and parses one file. `None` if it could not be read or did not parse, with the
    /// problems already recorded.
    fn read(&mut self, file: PathBuf) -> Option<Source> {
        let source = match std::fs::read_to_string(self.dir.join(&file)) {
            Ok(text) => Source { file, text },
            Err(err) => {
                let at = Place { file, line: 1 };
                self.problem(at, format!("cannot be read: {err}"));
                return None;
            }
        };
        let (_, errors) = DeTable::parse_recoverable(&source.text);
        if errors.is_empty() {
            return Some(source);
        }
        for error in errors {
            let at = match error.span() {
                Some(span) => source.place(span),
                None => source.top(),
            };
            self.problem(at, format!("TOML syntax error: {}", error.message().trim()));
        }
        None
    }

    fn load_emulators(&mut self) {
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
                return;
            }
            (Some(_), Some((key, _))) => {
                self.problem(
                    source.place(key.span()),
                    format!(
                        "`{target}` has a named adapter, which knows its files: [paths] is only for targets the generic file adapter handles"
                    ),
                );
                return;
            }
            (Some(kind), None) => kind.into(),
            (None, None) => {
                self.problem(
                    source.top(),
                    format!(
                        "no named adapter is `{target}`: rename the file to a known emulator, or declare its files in [paths] for the generic file adapter"
                    ),
                );
                return;
            }
            (None, Some(_)) => TargetKind::Generic,
        };
        let mut paths_out = BTreeMap::new();
        if let Some(item) = paths {
            paths_out = self.paths(source, target, item.1);
        }
        self.targets.insert(
            target.to_owned(),
            Target {
                kind,
                paths: paths_out,
            },
        );

        for (key, value) in table.iter() {
            match key.get_ref().as_ref() {
                "paths" => {}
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
                    "place" | "enable" => self.content_item(source, target, &scope, (field, value)),
                    file => self.native_file(source, target, &scope, file, value),
                }
            }
        }
    }

    /// One logical file's table: sectionless keys directly, and sections one level down.
    fn native_file(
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

    fn content_item(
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
            let Some(text) = self.string(source, &kind, item) else {
                continue;
            };
            let at = source.place(item.span());
            if text.is_empty() {
                self.problem(at, format!("`{kind}` entries must not be empty"));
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
                Content::Enable(text)
            };
            self.content.push(ContentRef {
                target: target.to_owned(),
                scope: scope.clone(),
                content,
                at,
            });
        }
    }

    fn load_shared(&mut self) {
        match self.dir.join(SHARED_FILE).try_exists() {
            Ok(true) => {}
            Ok(false) => return,
            Err(err) => {
                let at = Place {
                    file: PathBuf::from(SHARED_FILE),
                    line: 1,
                };
                self.problem(at, format!("cannot be read: {err}"));
                return;
            }
        }
        let Some(source) = self.read(PathBuf::from(SHARED_FILE)) else {
            return;
        };
        let Ok(table) = DeTable::parse(&source.text) else {
            return;
        };
        for (key, value) in table.get_ref().iter() {
            match key.get_ref().as_ref() {
                "frontend" => self.frontends(&source, value),
                "profile" => self.profiles(&source, value),
                "layout" => self.layouts(&source, value),
                other => self.problem(
                    source.place(key.span()),
                    format!("unknown table `{other}` in {SHARED_FILE}: expected frontend, profile or layout"),
                ),
            }
        }
    }

    fn frontends(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(frontends) = self.table(source, "frontend", value) else {
            return;
        };
        for (name, files) in frontends.iter() {
            let target = name.get_ref().to_string();
            if self.catalog.kind(&target) != Some(AdapterKind::Frontend) {
                self.problem(
                    source.place(name.span()),
                    format!("no frontend adapter is named `{target}`"),
                );
                continue;
            }
            self.register(&target, TargetKind::Frontend);
            let Some(files) = self.table(source, &format!("frontend.{target}"), files) else {
                continue;
            };
            for (file, value) in files.iter() {
                self.native_file(source, &target, &Scope::Global, file.get_ref(), value);
            }
        }
    }

    fn profiles(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(profiles) = self.table(source, "profile", value) else {
            return;
        };
        for (name, fields) in profiles.iter() {
            let Some(fields) = self.table(source, &format!("profile.{}", name.get_ref()), fields)
            else {
                continue;
            };
            let mut profile = DisplayProfile {
                name: name.get_ref().to_string(),
                matcher: ProfileMatch::default(),
                target: None,
                aspect: None,
                docked: None,
                at: source.place(name.span()),
            };
            let scope = Scope::Profile(profile.name.clone());
            for (field, value) in fields.iter() {
                match field.get_ref().as_ref() {
                    "match" => profile.matcher = self.profile_match(source, value),
                    "target" => {
                        profile.target = self.choice(
                            source,
                            "target",
                            value,
                            "\"display\" or a height such as \"1440p\"",
                            |s| match s {
                                "display" => Some(RenderTarget::Display),
                                _ => s
                                    .strip_suffix('p')
                                    .and_then(|h| h.parse().ok())
                                    .filter(|&h: &u32| h > 0)
                                    .map(RenderTarget::Height),
                            },
                        );
                    }
                    "aspect" => {
                        profile.aspect = self.choice(
                            source,
                            "aspect",
                            value,
                            "\"display\" or \"native\"",
                            |s| match s {
                                "display" => Some(Aspect::Display),
                                "native" => Some(Aspect::Native),
                                _ => None,
                            },
                        );
                    }
                    "docked" => profile.docked = self.boolean(source, "docked", value),
                    target => {
                        let known = self.catalog.kind(target).is_some()
                            || self.targets.contains_key(target)
                            || self.broken_targets.contains(target);
                        if !known {
                            self.problem(
                                source.place(field.span()),
                                format!(
                                    "unknown key `{target}` in profile `{}`: expected match, target, aspect, docked, or the name of a target",
                                    profile.name
                                ),
                            );
                            continue;
                        }
                        if let Some(kind) = self.catalog.kind(target) {
                            self.register(target, kind.into());
                        }
                        let Some(files) = self.table(source, target, value) else {
                            continue;
                        };
                        for (file, value) in files.iter() {
                            self.native_file(source, target, &scope, file.get_ref(), value);
                        }
                    }
                }
            }
            self.profiles.push(profile);
        }
    }

    fn profile_match(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) -> ProfileMatch {
        let mut matcher = ProfileMatch::default();
        let Some(fields) = self.table(source, "match", value) else {
            return matcher;
        };
        for (field, value) in fields.iter() {
            match field.get_ref().as_ref() {
                "device" => {
                    matcher.device = self.choice(source, "device", value, "deck-handheld, deck-docked or desktop", |s| match s {
                        "deck-handheld" => Some(Device::DeckHandheld),
                        "deck-docked" => Some(Device::DeckDocked),
                        "desktop" => Some(Device::Desktop),
                        _ => None,
                    });
                }
                "gpu" => {
                    matcher.gpu = self.choice(source, "gpu", value, "deck-lcd, deck-oled, discrete or integrated", |s| match s {
                        "deck-lcd" => Some(GpuClass::DeckLcd),
                        "deck-oled" => Some(GpuClass::DeckOled),
                        "discrete" => Some(GpuClass::Discrete),
                        "integrated" => Some(GpuClass::Integrated),
                        _ => None,
                    });
                }
                "aspect" => {
                    matcher.aspect = self.choice(source, "aspect", value, "a ratio such as \"21:9\"", |s| {
                        let (w, h) = s.split_once(':')?;
                        let (w, h) = (w.parse().ok()?, h.parse().ok()?);
                        (w > 0 && h > 0).then_some((w, h))
                    });
                }
                "min_height" => matcher.min_height = self.height(source, "min_height", value),
                "max_height" => matcher.max_height = self.height(source, "max_height", value),
                other => self.problem(
                    source.place(field.span()),
                    format!("unknown key `{other}` in match: expected device, min_height, max_height, aspect or gpu"),
                ),
            }
        }
        if let (Some(min), Some(max)) = (matcher.min_height, matcher.max_height)
            && min > max
        {
            self.problem(
                source.place(value.span()),
                format!("min_height {min} is above max_height {max}: the profile can never match"),
            );
        }
        matcher
    }

    fn layouts(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(layouts) = self.table(source, "layout", value) else {
            return;
        };
        for (system, fields) in layouts.iter() {
            let Some(fields) = self.table(source, &format!("layout.{}", system.get_ref()), fields)
            else {
                continue;
            };
            let mut layout = Layout {
                system: system.get_ref().to_string(),
                nintendo: None,
                keep_keyboard: None,
                controls: BTreeMap::new(),
                families: BTreeMap::new(),
                games: BTreeMap::new(),
                at: source.place(system.span()),
            };
            for (field, value) in fields.iter() {
                match field.get_ref().as_ref() {
                    "nintendo" => {
                        layout.nintendo = self.choice(
                            source,
                            "nintendo",
                            value,
                            "\"positions\" or \"labels\"",
                            |s| match s {
                                "positions" => Some(NintendoButtons::Positions),
                                "labels" => Some(NintendoButtons::Labels),
                                _ => None,
                            },
                        );
                    }
                    "keep_keyboard" => {
                        layout.keep_keyboard = self.boolean(source, "keep_keyboard", value)
                    }
                    "family" | "game" => {
                        let Some(overrides) = self.table(source, field.get_ref(), value) else {
                            continue;
                        };
                        let mut out = BTreeMap::new();
                        for (name, controls) in overrides.iter() {
                            if let Some(controls) = self.table(source, name.get_ref(), controls) {
                                out.insert(
                                    name.get_ref().to_string(),
                                    self.controls(source, controls),
                                );
                            }
                        }
                        if field.get_ref() == "family" {
                            layout.families = out;
                        } else {
                            layout.games = out;
                        }
                    }
                    control => {
                        if let Some(element) = self.element(source, control, value) {
                            layout.controls.insert(control.to_owned(), element);
                        }
                    }
                }
            }
            self.layouts.push(layout);
        }
    }

    fn controls(&mut self, source: &Source, table: &DeTable<'_>) -> BTreeMap<String, Element> {
        let mut out = BTreeMap::new();
        for (control, value) in table.iter() {
            if let Some(element) = self.element(source, control.get_ref(), value) {
                out.insert(control.get_ref().to_string(), element);
            }
        }
        out
    }

    fn element(
        &mut self,
        source: &Source,
        control: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<Element> {
        self.choice(
            source,
            control,
            value,
            "an SDL3 positional element such as south, l1 or left_stick",
            element_named,
        )
    }

    fn register(&mut self, target: &str, kind: TargetKind) {
        self.targets.entry(target.to_owned()).or_insert(Target {
            kind,
            paths: BTreeMap::new(),
        });
    }

    // Typed readers: each records a problem naming what was expected and returns `None`.

    fn table<'v>(
        &mut self,
        source: &Source,
        name: &str,
        value: &'v Spanned<DeValue<'v>>,
    ) -> Option<&'v DeTable<'v>> {
        if let DeValue::Table(table) = value.get_ref() {
            return Some(table);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a table, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    fn string(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<String> {
        if let DeValue::String(text) = value.get_ref() {
            return Some(text.to_string());
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a string, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    fn boolean(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<bool> {
        if let DeValue::Boolean(flag) = value.get_ref() {
            return Some(*flag);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be true or false, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    fn height(&mut self, source: &Source, name: &str, value: &Spanned<DeValue<'_>>) -> Option<u32> {
        if let DeValue::Integer(int) = value.get_ref()
            && let Ok(height) = u32::from_str_radix(int.as_str(), int.radix())
        {
            return Some(height);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a height in pixels, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    fn choice<T>(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
        expected: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let text = self.string(source, name, value)?;
        let parsed = parse(&text);
        if parsed.is_none() {
            self.problem(
                source.place(value.span()),
                format!("`{name}` is `{text}`: expected {expected}"),
            );
        }
        parsed
    }

    // Checks across files.

    fn check_generic_files(&mut self) {
        let mut found = Vec::new();
        for entry in &self.entries {
            if let Some(target) = self.targets.get(&entry.target)
                && target.kind == TargetKind::Generic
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

    fn check_default_profile(&mut self) {
        if let Some(first) = self.profiles.first()
            && !self.profiles.iter().any(|p| p.name == "default")
        {
            let at = first.at.clone();
            self.problem(at, "display profiles are defined but none is named `default`, which is used when none matches");
        }
    }

    fn check_global_vs_profile(&mut self) {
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

    fn check_native_vs_semantic(&mut self) {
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
}

/// `{ unset = true }`, and nothing else in the table.
fn is_unset_marker(table: &DeTable<'_>) -> bool {
    table.len() == 1
        && table
            .iter()
            .all(|(k, v)| k.get_ref() == "unset" && matches!(v.get_ref(), DeValue::Boolean(true)))
}

/// A scalar TOML value, or what it was instead.
fn scalar(value: &DeValue<'_>) -> Result<Value, &'static str> {
    match value {
        DeValue::String(text) => Ok(Value::String(text.to_string())),
        DeValue::Integer(int) => i64::from_str_radix(int.as_str(), int.radix())
            .map(Value::Integer)
            .map_err(|_| "an integer out of range"),
        DeValue::Float(float) => float
            .as_str()
            .parse()
            .map(Value::Float)
            .map_err(|_| "a float out of range"),
        DeValue::Boolean(flag) => Ok(Value::Boolean(*flag)),
        other => Err(describe(other)),
    }
}

fn describe(value: &DeValue<'_>) -> &'static str {
    match value {
        DeValue::String(_) => "a string",
        DeValue::Integer(_) => "an integer",
        DeValue::Float(_) => "a float",
        DeValue::Boolean(_) => "a boolean",
        DeValue::Datetime(_) => "a datetime",
        DeValue::Array(_) => "an array",
        DeValue::Table(_) => "a table",
    }
}

fn element_named(name: &str) -> Option<Element> {
    use Element::*;
    Some(match name {
        "south" => South,
        "east" => East,
        "west" => West,
        "north" => North,
        "dpad_up" => DpadUp,
        "dpad_down" => DpadDown,
        "dpad_left" => DpadLeft,
        "dpad_right" => DpadRight,
        "l1" => L1,
        "r1" => R1,
        "l2" => L2,
        "r2" => R2,
        "l3" => L3,
        "r3" => R3,
        "back" => Back,
        "start" => Start,
        "guide" => Guide,
        "misc1" => Misc1,
        "paddle1" => Paddle1,
        "paddle2" => Paddle2,
        "paddle3" => Paddle3,
        "paddle4" => Paddle4,
        "touchpad" => Touchpad,
        "left_stick" => LeftStick,
        "right_stick" => RightStick,
        "left_stick_up" => LeftStickUp,
        "left_stick_down" => LeftStickDown,
        "left_stick_left" => LeftStickLeft,
        "left_stick_right" => LeftStickRight,
        "right_stick_up" => RightStickUp,
        "right_stick_down" => RightStickDown,
        "right_stick_left" => RightStickLeft,
        "right_stick_right" => RightStickRight,
        _ => return None,
    })
}
