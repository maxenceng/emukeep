# Cemu: facts from the code's comments

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.
A fact here was not checked again against upstream unless it says so. Paths are under `crates/emukeep-core/src`.

## Version and folders

- `BUILD_VERSION_WITH_NAME_STRING` is `Cemu <major>.<minor>` (`src/Common/version.h`), `Cemu 2.6` for the last release, a string of its own in the binary. A build made without a version has its commit hash after the name (`adapters/cemu/binary.rs`).
- The metainfo of the 2.6 AppImage lists releases only up to 2.0. So does a package's.
- Config is `$XDG_CONFIG_HOME/Cemu`, data (graphic packs, MLC) `$XDG_DATA_HOME/Cemu`. Each variable counts when set and not empty, even if relative (`CemuApp::DeterminePaths`). The Flatpak has its own under `~/.var/app`. What Cemu ships is in `share/Cemu` of the install (`adapters/cemu/installs.rs`).
- A `portable` folder beside the executable turns on portable mode.
- Two shipped game profiles (`gameProfiles/default`) have a comment that is not UTF-8 (`read_shipped`).

## INI reader (`adapters/cemu/ini.rs`)

`util/IniParser/IniParser.cpp` reads game profiles and `rules.txt`.

- Any run of line breaks is one. A line is trimmed of spaces and tabs and cut at the first `#` or `;` outside double quotes.
- `[section]` is the text up to the first `]`, not trimmed. Otherwise `name = value`, split at the first `=`.
- A name has no space, `[`, `]`, control or non-ASCII character. A quoted value must end with a quote, and both are dropped. A quote cannot be escaped.
- A bad line, or an option before the first section, is skipped.
- Names ignore ASCII case. A name repeated in a section is read from its first line. A repeated section is read in turn, so the later one wins.

## Game profiles

- `GameProfile::Load` reads `gameProfiles/<title id, {:016x}>.ini`, else the shipped `gameProfiles/default/<title id>.ini`. The two are never merged (same at v2.0-94, v2.6 and master).
- A key the user's file lacks is the built-in value of `GameProfile::ResetOptional` and `ActiveSettings`. Only `graphics_api` comes from `settings.xml` (`<Graphic><api>`). The built-in values are in `adapters/cemu/prune.rs`, `BUILTIN`.
- `precompiledShaders` is parsed and then ignored (`ActiveSettings::GetPrecompiledShadersOption`).
- `[Controller] controller1` to `controller8` name controller profiles and count from 1.
- A named profile is `controllerProfiles/<name>.xml` (the `.xml` extension is forced), or a `.txt` that is migrated. A missing one is skipped (`InputManager::load`).

## Controller profiles

- Eight players (`InputManager::kMaxController`): `controllerProfiles/controller0.xml` to `controller7.xml`.
- `<mapping>` numbers run up to the GamePad's button count (`VPADController::kButtonId_Max`, which counts the first, 1, as the first button) (`adapters/cemu/keys.rs`).
- The Pro Controller has Home at mapping 11, so the GamePad numbers from there up move by one (`adapters/cemu/layout.rs`, `number`).
- Cemu's default axis deadzone is 0.25.
- `<uuid>` is `<index>_<SDL_GUIDToString>`, CRC included, the index counting connected pads of that GUID. Cemu compares the text. `<display_name>` is the pad's own name bytes, which need not be UTF-8.
- Cemu 2.6 gives a game a controller for every loaded profile that has a `<type>`, whether the pad is there or not (`adapters/cemu/unplug.rs`).
- The DSU block emukeep writes for motion (slot 0 at 127.0.0.1:26760) has the form of EmuDeck's own gyro
  profile, a `DSUController` beside the SDL controller (`adapters/cemu/layout.rs`).

## Graphic packs in `settings.xml` (`adapters/cemu/packs/settings.rs`)

- `CemuConfig::Load` and `GraphicPack2::LoadGraphicPack`: a pack with no `<Entry>` is off unless its `rules.txt` has `default = 1`. An entry is on unless `disabled="true"`. `disabled` is read by tinyxml2 `BoolAttribute`: a number other than 0, or `true`.
- Entry paths are compared after `lexically_normal`, relative to the data folder or absolute.
- Older builds wrote `<filename>` as an element. Cemu still reads it, and reads it before a second entry. Cemu merges two entries of one pack.
- A preset with no category is a `<Preset>` with no `<category>`. Cemu reads the first `<Preset>` of a category.
- A pack is any folder under `graphicPacks/` holding a `rules.txt`. Cemu's downloader owns and replaces `graphicPacks/downloadedGraphicPacks/`.

## `rules.txt` presets (`adapters/cemu/rules.rs`, `choose.rs`)

- `GraphicPack2::GraphicPack2`: a `[Preset]` needs `name`, and may have `category` and `condition`. A preset with no name is skipped.
- A variable is an option whose name starts with `$`, with a type after `:` (`$width:int`). `[Default]` gives the value a preset does not set.
- Cemu evaluates `condition`, and drops a preset whose variables it fails to evaluate.
- A resolution preset is named after its size (`1920x1080 (Full HD)`) and sets `$width` and `$height`. Packs often leave both out of the preset for the game's own size.
- Packs use headings such as `---- Ultra wide 21:9 ----` as preset names.
- An aspect category's presets set `$aspectRatioWidth` and `$aspectRatioHeight`.
