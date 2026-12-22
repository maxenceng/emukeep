//! Matching a display profile to what was detected.

use std::path::PathBuf;

use super::{Detection, Output, Reading};
use crate::intent::{
    Aspect, DEFAULT_PROFILE, Device, DisplayProfile, GpuClass, Place, ProfileMatch, RenderTarget,
};

/// A profile named on the command line or in the environment, forcing the match.
#[derive(Debug, Clone, Copy)]
pub struct Forced<'a> {
    pub name: &'a str,
    /// What forced it, as the person typed it: `--profile` or `EMUKEEP_PROFILE`.
    pub by: &'a str,
}

/// The profile that applies, with what it asks for and why it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    pub profile: String,
    pub why: String,
    pub target: Option<RenderTarget>,
    pub aspect: Option<Aspect>,
    pub docked: Option<bool>,
    /// Where the profile is in the intent; empty for the `default` an intent with no profile has.
    pub at: Place,
    pub detection: Detection,
}

impl Matched {
    /// Whether the Switch emulators are docked: what the profile says, else on unless the device
    /// is the Deck in handheld mode. With neither, why the device is unknown: a guess would write
    /// docked mode on a Deck held in hand, so the flag is not written.
    pub fn docked(&self) -> Result<bool, String> {
        if let Some(docked) = self.docked {
            return Ok(docked);
        }
        match (
            self.detection.device.known(),
            self.detection.device.reason(),
        ) {
            (Some(device), _) => Ok(device != Device::DeckHandheld),
            (None, reason) => Err(reason.unwrap_or("the device is unknown").to_owned()),
        }
    }

    /// The detected output, when it is known.
    pub fn output(&self) -> Option<&Output> {
        self.detection.output.value()
    }

    /// Each input that is unknown, with its reason: the device, the output size, the GPU class.
    pub fn unknown_inputs(&self) -> Vec<(&'static str, String)> {
        let found = &self.detection;
        [
            ("device", found.device.reason()),
            ("output size", found.output.reason()),
            ("GPU class", found.gpu.reason()),
        ]
        .into_iter()
        .filter_map(|(input, reason)| Some((input, reason?.to_owned())))
        .collect()
    }
}

impl Detection {
    /// What was detected, one line for each input: the value, or `unknown` and why.
    pub fn lines(&self) -> Vec<String> {
        let line = |input: &str, reading: Option<String>, reason: Option<&str>| match reading {
            Some(value) => format!("{input}: {value}"),
            None => format!("{input}: unknown ({})", reason.unwrap_or_default()),
        };
        vec![
            line(
                "device",
                self.device.known().map(|d| device_name(d).to_owned()),
                self.device.reason(),
            ),
            line(
                "output size",
                self.output
                    .value()
                    .map(|o| format!("{}x{} ({})", o.width, o.height, o.source)),
                self.output.reason(),
            ),
            line(
                "GPU class",
                self.gpu.known().map(|g| gpu_name(g).to_owned()),
                self.gpu.reason(),
            ),
        ]
    }
}

