//! Reading the `[launch]` table of an emulator and of its games, and a generic target's `start`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use toml::Spanned;
use toml::de::DeValue;

use super::super::model::{GameLaunchEntries, LaunchEntries};
use super::super::problem::Place;
use super::{Loader, Source};

impl Loader<'_> {
    /// The `[launch]` table of `target`, which sets what every launch of it adds.
    pub(super) fn launch_table(
        &mut self,
        source: &Source,
        target: &str,
        value: &Spanned<DeValue<'_>>,
    ) {
        if let Some((launch, _)) = self.launch(source, "launch", value, false)
            && let Some(declared) = self.targets.get_mut(target)
        {
            declared.launch = launch;
        }
    }

    /// The `[game.<id>.launch]` table of one game.
    pub(super) fn game_launch_table(
        &mut self,
        source: &Source,
        (target, id): (&str, &Spanned<Cow<'_, str>>),
        value: &Spanned<DeValue<'_>>,
    ) {
        let Some(launch) = self.launch(source, "launch", value, true) else {
            return;
        };
        self.game_launches.push(GameLaunchEntries {
            target: target.to_owned(),
            id: id.get_ref().to_string(),
            rom: launch.1,
            launch: launch.0,
            at: source.place(id.span()),
        });
    }

    /// A launch table, and the ROM glob a game's carries.
    fn launch(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
        game: bool,
    ) -> Option<(LaunchEntries, Option<String>)> {
        let table = self.table(source, name, value)?;
        let mut launch = LaunchEntries::default();
        let mut rom = None;
        for (field, value) in table.iter() {
            match field.get_ref().as_ref() {
                "env" => launch.env = self.variables(source, "env", value),
                "flatpak_env" => launch.flatpak_env = self.variables(source, "flatpak_env", value),
                "args" => launch.args = self.strings(source, "args", value).unwrap_or_default(),
                "before" => launch.before = self.hook(source, value),
                "rom" if game => rom = self.rom_glob(source, value),
                "rom" => self.problem(
                    source.place(field.span()),
                    "`rom` is for a game: write it in [game.<id>.launch], which is how a game is told by its ROM's path",
                ),
                other => self.problem(
                    source.place(field.span()),
                    format!(
                        "unknown key `{other}` in a launch table: expected env, args, flatpak_env, before{}",
                        if game { " and rom" } else { "" }
                    ),
                ),
            }
        }
        Some((launch, rom))
    }

    /// A table of variable names to values.
    fn variables(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let Some(table) = self.table(source, name, value) else {
            return out;
        };
        for (variable, value) in table.iter() {
            let variable_name = variable.get_ref();
            if variable_name.is_empty() || variable_name.contains(['=', '\0']) {
                self.problem(
                    source.place(variable.span()),
                    format!("`{variable_name}` cannot name a variable of `{name}`: it is empty or holds `=`"),
                );
                continue;
            }
            if let Some(text) = self.string(source, &format!("{name}.{variable_name}"), value) {
                out.insert(variable_name.to_string(), text);
            }
        }
        out
    }

    /// A list of strings.
    pub(super) fn strings(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<Vec<String>> {
        let DeValue::Array(items) = value.get_ref() else {
            self.problem(
                source.place(value.span()),
                format!("`{name}` must be a list of strings"),
            );
            return None;
        };
        let mut out = Vec::new();
        let mut ok = true;
        for item in items.iter() {
            match self.string(source, name, item) {
                Some(text) => out.push(text),
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    fn hook(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) -> Option<Vec<String>> {
        let command = self.strings(source, "before", value)?;
        if command.first().is_none_or(String::is_empty) {
            self.problem(
                source.place(value.span()),
                "`before` needs a command: write [command, arguments...]",
            );
            return None;
        }
        Some(command)
    }

    fn rom_glob(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) -> Option<String> {
        let glob = self.string(source, "rom", value)?;
        if glob.starts_with('/') || glob.starts_with("~/") {
            Some(glob)
        } else {
            self.problem(
                source.place(value.span()),
                format!("rom glob `{glob}` is relative: start it with `/` or `~/`"),
            );
            None
        }
    }

    /// `start` of a generic target: the program and its arguments.
    pub(super) fn start_command(
        &mut self,
        source: &Source,
        target: &str,
        value: &Spanned<DeValue<'_>>,
    ) {
        let Some(command) = self.strings(source, "start", value) else {
            return;
        };
        if command.first().is_none_or(String::is_empty) {
            self.problem(
                source.place(value.span()),
                "`start` needs a program: write [program, arguments...]",
            );
            return;
        }
        if let Some(declared) = self.targets.get_mut(target) {
            declared.start = Some(command);
        }
    }

    /// One game must not be written twice, nor two games told by one ROM glob: whichever the
    /// launch found, the other would never be the one chosen.
    pub(super) fn check_launch_games(&mut self) {
        let mut found: Vec<(Place, String, Place)> = Vec::new();
        for (index, game) in self.game_launches.iter().enumerate() {
            for earlier in &self.game_launches[..index] {
                if earlier.target != game.target {
                    continue;
                }
                if earlier.id.eq_ignore_ascii_case(&game.id) {
                    found.push((
                        game.at.clone(),
                        format!(
                            "`{}` and `{}` are the same game of `{}`: write its launch entries once",
                            earlier.id, game.id, game.target
                        ),
                        earlier.at.clone(),
                    ));
                } else if game.rom.is_some() && game.rom == earlier.rom {
                    found.push((
                        game.at.clone(),
                        format!(
                            "`{}` and `{}` of `{}` have the same ROM glob, so a ROM could not tell them apart",
                            earlier.id, game.id, game.target
                        ),
                        earlier.at.clone(),
                    ));
                }
            }
        }
        for (at, message, also) in found {
            self.problems.push(super::super::problem::Problem {
                at,
                message,
                also: Some(also),
            });
        }
    }
}
