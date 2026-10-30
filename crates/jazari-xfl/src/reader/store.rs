//! The files of a document: an XFL folder on disk or the entries of a `.fla`
//! ZIP archive, behind one interface with tolerant path lookup.
//!
//! Paths are normalised to `/` separators without a leading `./`. Lookup
//! tries the exact path, then a case-insensitive match; callers can also ask
//! for a unique basename match inside a folder, because library file names
//! do not always match the `Include` hrefs (`docs/research/xfl-format.md`,
//! F03).
//!
//! A ZIP archive is read through its central directory, and its local
//! headers are also walked ([`local`]): entries the directory does not list
//! are recovered, an archive without a readable directory still opens, and
//! an entry the directory points to wrongly is read from its local header.
//! What was repaired is reported through [`Store::take_notes`].

mod local;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use crate::{Error, Result};

use local::LocalEntry;

/// Largest single entry read into memory (a guard against ZIP bombs).
const MAX_ENTRY_BYTES: u64 = 1 << 30;
/// Deepest folder level listed in an XFL folder.
const MAX_FOLDER_DEPTH: usize = 32;
/// Most files listed in an XFL folder.
const MAX_FOLDER_FILES: usize = 200_000;

/// The files of a document.
pub(crate) struct Store {
    /// Normalised paths, in listing order.
    paths: Vec<String>,
    /// Path → index into `paths` (first one wins).
    exact: HashMap<String, usize>,
    /// Lowercased path → index into `paths` (first one wins).
    lower: HashMap<String, usize>,
    backend: Backend,
    /// What was repaired in a damaged archive, not yet reported.
    notes: Vec<String>,
    /// Whether an entry had to be read from its local header.
    read_locally: bool,
}

enum Backend {
    /// Files on disk: one real path per entry of `paths`.
    Folder(Vec<PathBuf>),
    /// A ZIP archive.
    Zip(Box<ZipBackend>),
}

/// The entries of a ZIP archive, each found through the central directory,
/// through its local header, or both.
struct ZipBackend {
    /// The archive read through its central directory, when that worked.
    archive: Option<zip::ZipArchive<BufReader<File>>>,
    /// The file again, for entries read from their local headers.
    file: BufReader<File>,
    /// Per entry of `paths`: its index in the central directory.
    listed: Vec<Option<usize>>,
    /// Per entry of `paths`: its last copy found by walking the local headers.
    local: Vec<Option<LocalEntry>>,
}

impl Store {
    /// Lists the files of an XFL folder.
    pub fn folder(root: &Path) -> Result<Self> {
        let mut paths = Vec::new();
        let mut real = Vec::new();
        list_folder(root, "", 0, &mut paths, &mut real)?;
        Ok(Self::new(paths, Backend::Folder(real)))
    }

