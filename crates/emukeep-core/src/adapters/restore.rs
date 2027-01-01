use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Backup {
    pub path: PathBuf,
    bytes: Option<Vec<u8>>,
    link: Option<PathBuf>,
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn remove(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|err| if absent(&err) { Ok(()) } else { Err(err) })
}

pub fn absent(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

pub fn backup(path: &Path, replaced_link: bool) -> Result<Backup, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(err) if absent(&err) => None,
        Err(err) => {
            return Err(format!(
                "{} could not be read before saving, so nothing was written: {err}",
                path.display()
            ));
        }
    };
    let link = if replaced_link {
        fs::read_link(path).ok()
    } else {
        None
    };
    Ok(Backup {
        path: path.to_owned(),
        bytes,
        link,
    })
}

pub fn failed(written: &[Backup], reason: &str) -> String {
    let mut stuck = Vec::new();
    for backup in written.iter().rev() {
        let restored = match (&backup.link, &backup.bytes) {
            (Some(_), _) if is_link(&backup.path) => Ok(()),
            (Some(target), _) => {
                remove(&backup.path).and_then(|()| std::os::unix::fs::symlink(target, &backup.path))
            }
            (None, Some(bytes)) => fs::write(&backup.path, bytes),
            (None, None) => remove(&backup.path),
        };
        if restored.is_err() {
            stuck.push(backup.path.display().to_string());
        }
    }
    if stuck.is_empty() {
        format!(
            "{reason}; the {} file(s) written before were restored",
            written.len()
        )
    } else {
        format!(
            "{reason}; these could not be restored and need a look: {}",
            stuck.join(", ")
        )
    }
}
