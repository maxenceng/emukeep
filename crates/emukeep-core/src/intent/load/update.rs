//! Reading the `[update.<emulator>]` tables of `emukeep.toml`: the channel an emulator updates
//! from and the version it is pinned to.

use toml::Spanned;
use toml::de::DeValue;

use super::super::catalog::AdapterKind;
use super::super::model::UpdateChannel;
use super::{Loader, Source};

impl Loader<'_> {
    pub(super) fn updates(&mut self, source: &Source, value: &Spanned<DeValue<'_>>) {
        let Some(updates) = self.table(source, "update", value) else {
            return;
        };
        for (name, fields) in updates.iter() {
            let emulator = name.get_ref().to_string();
            // A target a generic file adapter handles declares no version to update.
            if self.catalog.kind(&emulator) != Some(AdapterKind::Emulator) {
                self.problem(
                    source.place(name.span()),
                    format!("`{emulator}` is no emulator emukeep has an adapter for: only an emulator has an update channel"),
                );
                continue;
            }
            if self.catalog.declares_paths(&emulator) {
                self.problem(
                    source.place(name.span()),
                    format!("`{emulator}` has no update channel: emukeep cannot probe a new build of it, and updates nothing it cannot probe"),
                );
                continue;
            }
            let Some(fields) = self.table(source, &format!("update.{emulator}"), fields) else {
                continue;
            };
            let mut channel = UpdateChannel::default();
            for (field, value) in fields.iter() {
                match field.get_ref().as_ref() {
                    "channel" => {
                        if let Some(text) = self.string(source, "channel", value) {
                            if text.is_empty() {
                                self.problem(
                                    source.place(value.span()),
                                    "`channel` is empty: name a release line such as \"stable\"",
                                );
                            } else {
                                channel.name = text;
                                channel.named = true;
                            }
                        }
                    }
                    "pin" => {
                        if let Some(text) = self.string(source, "pin", value) {
                            channel.pin = Some(text);
                        }
                    }
                    other => self.problem(
                        source.place(field.span()),
                        format!(
                            "unknown key `{other}` in [update.{emulator}]: expected channel or pin"
                        ),
                    ),
                }
            }
            self.updates.insert(emulator, channel);
        }
    }
}