    /// Opens a ZIP archive and lists its entries (directories excluded).
    ///
    /// The central directory gives the entries and their order. The local
    /// headers are walked too, which finds:
    ///
    /// - entries whose records the directory holds but its end record does
    ///   not count (a declared count too small): they are added;
    /// - every entry, when the directory cannot be read at all: the archive
    ///   is opened from its local headers alone, and when a name occurs
    ///   twice the later copy wins, as an appended save writes it;
    /// - a local copy of each listed entry, read when the directory points
    ///   to the wrong place.
    ///
    /// A local entry the directory does not list at all is an orphan of an
    /// incremental save (an older copy, or a deleted item), not part of the
    /// document. Fails only when neither way finds an entry.
    pub fn zip(path: &Path) -> Result<Self> {
        let open = || {
            File::open(path).map_err(|source| Error::Io {
                path: path.to_owned(),
                source,
            })
        };
        let central = zip::ZipArchive::new(BufReader::new(open()?));
        let mut file = BufReader::new(open()?);
        // An unreadable stretch only ends the walk; the directory may still
        // list everything.
        let scanned = local::scan(&mut file, MAX_ENTRY_BYTES).unwrap_or_default();

        let mut paths = Vec::new();
        let mut listed = Vec::new();
        let mut recorded = HashSet::new();
        let (archive, central_error) = match central {
            Ok(archive) => {
                let names = local::central_names(&mut file, archive.central_directory_start());
                recorded.extend(names.unwrap_or_default().iter().map(|n| normalize(n)));
                for (i, name) in archive.file_names().enumerate() {
                    let Ok(name) = name else { continue };
                    if is_folder(&name) {
                        continue;
                    }
                    paths.push(normalize(&name));
                    listed.push(Some(i));
                }
                (Some(archive), None)
            }
            Err(e) => (None, Some(e)),
        };
        let mut local = vec![None; paths.len()];
        let mut index: HashMap<String, usize> = HashMap::with_capacity(paths.len());
        for (i, p) in paths.iter().enumerate() {
            index.entry(p.clone()).or_insert(i);
        }
        let mut recovered = 0usize;
        for entry in scanned {
            let p = normalize(&entry.name);
            if is_folder(&entry.name) || p.is_empty() {
                continue;
            }
            match index.get(&p) {
                Some(&i) => local[i] = Some(entry),
                // An orphan the directory dropped.
                None if archive.is_some() && !recorded.contains(&p) => {}
                None => {
                    index.insert(p.clone(), paths.len());
                    paths.push(p);
                    listed.push(None);
                    local.push(Some(entry));
                    recovered += 1;
                }
            }
        }

        let mut notes = Vec::new();
        match central_error {
            Some(source) if paths.is_empty() => {
                return Err(Error::Zip {
                    path: path.to_owned(),
                    source,
                });
            }
            Some(e) => notes.push(format!(
                "the archive is damaged ({e}); {} recovered from their local headers",
                entries(recovered)
            )),
            None if recovered > 0 => notes.push(format!(
                "the archive is damaged: its central directory counts {}; {} more recovered \
                 from their local headers",
                entries(paths.len() - recovered),
                recovered
            )),
            None => {}
        }
        let backend = ZipBackend {
            archive,
            file,
            listed,
            local,
        };
        let mut store = Self::new(paths, Backend::Zip(Box::new(backend)));
        store.notes = notes;
        Ok(store)
    }

    fn new(paths: Vec<String>, backend: Backend) -> Self {
        let mut exact = HashMap::with_capacity(paths.len());
        let mut lower = HashMap::with_capacity(paths.len());
        for (i, p) in paths.iter().enumerate() {
            exact.entry(p.clone()).or_insert(i);
            lower.entry(p.to_lowercase()).or_insert(i);
        }
        Self {
            paths,
            exact,
            lower,
            backend,
            notes: Vec::new(),
            read_locally: false,
        }
    }

    /// Takes what was repaired in a damaged archive since the last call, as
    /// sentences for the import report.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// All normalised paths.
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    /// The stored path that matches `wanted` exactly or, failing that,
    /// case-insensitively.
    pub fn find(&self, wanted: &str) -> Option<&str> {
        let wanted = normalize(wanted);
        self.exact
            .get(&wanted)
            .or_else(|| self.lower.get(&wanted.to_lowercase()))
            .map(|&i| self.paths[i].as_str())
    }

    /// The only path under `folder` (for example `LIBRARY/`) whose file name
    /// equals the file name of `wanted`, ignoring case. `None` when there is
    /// no such path or more than one.
    pub fn find_by_basename(&self, folder: &str, wanted: &str) -> Option<&str> {
        let wanted = normalize(wanted);
        let base = wanted.rsplit('/').next()?.to_lowercase();
        let folder = folder.to_lowercase();
        let mut found = self.paths.iter().filter(|p| {
            let lp = p.to_lowercase();
            lp.starts_with(&folder) && lp.rsplit('/').next() == Some(base.as_str())
        });
        let first = found.next()?;
        found.next().is_none().then_some(first.as_str())
    }

    /// Reads a file by its stored path (as returned by [`Store::find`]).
    pub fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let index = *self
            .exact
            .get(path)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))?;
        match &mut self.backend {
            Backend::Folder(real) => {
                let file = File::open(&real[index])?;
                read_limited(file)
            }
            Backend::Zip(zip) => {
                let local = zip.local[index].as_ref();
                if let (Some(archive), Some(i)) = (zip.archive.as_mut(), zip.listed[index]) {
                    let result = archive
                        .by_index(i)
                        .map_err(io::Error::other)
                        .and_then(read_limited);
                    match (result, local) {
                        (Ok(bytes), _) => return Ok(bytes),
                        (Err(e), None) => return Err(e),
                        // The directory points to the wrong place (or the
                        // data there is damaged): try the local header.
                        (Err(_), Some(_)) => {}
                    }
                }
                let entry = local
                    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))?;
                let bytes = local::read_entry(&mut zip.file, entry, MAX_ENTRY_BYTES)?;
                if zip.listed[index].is_some() && !self.read_locally {
                    self.read_locally = true;
                    self.notes.push(
                        "the archive is damaged: entries its central directory points to \
                         wrongly were read from their local headers"
                            .to_owned(),
                    );
                }
                Ok(bytes)
            }
        }
    }
}

