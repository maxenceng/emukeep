use std::collections::BTreeMap;

use super::rules::{GraphicPackPreset, GraphicPackRules};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AspectRatio {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetPick {
    pub category: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPresets {
    pub resolution: PresetPick,
    pub aspect: Option<PresetPick>,
}

impl ChosenPresets {
    pub fn presets(&self) -> BTreeMap<String, String> {
        std::iter::once(&self.resolution)
            .chain(&self.aspect)
            .map(|pick| (pick.category.clone(), pick.name.clone()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetChoice {
    Chosen(ChosenPresets),
    NoMatch,
}

fn pick(preset: &GraphicPackPreset) -> PresetPick {
    PresetPick {
        category: preset.category.clone(),
        name: preset.name.clone(),
    }
}

fn number(text: Option<&str>) -> Option<f64> {
    text?.trim().parse().ok()
}

impl GraphicPackRules {
    pub fn offers_sizes(&self) -> bool {
        self.presets().iter().any(|preset| {
            let named = preset.name.split_once('x').is_some_and(|(width, rest)| {
                !width.is_empty()
                    && width.chars().all(|c| c.is_ascii_digit())
                    && rest.starts_with(|c: char| c.is_ascii_digit())
            });
            named
                && number(self.variable(preset, "width")).is_some()
                && number(self.variable(preset, "height")).is_some()
        })
    }

    pub fn choose(&self, size: PixelSize, ratio: AspectRatio) -> PresetChoice {
        let label = format!("{}x{}", size.width, size.height);
        let resolution = self.presets().iter().find(|preset| {
            preset.name.starts_with(&label)
                && number(self.variable(preset, "width")) == Some(f64::from(size.width))
                && number(self.variable(preset, "height")) == Some(f64::from(size.height))
        });
        let Some(resolution) = resolution else {
            return PresetChoice::NoMatch;
        };
        let sides = |preset: &GraphicPackPreset| {
            Some((
                number(preset.variable("aspectRatioWidth"))?,
                number(preset.variable("aspectRatioHeight"))?,
            ))
        };
        let ratios: Vec<_> = self
            .presets()
            .iter()
            .filter(|preset| sides(preset).is_some())
            .collect();
        if ratios.is_empty() {
            return PresetChoice::Chosen(ChosenPresets {
                resolution: pick(resolution),
                aspect: None,
            });
        }
        let (wide, high) = (f64::from(ratio.width), f64::from(ratio.height));
        let matching = ratios.into_iter().find(|preset| {
            sides(preset).is_some_and(|(width, height)| width * high == height * wide)
        });
        match matching {
            Some(aspect) => PresetChoice::Chosen(ChosenPresets {
                resolution: pick(resolution),
                aspect: Some(pick(aspect)),
            }),
            None => PresetChoice::NoMatch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(category: &str, name: &str, variables: &[(&str, &str)]) -> String {
        let mut text = format!("[Preset]\nname = {name}\n");
        if !category.is_empty() {
            text.push_str(&format!("category = {category}\n"));
        }
        for (variable, value) in variables {
            text.push_str(&format!("${variable} = {value}\n"));
        }
        text.push('\n');
        text
    }

    fn resolution(name: &str, width: &str, height: &str) -> String {
        preset("Resolution", name, &[("width", width), ("height", height)])
    }

    fn aspect(name: &str, width: &str, height: &str) -> String {
        preset(
            "Aspect Ratio",
            name,
            &[("aspectRatioWidth", width), ("aspectRatioHeight", height)],
        )
    }

    fn rules(parts: &[String]) -> GraphicPackRules {
        GraphicPackRules::parse(&format!("[Definition]\nversion = 7\n\n{}", parts.concat()))
    }

    fn choose(
        rules: &GraphicPackRules,
        width: u32,
        height: u32,
        ratio: (u32, u32),
    ) -> PresetChoice {
        rules.choose(
            PixelSize { width, height },
            AspectRatio {
                width: ratio.0,
                height: ratio.1,
            },
        )
    }

    fn picked(category: &str, name: &str) -> PresetPick {
        PresetPick {
            category: category.into(),
            name: name.into(),
        }
    }

    #[test]
    fn a_plain_pack_gives_the_preset_named_after_the_size() {
        let pack = rules(&[
            resolution("1280x720 (HD)", "1280", "720"),
            resolution("1920x1080 (Full HD)", "1920", "1080"),
        ]);

        assert_eq!(
            choose(&pack, 1920, 1080, (16, 9)),
            PresetChoice::Chosen(ChosenPresets {
                resolution: picked("Resolution", "1920x1080 (Full HD)"),
                aspect: None,
            })
        );
    }

    #[test]
    fn a_size_the_pack_does_not_offer_is_no_match() {
        let pack = rules(&[resolution("1280x720", "1280", "720")]);

        assert_eq!(choose(&pack, 1920, 1080, (16, 9)), PresetChoice::NoMatch);
        assert_eq!(
            choose(&rules(&[]), 1920, 1080, (16, 9)),
            PresetChoice::NoMatch
        );
    }

    #[test]
    fn a_name_that_starts_with_the_size_and_sets_another_is_not_a_match() {
        let pack = rules(&[
            resolution("1920x1080 (typo)", "1920", "1081"),
            resolution("1920x10800", "1920", "10800"),
            resolution("1920x1080 (real)", "1920", "1080"),
        ]);

        let PresetChoice::Chosen(chosen) = choose(&pack, 1920, 1080, (16, 9)) else {
            panic!("a match");
        };
        assert_eq!(chosen.resolution.name, "1920x1080 (real)");
    }

    #[test]
    fn a_preset_that_sets_no_size_has_the_one_of_the_default_section() {
        let pack = GraphicPackRules::parse(
            "[Default]\n$width = 1280\n$height = 720\n\n[Preset]\nname = ---- 16:9 ----\n\n\
             [Preset]\nname = 1280x720 (HD, Default)\n\n[Preset]\nname = 1920x1080\n",
        );

        let PresetChoice::Chosen(chosen) = choose(&pack, 1280, 720, (16, 9)) else {
            panic!("a match");
        };
        assert_eq!(chosen.resolution.name, "1280x720 (HD, Default)");
        assert_eq!(
            choose(&pack, 1920, 1080, (16, 9)),
            PresetChoice::NoMatch,
            "its name is the size, and the size it gives is the default one"
        );
    }

    #[test]
    fn a_size_a_pack_gives_twice_is_the_first_in_the_file() {
        let pack = rules(&[
            resolution("1920x1080 (plain)", "1920", "1080"),
            resolution("1920x1080 (with a fix)", "1920", "1080"),
        ]);

        let PresetChoice::Chosen(chosen) = choose(&pack, 1920, 1080, (16, 9)) else {
            panic!("a match");
        };
        assert_eq!(chosen.resolution.name, "1920x1080 (plain)");
    }

    #[test]
    fn a_heading_preset_is_not_a_size() {
        let pack = rules(&[
            preset("Resolution", "---- Ultra wide 21:9 ----", &[]),
            preset(
                "Resolution",
                "--- 3440x1440 ---",
                &[("width", "3440"), ("height", "1440")],
            ),
            resolution("3440x1440 (Ultrawide)", "3440", "1440"),
        ]);

        let PresetChoice::Chosen(chosen) = choose(&pack, 3440, 1440, (21, 9)) else {
            panic!("a match");
        };
        assert_eq!(chosen.resolution.name, "3440x1440 (Ultrawide)");
    }

    #[test]
    fn a_pack_with_an_aspect_category_gives_the_preset_of_the_matching_ratio_too() {
        let pack = rules(&[
            aspect("16:9 (Default)", "16", "9"),
            aspect("16:10", "16", "10"),
            aspect("21:9", "21", "9"),
            resolution("1280x800", "1280", "800"),
            resolution("1920x1080", "1920", "1080"),
        ]);

        let chosen = choose(&pack, 1280, 800, (16, 10));

        let PresetChoice::Chosen(chosen) = chosen else {
            panic!("a match");
        };
        assert_eq!(chosen.resolution, picked("Resolution", "1280x800"));
        assert_eq!(chosen.aspect, Some(picked("Aspect Ratio", "16:10")));
        assert_eq!(
            chosen.presets(),
            BTreeMap::from([
                ("Resolution".to_owned(), "1280x800".to_owned()),
                ("Aspect Ratio".to_owned(), "16:10".to_owned()),
            ])
        );
        let PresetChoice::Chosen(wide) = choose(&pack, 1920, 1080, (32, 18)) else {
            panic!("a match");
        };
        assert_eq!(wide.aspect, Some(picked("Aspect Ratio", "16:9 (Default)")));
    }

    #[test]
    fn a_ratio_the_aspect_category_lacks_is_no_match_even_when_the_size_is_there() {
        let pack = rules(&[
            aspect("16:9", "16", "9"),
            resolution("3440x1440", "3440", "1440"),
        ]);

        assert_eq!(choose(&pack, 3440, 1440, (21, 9)), PresetChoice::NoMatch);
    }
}
