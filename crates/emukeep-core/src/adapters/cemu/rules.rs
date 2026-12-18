//! A graphic pack's `rules.txt`: the presets it offers, as Cemu reads them
//! (`GraphicPack2::GraphicPack2`). The file is read with Cemu's INI reader ([`ini`]); a
//! `[Preset]` section needs a `name`, and its `category` (none: the pack's uncategorised presets)
//! and `condition` are optional. The variables a preset sets are the options whose name starts
//! with `$`, the type after a `:` left out (`$width:int`).
//!
//! What Cemu does with a preset beyond reading it is not done here: a `condition` is not
//! evaluated, and a preset whose variables Cemu fails to evaluate, which it then drops, is read
//! as any other.

use super::ini;

/// One `[Preset]` of a `rules.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicPackPreset {
    /// The category the preset is chosen in; empty for a pack's uncategorised presets.
    pub category: String,
    pub name: String,
    /// When the pack offers the preset only beside another: an expression Cemu evaluates over
    /// the variables of the presets chosen, which emukeep does not.
    pub condition: Option<String>,
    variables: Vec<(String, String)>,
}

impl GraphicPackPreset {
    /// The value the preset gives the variable `name` (written without its `$`), as text; the
    /// first line of that name when it is given twice.
    pub fn variable(&self, name: &str) -> Option<&str> {
        first(&self.variables, name)
    }
}

fn first<'a>(variables: &'a [(String, String)], name: &str) -> Option<&'a str> {
    variables
        .iter()
        .find(|(variable, _)| variable == name)
        .map(|(_, value)| value.as_str())
}

/// The variables `section` sets: its options whose name starts with `$`.
fn variables(section: &ini::Section) -> Vec<(String, String)> {
    section
        .options
        .iter()
        .filter_map(|(name, value)| {
            let name = name.strip_prefix('$')?;
            let name = name.split_once(':').map_or(name, |(name, _)| name);
            Some((name.trim().to_owned(), value.clone()))
        })
        .collect()
}

/// The presets of a graphic pack's `rules.txt`, in the order the file gives them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicPackRules {
    presets: Vec<GraphicPackPreset>,
    /// The variables of `[Default]`, which hold where no chosen preset sets them.
    defaults: Vec<(String, String)>,
}

impl GraphicPackRules {
    /// The presets `text`, the content of a `rules.txt`, offers. A `[Preset]` with no `name`,
    /// which Cemu skips, is not one.
    pub fn parse(text: &str) -> Self {
        let sections = ini::parse(text);
        let defaults = sections
            .iter()
            .filter(|section| section.is("Default"))
            .flat_map(variables)
            .collect();
        let presets = sections
            .iter()
            .filter(|section| section.is("Preset"))
            .filter_map(|section| {
                let value = |name: &str| section.find(name).map(|(_, value)| value.clone());
                Some(GraphicPackPreset {
                    category: value("category").unwrap_or_default(),
                    name: value("name")?,
                    condition: value("condition"),
                    variables: variables(section),
                })
            })
            .collect();
        Self { presets, defaults }
    }

    /// The value of the variable `name` (written without its `$`) with `preset` chosen: the
    /// preset's own, else the one `[Default]` gives.
    pub fn variable<'a>(&'a self, preset: &'a GraphicPackPreset, name: &str) -> Option<&'a str> {
        preset
            .variable(name)
            .or_else(|| first(&self.defaults, name))
    }

    pub fn presets(&self) -> &[GraphicPackPreset] {
        &self.presets
    }

    /// The preset `name` of `category`, the first of them when the file gives it twice.
    pub fn preset(&self, category: &str, name: &str) -> Option<&GraphicPackPreset> {
        self.presets
            .iter()
            .find(|preset| preset.category == category && preset.name == name)
    }

    /// Whether the pack has presets in `category`.
    pub fn has_category(&self, category: &str) -> bool {
        self.presets
            .iter()
            .any(|preset| preset.category == category)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "[Definition]\ntitleIds = 00050000101c9500\nname = Graphics\nversion = 7\n\n[Default]\n$width = 1280\n\n[Preset]\nname = 16:9 (Default)\ncategory = Aspect Ratio\n$aspectRatioWidth = 16\n$aspectRatioHeight = 9\n\n[Preset]\nname = 1920x1080 (Full HD)\ncategory = Resolution\ncondition = (($aspectRatioWidth - 16) == 0)\n$width:int = 1920\n$height = 1080\n\n[preset]\nname = Plain\n\n[Preset]\ncategory = Orphan\n";

    #[test]
    fn the_presets_are_read_in_order_with_category_condition_and_variables() {
        let rules = GraphicPackRules::parse(RULES);

        let names: Vec<_> = rules
            .presets()
            .iter()
            .map(|p| (p.category.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Aspect Ratio", "16:9 (Default)"),
                ("Resolution", "1920x1080 (Full HD)"),
                ("", "Plain"),
            ],
            "a preset with no name is skipped and a section is matched without case"
        );
        let full_hd = &rules.presets()[1];
        assert_eq!(
            full_hd.condition.as_deref(),
            Some("(($aspectRatioWidth - 16) == 0)")
        );
        assert_eq!(
            full_hd.variable("width"),
            Some("1920"),
            "the type is left out"
        );
        assert_eq!(full_hd.variable("height"), Some("1080"));
        assert_eq!(full_hd.variable("depth"), None);
        assert_eq!(rules.presets()[2].condition, None);
    }

    #[test]
    fn a_preset_is_found_by_its_category_and_name_and_a_category_by_any_of_its_presets() {
        let rules = GraphicPackRules::parse(RULES);

        assert!(rules.preset("Resolution", "1920x1080 (Full HD)").is_some());
        assert!(rules.preset("", "Plain").is_some());
        assert!(rules.preset("Resolution", "Plain").is_none());
        assert!(
            rules.preset("Resolution", "1920x1080").is_none(),
            "the whole name"
        );
        assert!(rules.has_category("Aspect Ratio"));
        assert!(rules.has_category(""));
        assert!(!rules.has_category("Orphan"));
    }

    #[test]
    fn text_with_no_preset_has_none() {
        assert!(GraphicPackRules::parse("").presets().is_empty());
        assert!(
            GraphicPackRules::parse("[Definition]\nversion = 7\n")
                .presets()
                .is_empty()
        );
    }
}
