//! Reading the controller entries of `emukeep.toml`: layouts, the hotkey set and the player order.
//! Every name is checked as it is read, and a refusal lists the names that are valid.

use std::collections::BTreeMap;

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::{Element, Hotkey, HotkeyEntry, Layout, Motion, Nintendo, Override};
use super::{Loader, Source};
use crate::layout::{self, Kind, System};

impl Loader<'_> {
    pub(super) fn layouts(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(layouts) = self.table(source, "layout", value) else {
            return;
        };
        for (name, fields) in layouts.iter() {
            let Some(fields) = self.table(source, &format!("layout.{}", name.get_ref()), fields)
            else {
                continue;
            };
            let Some(system) = layout::system(name.get_ref()) else {
                self.problem(
                    source.place(name.span()),
                    format!(
                        "`{}` is not a system with a layout: expected {}",
                        name.get_ref(),
                        layout::system_names()
                    ),
                );
                continue;
            };
            let mut layout = Layout {
                system: system.name.to_owned(),
                nintendo: None,
                keep_keyboard: None,
                motion: None,
                controls: BTreeMap::new(),
                families: BTreeMap::new(),
                games: BTreeMap::new(),
                at: source.place(name.span()),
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
                                "positions" => Some(Nintendo::Positions),
                                "labels" => Some(Nintendo::Labels),
                                _ => None,
                            },
                        );
                    }
                    "keep_keyboard" => {
                        layout.keep_keyboard = self.boolean(source, "keep_keyboard", value);
                    }
                    "motion" => layout.motion = self.motion(source, system, value),
                    "family" => layout.families = self.overrides(source, system, value, true),
                    "game" => layout.games = self.overrides(source, system, value, false),
                    control => {
                        if let Some(element) = self.control(source, system, (field, value)) {
                            layout.controls.insert(control.to_owned(), element);
                        }
                    }
                }
            }
            self.layouts.push(layout);
        }
    }

    /// The motion source of a layout, a family or a game: refused for a system with no motion,
    /// and for a source a target of the system cannot read.
    fn motion(
        &mut self,
        source: &Source,
        system: &System,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<Motion> {
        let motion = self.choice(
            source,
            "motion",
            value,
            "\"pad\", \"dsu\" or \"off\"",
            Motion::named,
        )?;
        let problem = if !layout::has_motion(system.name) {
            Some(format!(
                "`{}` has no motion: a motion source is for {}",
                system.name,
                layout::motion_systems()
            ))
        } else {
            self.catalog.layout_motion_problem(system.name, motion)
        };
        if let Some(problem) = problem {
            self.problem(source.place(value.span()), problem);
            return None;
        }
        Some(motion)
    }

    /// The `family` or `game` table of a layout: the controls and the motion each named family
    /// or game changes.
    fn overrides(
        &mut self,
        source: &Source,
        system: &System,
        value: &Spanned<DeValue<'_>>,
        families: bool,
    ) -> BTreeMap<String, Override> {
        let kind = if families { "family" } else { "game" };
        let mut out = BTreeMap::new();
        let Some(table) = self.table(source, kind, value) else {
            return out;
        };
        for (name, controls) in table.iter() {
            let id = name.get_ref().to_string();
            let problem = if families {
                layout::family_problem(&id)
            } else {
                self.catalog
                    .layout_game_id_problem(system.name, &id)
                    .map(|why| format!("game `{id}` of layout `{}`: {why}", system.name))
            };
            if let Some(problem) = problem {
                self.problem(source.place(name.span()), problem);
                continue;
            }
            let Some(controls) = self.table(source, &format!("{kind}.{id}"), controls) else {
                continue;
            };
            let mut changes = Override::default();
            for item in controls.iter() {
                if item.0.get_ref() == "motion" {
                    changes.motion = self.motion(source, system, item.1);
                } else if let Some(element) = self.control(source, system, item) {
                    changes
                        .controls
                        .insert(item.0.get_ref().to_string(), element);
                }
            }
            out.insert(id, changes);
        }
        out
    }

    /// One control of a layout and the element it is given, refused when the system has no such
    /// control, the element is unknown, or it is not the kind the control takes.
    fn control(
        &mut self,
        source: &Source,
        system: &System,
        (name, value): super::Item<'_>,
    ) -> Option<Element> {
        let Some(control) = system.control(name.get_ref()) else {
            self.problem(
                source.place(name.span()),
                format!(
                    "`{}` is not a control of `{}`: expected {}",
                    name.get_ref(),
                    system.name,
                    system.control_names()
                ),
            );
            return None;
        };
        let element = self.choice(
            source,
            control.name,
            value,
            "an SDL3 positional element such as south, l1 or left_stick",
            Element::named,
        )?;
        if let Some(problem) = layout::element_problem(control, element) {
            self.problem(source.place(value.span()), problem);
            return None;
        }
        debug_assert!(matches!(control.kind, Kind::Button | Kind::Stick));
        Some(element)
    }

    pub(super) fn hotkeys(
        &mut self,
        source: &Source,
        key: &Spanned<std::borrow::Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) {
        let Some(table) = self.table(source, "hotkeys", value) else {
            return;
        };
        let mut combos = BTreeMap::new();
        for (action, combo) in table.iter() {
            let name = action.get_ref();
            let Some(hotkey) = Hotkey::named(name) else {
                self.problem(
                    source.place(action.span()),
                    format!("`{name}` is not a hotkey: expected {}", Hotkey::names()),
                );
                continue;
            };
            if let Some(buttons) = self.combo(source, name, combo) {
                combos.insert(hotkey, buttons);
            }
        }
        self.hotkeys = Some(HotkeyEntry {
            combos,
            at: source.place(key.span()),
        });
    }

    /// The buttons of one combo: a list of at least one element, none of them a whole stick.
    fn combo(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<Vec<Element>> {
        let DeValue::Array(items) = value.get_ref() else {
            self.problem(
                source.place(value.span()),
                format!("`{name}` must be a list of elements such as [\"back\", \"start\"]"),
            );
            return None;
        };
        if items.is_empty() {
            self.problem(
                source.place(value.span()),
                format!("`{name}` is empty: a combo holds at least one button"),
            );
            return None;
        }
        let mut buttons = Vec::new();
        let mut valid = true;
        for item in items.iter() {
            let Some(text) = self.string(source, name, item) else {
                valid = false;
                continue;
            };
            match Element::named(&text) {
                Some(element) if !element.is_stick() => buttons.push(element),
                Some(_) => {
                    valid = false;
                    self.problem(
                        source.place(item.span()),
                        format!("`{name}` has `{text}`: a whole stick is not a button of a combo"),
                    );
                }
                None => {
                    valid = false;
                    self.problem(
                        source.place(item.span()),
                        format!(
                            "`{name}` has `{text}`: expected an SDL3 positional element such as south, l1 or back"
                        ),
                    );
                }
            }
        }
        valid.then_some(buttons)
    }

    pub(super) fn players(
        &mut self,
        source: &Source,
        key: &Spanned<std::borrow::Cow<'_, str>>,
        value: &Spanned<DeValue<'_>>,
    ) {
        let DeValue::Array(items) = value.get_ref() else {
            self.problem(
                source.place(key.span()),
                "`players` must be a list of families such as [\"playstation\", \"xbox\"]",
            );
            return;
        };
        for item in items.iter() {
            let Some(family) = self.string(source, "players", item) else {
                continue;
            };
            match layout::family_problem(&family) {
                Some(problem) => self.problem(source.place(item.span()), problem),
                None => self.players.push(family),
            }
        }
    }
}
