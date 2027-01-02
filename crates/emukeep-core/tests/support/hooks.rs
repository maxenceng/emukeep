use std::path::{Path, PathBuf};

use emukeep_core::adapters::Adapter;
use emukeep_core::adapters::codec::{Codec, CodecError};
use emukeep_core::adapters::version::ShippedTable;
use emukeep_core::adapters::{
    AdapterError, AdapterRegistry, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    Mirrored, OpenFile, ProbeRecipe, ProcessList, RemovedLayout, Run, RunState, Unsupported,
};
use emukeep_core::apply::Adapters;
use emukeep_core::doctor::AdapterSource;
use emukeep_core::intent::{
    AdapterKind, Content, NativeEntry, NativeKey, SemanticEntry, Target, TargetCatalog, Value,
};
use emukeep_core::layout::LayoutPlan;

pub type OnOpen = std::rc::Rc<dyn Fn(&str, OpenFile) -> OpenFile>;

pub struct Hooking {
    pub registry: AdapterRegistry,
    pub on_open: OnOpen,
}

impl Hooking {
    pub fn new(
        registry: AdapterRegistry,
        on_open: impl Fn(&str, OpenFile) -> OpenFile + 'static,
    ) -> Self {
        Self {
            registry,
            on_open: std::rc::Rc::new(on_open),
        }
    }
}

impl TargetCatalog for Hooking {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        self.registry.kind(target)
    }

    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey> {
        self.registry.semantic_keys(target, entry)
    }

    fn game_id_problem(&self, target: &str, id: &str) -> Option<String> {
        self.registry.game_id_problem(target, id)
    }

    fn takes_native_entries(&self, target: &str) -> bool {
        self.registry.takes_native_entries(target)
    }

    fn declares_paths(&self, target: &str) -> bool {
        self.registry.declares_paths(target)
    }
}

impl AdapterSource for Hooking {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        Adapters::adapter(self, name, target)
    }
}

impl Adapters for Hooking {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        let inner = self.registry.adapter(name, target)?;
        Some(Box::new(Hooked {
            inner,
            on_open: self.on_open.clone(),
        }))
    }
}

struct Hooked {
    inner: Box<dyn Adapter>,
    on_open: OnOpen,
}

pub struct Drifting {
    pub inner: Box<dyn Codec>,
    pub reads: std::cell::Cell<usize>,
}

impl Drifting {
    pub fn of(open: OpenFile) -> OpenFile {
        OpenFile {
            codec: Box::new(Self {
                inner: open.codec,
                reads: std::cell::Cell::new(0),
            }),
            ..open
        }
    }
}

impl Codec for Drifting {
    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        self.inner.get(key)
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        self.inner.set(key, value)
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        self.inner.unset(key)
    }

    fn render(&self) -> &str {
        self.reads.set(self.reads.get() + 1);
        Box::leak(format!("{}<!-- {} -->", self.inner.render(), self.reads.get()).into_boxed_str())
    }
}

impl Adapter for Hooked {
    fn games_to_check_for_a_layout(&self, install: &Install) -> Result<Vec<String>, AdapterError> {
        self.inner.games_to_check_for_a_layout(install)
    }

    fn stage_layout_removal(
        &self,
        install: &Install,
        game: &str,
        files: &mut GameFiles,
    ) -> Result<Vec<RemovedLayout>, AdapterError> {
        let removed = self.inner.stage_layout_removal(install, game, files)?;
        files.settings = std::mem::take(&mut files.settings)
            .into_iter()
            .map(|file| {
                let name = file
                    .path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                (self.on_open)(&name, file)
            })
            .collect();
        Ok(removed)
    }

    fn layout_systems(&self) -> &'static [&'static str] {
        self.inner.layout_systems()
    }

    fn renders_hotkeys(&self) -> bool {
        self.inner.renders_hotkeys()
    }

    fn layout_needs_pad_id(&self) -> bool {
        self.inner.layout_needs_pad_id()
    }

    fn game_id_problem(&self, id: &str) -> Option<String> {
        self.inner.game_id_problem(id)
    }

    fn stage_layout(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        self.inner.stage_layout(install, plan, files)?;
        let staged = std::mem::take(&mut files.own);
        files.own = staged
            .into_iter()
            .map(|file| {
                let name = file
                    .path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                (self.on_open)(&name, file)
            })
            .collect();
        Ok(())
    }

    fn stage_layout_game(
        &self,
        install: &Install,
        game: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        self.inner.stage_layout_game(install, game, plan, files)
    }

    fn target(&self) -> &str {
        self.inner.target()
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        self.inner.shipped_table()
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        self.inner.flatpak_app()
    }

    fn installs(&self) -> Vec<Install> {
        self.inner.installs()
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        Ok((self.on_open)(file, self.inner.open(install, file)?))
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        self.inner.game_file(install, game, file)
    }

    fn game_settings(&self) -> GameSettings {
        self.inner.game_settings()
    }

    fn file_path(&self, install: &Install, file: &str) -> Result<PathBuf, AdapterError> {
        self.inner.file_path(install, file)
    }

    fn check_entries(
        &self,
        install: &Install,
        entries: &[&NativeEntry],
    ) -> Result<Vec<String>, AdapterError> {
        self.inner.check_entries(install, entries)
    }

    fn inherited(
        &self,
        global: &[NativeEntry],
        game: &str,
        own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        self.inner.inherited(global, game, own)
    }

    fn open_game(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<OpenFile, AdapterError> {
        Ok((self.on_open)(
            file,
            self.inner.open_game(install, game, file)?,
        ))
    }

    fn stage_content(
        &self,
        install: &Install,
        game: &str,
        files: &mut GameFiles,
        source: &Path,
        content: &Content,
        run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        self.inner
            .stage_content(install, game, files, source, content, run)
    }

    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        self.inner.check_run(install, run)
    }

    fn mirror(&self, entries: &[NativeEntry]) -> Result<Mirrored, AdapterError> {
        self.inner.mirror(entries)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        self.inner.is_running(processes)
    }

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        self.inner.probe_recipe(install)
    }

    fn id_rules(&self, install: &Install) -> Result<IdRules, AdapterError> {
        self.inner.id_rules(install)
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        self.inner.content_destination(files, relative)
    }
}

pub fn unsavable(open: OpenFile, under: &Path) -> OpenFile {
    OpenFile {
        path: under.join("not-a-folder/file"),
        ..open
    }
}

pub struct Forgetting {
    pub inner: Box<dyn Codec>,
    pub key: NativeKey,
}

impl Codec for Forgetting {
    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        if *key == self.key {
            return Ok(None);
        }
        self.inner.get(key)
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        self.inner.set(key, value)
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        self.inner.unset(key)
    }

    fn render(&self) -> &str {
        self.inner.render()
    }
}
