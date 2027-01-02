# 17. Codecs splice bytes and refuse what they cannot keep

Status: accepted

## Context

The files emukeep edits belong to the emulators and to the user: comments, odd spacing, line endings,
a byte order mark, Gecko codes, hand-added trailing commas. A general parser that re-serialises a file
would not keep them. The real files use a narrow subset of each format.

## Decision

- **A codec indexes each entry with its byte span and splices only what an edit touches**
  (`adapters/codec`). A file with no edits renders byte-identical by construction. A refused file or
  edit renders nothing. An offset always sits on a character boundary, as it comes from scanning for
  ASCII delimiters (`adapters/codec/text.rs`).
- **The scanners are emukeep's own, except TOML's**, which uses `toml_edit` only for its parser and
  the span it reports for every key and value. The document is never re-serialised.
- **What a scanner cannot edit safely is refused with its line, never guessed at.** In YAML: flow
  collections other than an empty `[]` or `{}`, anchors, aliases, tags, multi-line scalars, tab
  indentation and several documents. `{a: 1}` would otherwise read as a key named `{a`, and an edit
  beside it would break the file. Reading without editing is another mode
  ([ADR 12](0012-rpcs3-and-shadps4-have-adapters-of-their-own.md)).
- **A name that appears twice is refused.** An edit would fix only one of the two, and in a shell file
  which one wins depends on the order the shell reads them. In plain INI a repeated key is a list, read
  and written whole (`get_all`, `set_all`); setting it as one value is refused.
- **A shell file that holds a command is refused whole.** A word the shell expands (`$`, a backtick or
  a leading `~` outside single quotes, or `~` after `:` in a bare word) is neither read nor rewritten,
  as what it holds depends on the shell that reads it. It may be unset.
- **JSON keeps trailing commas and refuses comments.** Hand-edited files have trailing commas and an
  editor must keep them. Comments are not JSON.
- **Only the keys named change.** Ryubing's `version` is never raised, for one.
- **A value already held changes no byte** (`Codec::set`, `set_all`, `set_list`). Dolphin's `True`
  counts as the boolean `true`. The one exception is Qt-INI: a held value with `key\default=true` still
  gets `key\default=false`, because Qt ignores the value until then.
- **`get` and `get_saved` differ on Qt's default flag.** `get` sees nothing for a key marked default,
  as Qt does. `get_saved` returns the value and the flag, because the build that saved the file wrote
  its own default there and so holds that value, which `check-update` reads back.
- **Eden's per-game file is a format of its own** (`Format::QtIniGame`, `codec/keyvalue/game.rs`). A
  set writes `key\use_global=false`, `key\default=false` and the key. An unset writes
  `use_global=true`, as Eden's unticked box does, so the game follows the global value again. The
  player keys a layout writes are the exception: they are written in the plain form
  ([ADR 34](0034-apply-undoes-a-games-eden-layout-taken-out-of-the-intent.md)).
- **An XML path number is honoured only when it names a sibling or the next free one** (`element_names`
  in `codec/xml/mod.rs`). Dropping another number would write to an element the path does not name.
- **A codec works on text in memory and ignores the `file` of a key.** Opening the right file, which
  for a per-game file the key alone does not name, is the adapter's job.
- **The texts of an XML file's elements are read in one pass,** as reading each by its number would search
  the list again every time (`adapters/codec/xml/elements.rs`).
- **A `mods.json` whose `mods` is not a list is refused before its items are walked**
  (`adapters/ryubing/mods.rs` `turn_on`). The codec refuses a path through an item past the end of a list,
  which ends the walk, but takes a path through an object as not there, so the walk would never end in an
  object.

## Consequences

- A valid file can be refused: a YAML config with anchors, or a Ryubing `Config.json` with comments,
  which Ryubing itself allows
  ([research](../research/6-ryubing-config-and-emudeck.md)).
- TOML takes a new plain value anywhere a value already is, but no key can be added to or removed from
  an inline table, an array or a dotted-key table, no table can be removed and no section can be added
  below an array-of-tables item.
- A new format or construct means scanner work, with a golden test that no other byte moves.
