//! Reading `emukeep.toml`: frontend entries, display profiles and layouts.

use std::collections::BTreeMap;
use std::path::PathBuf;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::super::catalog::AdapterKind;
use super::super::model::{
    Aspect, Device, DisplayProfile, Element, GpuClass, Layout, NintendoButtons, ProfileMatch,
    RenderTarget, Scope, TargetKind,
};
use super::super::problem::Place;
use super::{Loader, SHARED_FILE, Source};

impl Loader<'_> {
    pub(super) fn load_shared(&mut self) {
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
                match file.get_ref().as_ref() {
                    "place" => {
                        self.content_item(source, &target, &Scope::Global, (file, value));
                    }
                    // A frontend has no format knowledge of content to turn on.
                    "enable" => self.problem(
                        source.place(file.span()),
                        format!("`{target}` is a frontend, which only takes files it places: `place` them instead of `enable`"),
                    ),
                    file_name => {
                        self.native_file(source, &target, &Scope::Global, file_name, value);
                    }
                }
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