/// How one rule of a profile fares against what was detected.
enum Rule {
    /// It holds, and how to say so.
    Holds(String),
    Fails,
    /// Its input is unknown: the input, and why.
    Unknown(&'static str, String),
}

/// The profile of `profiles` that applies to `detection`: the one named by `forced`, else the
/// first whose `match` holds in file order, else `default`, which is tried last wherever the
/// file puts it. `None` when the intent has no profile and none is forced: there is nothing to
/// choose, so nothing is written for the display and no profile is reported. The reason, when
/// `forced` names a profile the intent does not have.
pub fn match_profile(
    profiles: &[DisplayProfile],
    detection: &Detection,
    forced: Option<Forced<'_>>,
) -> Result<Option<Matched>, String> {
    if profiles.is_empty() && forced.is_none() {
        return Ok(None);
    }
    let named = |name: &str| profiles.iter().find(|profile| profile.name == name);
    // With no profile at all, `default` is the one that asks for nothing.
    let implicit = || DisplayProfile {
        name: DEFAULT_PROFILE.to_owned(),
        matcher: ProfileMatch::default(),
        target: None,
        aspect: None,
        docked: None,
        at: Place {
            file: PathBuf::new(),
            line: 0,
        },
    };
    let (chosen, why) = if let Some(Forced { name, by }) = forced {
        let profile = match named(name) {
            Some(profile) => profile.clone(),
            None if name == DEFAULT_PROFILE => implicit(),
            None => return Err(unknown_name(name, profiles)),
        };
        (profile, format!("forced by {by}"))
    } else {
        let mut unknown: Vec<(&'static str, String)> = Vec::new();
        let mut found = None;
        for profile in profiles.iter().filter(|p| p.name != DEFAULT_PROFILE) {
            match rules(&profile.matcher, detection) {
                Ok(held) => {
                    found = Some((profile.clone(), reasons(&held)));
                    break;
                }
                Err(needed) => {
                    for (input, reason) in needed {
                        if !unknown.iter().any(|(known, _)| *known == input) {
                            unknown.push((input, reason));
                        }
                    }
                }
            }
        }
        found.unwrap_or_else(|| {
            let profile = named(DEFAULT_PROFILE).cloned().unwrap_or_else(implicit);
            let mut why = "no other profile matched".to_owned();
            for (input, reason) in unknown {
                why.push_str(&format!("; the {input} is unknown: {reason}"));
            }
            (profile, why)
        })
    };
    Ok(Some(Matched {
        profile: chosen.name,
        why,
        target: chosen.target,
        aspect: chosen.aspect,
        docked: chosen.docked,
        at: chosen.at,
        detection: detection.clone(),
    }))
}

fn unknown_name(name: &str, profiles: &[DisplayProfile]) -> String {
    let known: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
    format!(
        "the intent has no display profile `{name}`: expected {}",
        if known.is_empty() {
            "none, it has no profile".to_owned()
        } else {
            known.join(", ")
        }
    )
}

/// What a profile that holds says for itself.
fn reasons(held: &[String]) -> String {
    if held.is_empty() {
        "it has no match rule, so it matches everything".to_owned()
    } else {
        held.join(", ")
    }
}

/// What each rule of `matcher` says when all hold; else, when none fails outright, each input a
/// rule needed that was unknown. A rule that fails settles it, whatever else is unknown.
fn rules(
    matcher: &ProfileMatch,
    detection: &Detection,
) -> Result<Vec<String>, Vec<(&'static str, String)>> {
    let output = detection.output.value().cloned();
    let height = output.as_ref().map(|output| output.height);
    let checks = [
        matcher.device.map(|wanted| match &detection.device {
            Reading::Known(device) if *device == wanted => {
                Rule::Holds(format!("device is {}", device_name(wanted)))
            }
            Reading::Known(_) => Rule::Fails,
            Reading::Unknown(reason) => Rule::Unknown("device", reason.clone()),
        }),
        matcher.gpu.map(|wanted| match &detection.gpu {
            Reading::Known(gpu) if *gpu == wanted => {
                Rule::Holds(format!("GPU class is {}", gpu_name(wanted)))
            }
            Reading::Known(_) => Rule::Fails,
            Reading::Unknown(reason) => Rule::Unknown("GPU class", reason.clone()),
        }),
        matcher.min_height.map(|min| match height {
            Some(height) if height >= min => {
                Rule::Holds(format!("output height {height} is at least {min}"))
            }
            Some(_) => Rule::Fails,
            None => unknown_output(detection),
        }),
        matcher.max_height.map(|max| match height {
            Some(height) if height <= max => {
                Rule::Holds(format!("output height {height} is at most {max}"))
            }
            Some(_) => Rule::Fails,
            None => unknown_output(detection),
        }),
        matcher.aspect.map(|(wide, high)| match &output {
            Some(output) if within_three_percent(output.width, output.height, wide, high) => {
                Rule::Holds(format!(
                    "output {}x{} is within 3% of {wide}:{high}",
                    output.width, output.height
                ))
            }
            Some(_) => Rule::Fails,
            None => unknown_output(detection),
        }),
    ];
    let mut held = Vec::new();
    let mut unknown: Vec<(&'static str, String)> = Vec::new();
    for rule in checks.into_iter().flatten() {
        match rule {
            Rule::Holds(text) => held.push(text),
            Rule::Fails => return Err(Vec::new()),
            Rule::Unknown(input, reason) => {
                if !unknown.iter().any(|(known, _)| *known == input) {
                    unknown.push((input, reason));
                }
            }
        }
    }
    if unknown.is_empty() {
        Ok(held)
    } else {
        Err(unknown)
    }
}

fn unknown_output(detection: &Detection) -> Rule {
    Rule::Unknown(
        "output size",
        detection.output.reason().unwrap_or_default().to_owned(),
    )
}

/// Whether `width`:`height` is within 3% of the ratio `wide`:`high`, in whole numbers so the edge
/// is exact.
fn within_three_percent(width: u32, height: u32, wide: u32, high: u32) -> bool {
    let ours = u64::from(width) * u64::from(high);
    let theirs = u64::from(wide) * u64::from(height);
    ours.abs_diff(theirs) * 100 <= 3 * theirs
}

fn device_name(device: Device) -> &'static str {
    match device {
        Device::DeckHandheld => "deck-handheld",
        Device::DeckDocked => "deck-docked",
        Device::Desktop => "desktop",
    }
}

fn gpu_name(gpu: GpuClass) -> &'static str {
    match gpu {
        GpuClass::DeckLcd => "deck-lcd",
        GpuClass::DeckOled => "deck-oled",
        GpuClass::Discrete => "discrete",
        GpuClass::Integrated => "integrated",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, matcher: ProfileMatch) -> DisplayProfile {
        DisplayProfile {
            name: name.to_owned(),
            matcher,
            target: None,
            aspect: None,
            docked: None,
            at: Place {
                file: PathBuf::from("emukeep.toml"),
                line: 1,
            },
        }
    }

    fn sized(width: u32, height: u32) -> Detection {
        Detection {
            device: Reading::Known(Device::Desktop),
            output: Reading::Known(Output {
                width,
                height,
                source: "a fixture".to_owned(),
            }),
            gpu: Reading::Known(GpuClass::Discrete),
        }
    }

    fn wide(aspect: (u32, u32)) -> ProfileMatch {
        ProfileMatch {
            aspect: Some(aspect),
            ..ProfileMatch::default()
        }
    }

    fn name_matched(profiles: &[DisplayProfile], detection: &Detection) -> String {
        match_profile(profiles, detection, None)
            .expect("a profile matches")
            .expect("the intent has profiles")
            .profile
    }

    #[test]
    fn an_aspect_rule_matches_within_three_percent_of_its_ratio_on_both_sides() {
        let profiles = [
            profile("square", wide((1, 1))),
            profile("default", ProfileMatch::default()),
        ];

        // 3% wider and 3% narrower than 1:1 are in; one pixel past either is out.
        assert_eq!(name_matched(&profiles, &sized(103, 100)), "square");
        assert_eq!(name_matched(&profiles, &sized(97, 100)), "square");
        assert_eq!(name_matched(&profiles, &sized(104, 100)), "default");
        assert_eq!(name_matched(&profiles, &sized(96, 100)), "default");
    }

    #[test]
    fn the_spec_examples_of_aspect_hold() {
        let profiles = [
            profile("ultrawide", wide((21, 9))),
            profile("sixteen-nine", wide((16, 9))),
            profile("default", ProfileMatch::default()),
        ];

        assert_eq!(name_matched(&profiles, &sized(3440, 1440)), "ultrawide");
        // 1280x800 is 16:10, 10% from 16:9.
        assert_eq!(name_matched(&profiles, &sized(1280, 800)), "default");
    }

    #[test]
    fn profiles_are_tried_in_file_order_and_default_last_wherever_it_sits() {
        let anything = ProfileMatch::default();
        let profiles = [
            profile("default", anything.clone()),
            profile("first", anything.clone()),
            profile("second", anything),
        ];

        assert_eq!(name_matched(&profiles, &sized(1920, 1080)), "first");
    }

    fn unknown_output() -> Detection {
        Detection {
            output: Reading::Unknown("no $DISPLAY".to_owned()),
            ..sized(1, 1)
        }
    }

    #[test]
    fn a_rule_on_an_unknown_input_does_not_match_and_the_default_says_which_and_why() {
        let tall = ProfileMatch {
            min_height: Some(1),
            ..ProfileMatch::default()
        };
        let profiles = [
            profile("any-size", tall),
            profile("default", ProfileMatch::default()),
        ];

        let matched = match_profile(&profiles, &unknown_output(), None)
            .expect("matches")
            .expect("the intent has profiles");

        assert_eq!(matched.profile, "default");
        assert!(
            matched.why.contains("output size is unknown: no $DISPLAY"),
            "{}",
            matched.why
        );
    }

    #[test]
    fn a_profile_that_asks_nothing_of_an_unknown_input_still_matches() {
        let desktop = ProfileMatch {
            device: Some(Device::Desktop),
            ..ProfileMatch::default()
        };
        let profiles = [
            profile("pc", desktop),
            profile("default", ProfileMatch::default()),
        ];

        assert_eq!(name_matched(&profiles, &unknown_output()), "pc");
    }

    #[test]
    fn a_forced_profile_wins_and_an_unknown_name_is_refused_listing_the_names() {
        let profiles = [
            profile("tv", wide((16, 9))),
            profile("default", ProfileMatch::default()),
        ];
        let forced = |name| {
            match_profile(
                &profiles,
                &sized(3440, 1440),
                Some(Forced {
                    name,
                    by: "--profile",
                }),
            )
            .map(|matched| matched.expect("a profile is forced"))
        };

        let matched = forced("tv").expect("forced");
        assert_eq!(matched.profile, "tv");
        assert_eq!(matched.why, "forced by --profile");
        let refusal = forced("couch").expect_err("no such profile");
        assert!(
            refusal.contains("`couch`") && refusal.contains("tv, default"),
            "{refusal}"
        );
    }

    #[test]
    fn docked_follows_the_profile_else_is_on_unless_the_deck_is_handheld() {
        let handheld = Detection {
            device: Reading::Known(Device::DeckHandheld),
            ..sized(1280, 800)
        };
        let asked = |detection: &Detection, docked| {
            let mut profile = profile("default", ProfileMatch::default());
            profile.docked = docked;
            match_profile(&[profile], detection, None)
                .expect("matches")
                .expect("the intent has a profile")
        };

        assert_eq!(asked(&handheld, None).docked(), Ok(false));
        assert_eq!(asked(&handheld, Some(true)).docked(), Ok(true));
        assert_eq!(asked(&sized(1920, 1080), None).docked(), Ok(true));
        assert_eq!(asked(&sized(1920, 1080), Some(false)).docked(), Ok(false));
        // An unknown output says nothing of the device.
        assert_eq!(asked(&unknown_output(), None).docked(), Ok(true));
        // An unknown device is not guessed, unless the profile says.
        let unknown_device = Detection {
            device: Reading::Unknown("the atom cannot be read".to_owned()),
            ..sized(1280, 800)
        };
        assert_eq!(
            asked(&unknown_device, None).docked(),
            Err("the atom cannot be read".to_owned())
        );
        assert_eq!(asked(&unknown_device, Some(false)).docked(), Ok(false));
    }

    #[test]
    fn no_profile_and_none_forced_is_nothing_to_choose_and_forcing_default_still_chooses_it() {
        assert_eq!(match_profile(&[], &sized(1920, 1080), None), Ok(None));
        let forced = match_profile(
            &[],
            &sized(1920, 1080),
            Some(Forced {
                name: "default",
                by: "--profile",
            }),
        )
        .expect("default needs no profile");
        assert_eq!(
            forced.map(|matched| matched.profile).as_deref(),
            Some("default")
        );
    }
}
