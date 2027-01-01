use std::path::Path;

use super::{AdapterError, CONFIG, CemuAdapter, GAME_FILE, Install};
use crate::adapters::codec::{self, Format};
use crate::adapters::prune::{files_named, text_if_there};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, Reference, WhenEmpty,
};
use crate::intent::{NativeKey, Value};

enum Builtin {
    Bool(bool),
    Int(i64),
    Choice(&'static [&'static str], usize),
    Global,
}

const BUILTIN: [(&str, &str, Builtin); 7] = [
    ("General", "loadSharedLibraries", Builtin::Bool(true)),
    ("General", "startWithPadView", Builtin::Bool(false)),
    ("Graphics", "graphics_api", Builtin::Global),
    (
        "Graphics",
        "accurateShaderMul",
        Builtin::Choice(&["false", "true"], 1),
    ),
    ("Audio", "disableAudio", Builtin::Bool(false)),
    ("CPU", "threadQuantum", Builtin::Int(45000)),
    (
        "CPU",
        "cpuMode",
        Builtin::Choice(
            &[
                "Single-core interpreter",
                "Single-core recompiler",
                "Dual-core recompiler",
                "Multi-core recompiler",
                "Auto",
            ],
            4,
        ),
    ),
];

impl CemuAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        let global = global_api(&self.name, &location.config_file())?;
        let controllers = location.controller_profiles();
        let mut found = PerGame::default();
        for path in files_named(&location.game_profiles(), "ini")? {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            let Some(text) = text_if_there(&self.name, GAME_FILE, &path)? else {
                continue;
            };
            let codec = match super::profile::GameProfile::open(GAME_FILE, &text) {
                Ok(codec) => Box::new(codec) as Box<dyn codec::Codec>,
                Err(err) => {
                    found.warnings.push(format!(
                        "{} left alone, it cannot be read: {err}",
                        path.display()
                    ));
                    continue;
                }
            };
            let when_empty = match location.shipped_profile(self.runtime.as_ref(), &id) {
                Ok(None) => WhenEmpty::Delete,
                Ok(Some(_)) => WhenEmpty::Keep(
                    "Cemu ships a profile for this title, which it would read instead".to_owned(),
                ),
                Err(err) => WhenEmpty::Keep(format!(
                    "whether Cemu ships a profile for this title cannot be told: {err}"
                )),
            };
            let keys = keys_of(codec.as_ref(), &controllers, global.as_ref(), when_empty)?;
            found.files.push(GameFile {
                game: id.clone(),
                reach: vec![Reach {
                    file: GAME_FILE.to_owned(),
                    game: Some(id),
                }],
                file: OpenFile {
                    path,
                    original: text,
                    codec,
                },
                reading: Reading::Keys(keys),
            });
        }
        Ok(Some(found))
    }
}

fn global_api(target: &str, path: &Path) -> Result<Option<Value>, AdapterError> {
    let Some(text) = text_if_there(target, CONFIG, path)? else {
        return Ok(None);
    };
    let file = codec::open(Format::Xml, CONFIG, &text)?;
    Ok(file.get(&NativeKey::new(CONFIG, Some("content/Graphic"), "api"))?)
}

fn keys_of(
    file: &dyn codec::Codec,
    controllers: &Path,
    global: Option<&Value>,
    when_empty: WhenEmpty,
) -> Result<Keys, AdapterError> {
    let mut overrides = Vec::new();
    let mut references = Vec::new();
    let mut seen = Vec::new();
    for held in file.keys() {
        let Some(section) = held.section.as_deref() else {
            continue;
        };
        let spelled = (section.to_ascii_lowercase(), held.key.to_ascii_lowercase());
        if seen.contains(&spelled) {
            continue;
        }
        seen.push(spelled);
        let native = NativeKey::new(GAME_FILE, Some(section), &held.key);
        let Some(value) = file.get(&native)? else {
            continue;
        };
        if section.eq_ignore_ascii_case("Controller") && is_controller(&held.key) {
            let name = text_of(&value);
            if name.is_empty() {
                continue;
            }
            references.push(Reference {
                key: native,
                exists: has_profile(controllers, &name),
                profile: name,
                looked_in: controllers.to_owned(),
            });
            continue;
        }
        let Some((_, _, builtin)) = BUILTIN
            .iter()
            .find(|(s, k, _)| section.eq_ignore_ascii_case(s) && held.key.eq_ignore_ascii_case(k))
        else {
            continue;
        };
        let Some(read) = read_as(builtin, &value) else {
            continue;
        };
        overrides.push(Override {
            fallback: fallback(builtin, global),
            key: native,
            value: read,
        });
    }
    Ok(Keys {
        overrides,
        references,
        when_empty,
    })
}

fn is_controller(key: &str) -> bool {
    key.get(..10)
        .is_some_and(|head| head.eq_ignore_ascii_case("controller"))
        && key[10..].len() == 1
        && matches!(key.as_bytes()[10], b'1'..=b'8')
}

fn has_profile(folder: &Path, name: &str) -> bool {
    let base = folder.join(name);
    ["xml", "txt"]
        .iter()
        .any(|extension| base.with_extension(extension).exists())
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
        Value::Boolean(flag) => flag.to_string(),
    }
}

fn read_as(builtin: &Builtin, held: &Value) -> Option<Value> {
    match builtin {
        Builtin::Bool(_) => as_bool(held).map(Value::Boolean),
        Builtin::Int(_) => match held {
            Value::Integer(number) => Some(Value::Integer(*number)),
            _ => None,
        },
        Builtin::Choice(names, _) => {
            choice(names, held).map(|at| Value::String(names[at].to_owned()))
        }
        Builtin::Global => match held {
            Value::Integer(number) => Some(Value::Integer(*number)),
            _ => None,
        },
    }
}

fn fallback(builtin: &Builtin, global: Option<&Value>) -> Fallback {
    match builtin {
        Builtin::Bool(default) => Fallback::Reads(Value::Boolean(*default)),
        Builtin::Int(default) => Fallback::Reads(Value::Integer(*default)),
        Builtin::Choice(names, default) => {
            Fallback::Reads(Value::String(names[*default].to_owned()))
        }
        Builtin::Global => match global {
            Some(value) => Fallback::Reads(value.clone()),
            None => Fallback::Unknown(
                "settings.xml holds no graphics API, so Cemu's own default decides".to_owned(),
            ),
        },
    }
}

fn as_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Boolean(flag) => Some(*flag),
        Value::Integer(0) => Some(false),
        Value::Integer(1) => Some(true),
        Value::String(text) if text.eq_ignore_ascii_case("true") => Some(true),
        Value::String(text) if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    }
}

fn choice(names: &[&str], value: &Value) -> Option<usize> {
    let text = text_of(value);
    names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(&text))
        .or_else(|| text.parse::<usize>().ok().filter(|at| *at < names.len()))
}