/// Whether a ZIP entry name is a folder.
fn is_folder(name: &str) -> bool {
    name.ends_with('/') || name.ends_with('\\')
}

/// `n entries`, with the right number.
fn entries(n: usize) -> String {
    if n == 1 {
        "1 entry".to_owned()
    } else {
        format!("{n} entries")
    }
}

/// Reads at most [`MAX_ENTRY_BYTES`]; a larger entry is an error.
fn read_limited(reader: impl Read) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    reader.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MAX_ENTRY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the file is larger than 1 GiB",
        ));
    }
    Ok(out)
}

/// Lists `dir` recursively into normalised relative paths and real paths.
fn list_folder(
    dir: &Path,
    prefix: &str,
    depth: usize,
    paths: &mut Vec<String>,
    real: &mut Vec<PathBuf>,
) -> Result<()> {
    let io_err = |source| Error::Io {
        path: dir.to_owned(),
        source,
    };
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(io_err)?
        .filter_map(|e| e.ok())
        .collect();
    // A stable order makes "first match wins" deterministic across systems.
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if paths.len() >= MAX_FOLDER_FILES {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{prefix}{name}");
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_FOLDER_DEPTH {
                // Unreadable subfolders are skipped, not fatal.
                let _ = list_folder(&entry.path(), &format!("{rel}/"), depth + 1, paths, real);
            }
        } else if kind.is_file() || kind.is_symlink() {
            paths.push(rel);
            real.push(entry.path());
        }
    }
    Ok(())
}

/// Normalises a path: `\` to `/`, no leading `./` or `/`, no empty segments.
pub(crate) fn normalize(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_separators_and_dots() {
        assert_eq!(normalize("LIBRARY\\art\\Ball.xml"), "LIBRARY/art/Ball.xml");
        assert_eq!(normalize("./bin//M 1.dat"), "bin/M 1.dat");
        assert_eq!(normalize("/DOMDocument.xml"), "DOMDocument.xml");
    }

    fn memory_store(paths: &[&str]) -> Store {
        let paths: Vec<String> = paths.iter().map(|p| normalize(p)).collect();
        let real = paths.iter().map(PathBuf::from).collect();
        Store::new(paths, Backend::Folder(real))
    }

    #[test]
    fn finds_exact_then_case_insensitive() {
        let s = memory_store(&[
            "DOMDocument.xml",
            "LIBRARY/Art/Ball.xml",
            "library/art/ball.xml",
        ]);
        assert_eq!(s.find("LIBRARY/Art/Ball.xml"), Some("LIBRARY/Art/Ball.xml"));
        assert_eq!(s.find("library/art/ball.xml"), Some("library/art/ball.xml"));
        assert_eq!(
            s.find("Library\\ART\\ball.XML"),
            Some("LIBRARY/Art/Ball.xml")
        );
        assert_eq!(s.find("domdocument.xml"), Some("DOMDocument.xml"));
        assert_eq!(s.find("missing.xml"), None);
    }

    #[test]
    fn basename_match_must_be_unique() {
        let s = memory_store(&[
            "LIBRARY/a/Ball.xml",
            "LIBRARY/b/Box.xml",
            "LIBRARY/c/box.xml",
        ]);
        assert_eq!(
            s.find_by_basename("LIBRARY/", "Ball.xml"),
            Some("LIBRARY/a/Ball.xml")
        );
        assert_eq!(
            s.find_by_basename("LIBRARY/", "x/ball.XML"),
            Some("LIBRARY/a/Ball.xml")
        );
        assert_eq!(
            s.find_by_basename("LIBRARY/", "Box.xml"),
            None,
            "two matches"
        );
        assert_eq!(s.find_by_basename("bin/", "Ball.xml"), None);
    }
}
