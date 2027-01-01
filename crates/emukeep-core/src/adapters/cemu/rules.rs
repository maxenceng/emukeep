use super::ini;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicPackPreset {
    pub category: String,
    pub name: String,
    pub condition: Option<String>,
    variables: Vec<(String, String)>,
}

impl GraphicPackPreset {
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicPackRules {
    presets: Vec<GraphicPackPreset>,
    defaults: Vec<(String, String)>,
}

impl GraphicPackRules {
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

    pub fn variable<'a>(&'a self, preset: &'a GraphicPackPreset, name: &str) -> Option<&'a str> {
        preset
            .variable(name)
            .or_else(|| first(&self.defaults, name))
    }

    pub fn presets(&self) -> &[GraphicPackPreset] {
        &self.presets
    }

    pub fn preset(&self, category: &str, name: &str) -> Option<&GraphicPackPreset> {
        self.presets
            .iter()
            .find(|preset| preset.category == category && preset.name == name)
    }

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
