use super::{Kind, Refusal, Tag, Target, dualshock, expected, line, no_setup};

const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    Target {
        name: "esde",
        home: "esde",
        setup: no_setup,
        base: Vec::new(),
        files: vec![
            ("es_systems.xml", "<systemList/>\n"),
            ("es_find_rules.xml", "<ruleList/>\n"),
        ],
        kinds: vec![
            Kind::new("place", &[Tag::Place])
                .with(
                    MAIN,
                    "frontend.esde",
                    &["place = [\"es_systems.xml\", \"es_find_rules.xml\"]"],
                )
                .owns("ES-DE/custom_systems/*", &["*"]),
        ],
        expected: vec![
            expected(
                &["place"],
                "ES-DE/custom_systems/es_systems.xml",
                "/systemList[0]/",
                "",
            ),
            expected(
                &["place"],
                "ES-DE/custom_systems/es_find_rules.xml",
                "/ruleList[0]/",
                "",
            ),
        ],
        refusals: vec![Refusal::new(
            "a native entry, which ES-DE takes none of",
            &[],
            "content files",
            vec![line(
                MAIN,
                "frontend.esde.\"es_settings.xml\"",
                "Theme = \"x\"",
            )],
        )],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
