use std::fmt;

pub(super) const CONFIG: &str = "retroarch.cfg";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Cfg,
    Opt,
    Rmp,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Cfg => "cfg",
            Self::Opt => "opt",
            Self::Rmp => "rmp",
        }
    }

    pub fn of(extension: &str) -> Option<Self> {
        match extension {
            "cfg" => Some(Self::Cfg),
            "opt" => Some(Self::Opt),
            "rmp" => Some(Self::Rmp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Named {
    pub core: String,
    pub folder: Option<String>,
    pub kind: Kind,
}

impl Named {
    pub fn stem(&self) -> &str {
        self.folder.as_deref().unwrap_or(&self.core)
    }

    pub fn with_stem(&self, stem: &str) -> String {
        format!("{stem}.{}", self.kind.extension())
    }
}

impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.folder {
            None => write!(f, "{}.{}", self.core, self.kind.extension()),
            Some(folder) => write!(f, "{}/{folder}.{}", self.core, self.kind.extension()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Logical {
    Config,
    Named(Named),
}

pub(super) fn is_part(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.contains(['/', '\\', '\0'])
}

pub(super) fn parse(name: &str) -> Result<Logical, String> {
    if name == CONFIG {
        return Ok(Logical::Config);
    }
    let unknown = || {
        format!(
            "RetroArch has `{CONFIG}` and files named after a core: `<Core>.cfg`, `<Core>.opt`, \
             `<Core>.rmp`, and `<Core>/<folder>.cfg`, `.opt` or `.rmp` for a content folder"
        )
    };
    let (stem, extension) = name.rsplit_once('.').ok_or_else(unknown)?;
    let kind = Kind::of(extension).ok_or_else(unknown)?;
    let (core, folder) = match stem.split_once('/') {
        Some((core, folder)) => (core, Some(folder)),
        None => (stem, None),
    };
    if !is_part(core) || folder.is_some_and(|folder| !is_part(folder)) {
        return Err(unknown());
    }
    if folder == Some(core) {
        return Err(format!(
            "`{name}` is the core's own file: it is `{core}.{extension}`, not a folder's"
        ));
    }
    Ok(Logical::Named(Named {
        core: core.to_owned(),
        folder: folder.map(str::to_owned),
        kind,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Named {
        match parse(name) {
            Ok(Logical::Named(named)) => named,
            other => panic!("{name}: {other:?}"),
        }
    }

    #[test]
    fn the_main_config_a_cores_files_and_a_folders_are_told_apart() {
        assert_eq!(parse("retroarch.cfg"), Ok(Logical::Config));
        let core = named("Beetle PSX HW.opt");
        assert_eq!(
            (core.core.as_str(), core.folder.as_deref(), core.kind),
            ("Beetle PSX HW", None, Kind::Opt)
        );
        let folder = named("Flycast/Sonic Adventure.rmp");
        assert_eq!(
            (folder.core.as_str(), folder.folder.as_deref(), folder.kind),
            ("Flycast", Some("Sonic Adventure"), Kind::Rmp)
        );
        assert_eq!(folder.stem(), "Sonic Adventure");
        assert_eq!(folder.to_string(), "Flycast/Sonic Adventure.rmp");
        assert_eq!(named("melonDS DS.cfg").to_string(), "melonDS DS.cfg");
    }

    #[test]
    fn a_name_that_is_not_a_file_of_a_core_is_refused_saying_what_is() {
        for name in [
            "config.yml",
            "Flycast",
            "Flycast.txt",
            ".opt",
            "/x.opt",
            "Flycast/.cfg",
            "Flycast/a/b.opt",
            "../x.opt",
            "Flycast/../x.opt",
            "./x.cfg",
        ] {
            let refused = parse(name).expect_err(name);
            assert!(refused.contains("`<Core>.cfg`"), "{name}: {refused}");
        }
    }

    #[test]
    fn a_folder_named_like_its_core_is_the_cores_own_file() {
        let refused = parse("Flycast/Flycast.opt").expect_err("refused");
        assert!(refused.contains("`Flycast.opt`"), "{refused}");
    }
}
