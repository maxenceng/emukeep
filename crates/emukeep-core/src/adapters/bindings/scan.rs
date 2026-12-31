//! Reading ids with the byte span each is at, and rewriting them there.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use super::{BindingFix, Bindings, StagedFile, StoredBinding, StoredId, Unreadable};
use crate::adapters::AdapterError;

/// One id in a file, and the bytes it is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Occurrence {
    pub place: String,
    pub slot: Option<usize>,
    pub id: StoredId,
    /// The id as the file holds it, in the form the adapter writes.
    pub written: String,
    /// The bytes that hold the id: each is handed to the adapter's renderer with the new id.
    pub spans: Vec<Range<usize>>,
    /// As [`StoredBinding::unplugged`].
    pub unplugged: bool,
}

/// The bindings of `files`, found by `scan`. A file that cannot be read is listed as such.
/// What `scan` makes of one file's bytes: its ids, or why none can be read from it at all.
pub(crate) type Scan<'a> = &'a dyn Fn(&[u8]) -> Result<Vec<Occurrence>, String>;

/// The entries of the folder `dir`, in name order; none when it is not there. A folder that is
/// there and cannot be listed is put in `unreadable`, so its files are not taken for none.
pub(crate) fn entries(dir: &Path, unreadable: &mut Vec<Unreadable>) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(entries) => {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect();
            paths.sort();
            paths
        }
        Err(err)
            if matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Vec::new()
        }
        Err(err) => {
            unreadable.push(Unreadable {
                file: dir.to_owned(),
                reason: err.to_string(),
            });
            Vec::new()
        }
    }
}

pub(crate) fn read_all(files: &[PathBuf], scan: Scan<'_>) -> Bindings {
    let mut bindings = Bindings::default();
    for file in files {
        match fs::read(file) {
            Ok(bytes) => match scan(&bytes) {
                Ok(found) => merge(&mut bindings.found, file, found),
                Err(reason) => bindings.unreadable.push(Unreadable {
                    file: file.clone(),
                    reason,
                }),
            },
            // A file that is not there is no binding, and not one that cannot be read.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => bindings.unreadable.push(Unreadable {
                file: file.clone(),
                reason: err.to_string(),
            }),
        }
    }
    bindings
}

/// The occurrences of one file, as bindings: one for each place that holds the same id.
fn merge(found: &mut Vec<StoredBinding>, file: &Path, occurrences: Vec<Occurrence>) {
    let first = found.len();
    for occurrence in occurrences {
        let same = |binding: &&mut StoredBinding| {
            binding.place == occurrence.place
                && binding.slot == occurrence.slot
                && binding.written == occurrence.written
        };
        match found[first..].iter_mut().find(same) {
            Some(binding) => binding.uses += occurrence.spans.len().max(1),
            None => found.push(StoredBinding {
                file: file.to_owned(),
                place: occurrence.place.clone(),
                slot: occurrence.slot,
                id: occurrence.id.clone(),
                written: occurrence.written.clone(),
                uses: occurrence.spans.len().max(1),
                unplugged: occurrence.unplugged,
            }),
        }
    }
}

/// The files of `fixes` with each fixed id rewritten, from the bytes of the files now: `render`
/// gives the new bytes of one span from its old text and the new id. A binding that is no longer
/// in its file as it was read, because the file changed since, refuses the lot: nothing is
/// guessed. Files with no fix are not read.
pub(crate) fn stage(
    target: &str,
    fixes: &[BindingFix],
    scan: Scan<'_>,
    render: &dyn Fn(&str, &str) -> Option<String>,
) -> Result<Vec<StagedFile>, AdapterError> {
    let mut paths: Vec<&Path> = Vec::new();
    for fix in fixes {
        if !paths.contains(&fix.binding.file.as_path()) {
            paths.push(&fix.binding.file);
        }
    }
    let mut staged = Vec::new();
    for path in paths {
        let original = fs::read(path).map_err(|err| AdapterError::Io {
            path: path.to_owned(),
            message: err.to_string(),
        })?;
        let refuse = |reason: String| AdapterError::FileRefused {
            target: target.to_owned(),
            file: path.display().to_string(),
            reason,
        };
        let occurrences = scan(&original).map_err(refuse)?;
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for fix in fixes.iter().filter(|fix| fix.binding.file == path) {
            let binding = &fix.binding;
            let mut matched = false;
            for occurrence in occurrences.iter().filter(|occurrence| {
                occurrence.place == binding.place
                    && occurrence.slot == binding.slot
                    && occurrence.written == binding.written
            }) {
                matched = true;
                for span in &occurrence.spans {
                    let old = std::str::from_utf8(&original[span.clone()])
                        .map_err(|_| refuse(format!("{} is not text", binding.place)))?;
                    let new = render(old, &fix.new).ok_or_else(|| {
                        refuse(format!(
                            "{} holds `{old}`, which emukeep cannot rewrite to `{}`",
                            binding.place, fix.new
                        ))
                    })?;
                    edits.push((span.clone(), new));
                }
            }
            if !matched {
                return Err(refuse(format!(
                    "{} no longer holds `{}`: the file changed since it was read",
                    binding.place, binding.written
                )));
            }
        }
        staged.push(StagedFile {
            path: path.to_owned(),
            bytes: splice(&original, edits),
            original,
        });
    }
    Ok(staged)
}

/// `bytes` with each range replaced by its text; every other byte is kept as it is.
fn splice(bytes: &[u8], mut edits: Vec<(Range<usize>, String)>) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    for (range, new) in edits {
        out.extend_from_slice(&bytes[at..range.start]);
        out.extend_from_slice(new.as_bytes());
        at = range.end;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}
