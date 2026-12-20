//! Adapters with a hook on every file they open: how a test makes a file that cannot be saved,
//! or a codec that forgets what was saved. Nothing here reads a real user config.

use std::path::{Path, PathBuf};

use emukeep_core::adapters::Adapter;
use emukeep_core::adapters::codec::{Codec, CodecError};
use emukeep_core::adapters::version::VersionTables;
use emukeep_core::adapters::{
    AdapterError, AdapterRegistry, GameFiles, IdRules, Install, Mirrored, OpenFile, ProbeRecipe,
    ProcessList, Run, RunState, Unsupported,
};
use emukeep_core::apply::Adapters;
use emukeep_core::doctor::AdapterSource;
use emukeep_core::intent::{
    AdapterKind, Content, NativeEntry, NativeKey, SemanticEntry, Target, TargetCatalog, Value,
};

/// What a hooked adapter does to a file it has opened, given its logical name.
pub type OnOpen = std::rc::Rc<dyn Fn(&str, OpenFile) -> OpenFile>;

/// The registry's adapters, each with `on_open` applied to every file it opens: how a test makes
/// a file that cannot be saved, or a codec that forgets what was saved.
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

impl Adapter for Hooked {
    fn target(&self) -> &str {
        self.inner.target()
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        self.inner.version_tables()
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

    fn game_settings(&self) -> Option<&'static str> {
        self.inner.game_settings()
    }

    fn several_game_files(&self) -> bool {
        self.inner.several_game_files()
    }

    fn file_path(&self, install: &Install, file: &str) -> Option<PathBuf> {
        self.inner.file_path(install, file)
    }

    fn table_key(&self, key: &NativeKey) -> NativeKey {
        self.inner.table_key(key)
    }

    fn inherited(
        &self,
        global: &[NativeEntry],
        game: &str,
        own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        self.inner.inherited(global, game, own)
    }

    fn run_warnings(&self, install: &Install, run: &Run<'_>) -> Vec<String> {
        self.inner.run_warnings(install, run)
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

    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<(), AdapterError> {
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

    fn id_rules(&self, install: &Install) -> Result<IdRules, Unsupported> {
        self.inner.id_rules(install)
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        self.inner.content_destination(files, relative)
    }
}

/// A file whose path cannot be written: a path under a file, which has no folder to be made in.
pub fn unsavable(open: OpenFile, under: &Path) -> OpenFile {
    OpenFile {
        path: under.join("not-a-folder/file"),
        ..open
    }
}

/// A codec that reads `key` as absent, as a target does that drops what it does not accept.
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
