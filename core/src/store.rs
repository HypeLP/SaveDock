use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{DateTime, Datelike, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    error::At,
    files::{self, split_root},
    folders::Folders,
    registry::{self, AbsentKey, KeyData},
    scan::Game,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Manual,
    /// The state right before a restore. This is what undo goes back to.
    BeforeRestore,
    Imported,
}

/// One complete, independent version of a game's saves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub format: u32,
    pub id: String,
    pub game: String,
    pub created: DateTime<Utc>,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Locked versions are never removed automatically.
    #[serde(default)]
    pub locked: bool,
    pub files: Vec<StoredFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<Blob>,
    /// Files that did not exist at this point. Going back to it removes them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absent: Vec<Location>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absent_registry: Vec<AbsentKey>,
    /// Where an imported version came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Snapshot {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.blob.size).sum()
    }

    fn blobs(&self) -> impl Iterator<Item = &Blob> {
        self.files.iter().map(|file| &file.blob).chain(&self.registry)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredFile {
    #[serde(flatten)]
    pub location: Location,
    #[serde(flatten)]
    pub blob: Blob,
    pub modified: Option<DateTime<Utc>>,
}

/// Content stored once per game, named after its BLAKE3 hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blob {
    pub hash: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub path: String,
    /// The user folder and the path inside it. Takes precedence, so other accounts and PCs work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<(String, String)>,
}

impl Location {
    pub fn new(path: &str, folders: &Folders) -> Self {
        let anchor = folders.anchor(path).map(|(name, rest)| (name.to_owned(), rest));
        Self { path: path.to_owned(), anchor }
    }

    /// The path on this PC, checked against escaping its folder.
    pub fn resolve(&self, folders: &Folders) -> Result<String> {
        let path = match &self.anchor {
            Some((name, rest)) => {
                let root = folders.get(name).ok_or_else(|| Error::BadPath(self.path.clone()))?;
                files::join(root, rest)
            }
            None => self.path.clone(),
        };
        let path = path.replace('/', "\\");
        let (_, rest) = split_root(&path).ok_or_else(|| Error::BadPath(path.clone()))?;
        let safe = !rest.is_empty()
            && rest.split('\\').all(|part| {
                !part.is_empty() && !part.ends_with(['.', ' ']) && !part.contains([':', '*', '?', '"', '<', '>', '|'])
            });
        if safe { Ok(path) } else { Err(Error::BadPath(path)) }
    }
}

/// Which versions stay after a new backup. Rules add up: a version stays if any rule wants it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Retention {
    pub last: usize,
    pub daily: usize,
    pub weekly: usize,
}

impl Default for Retention {
    fn default() -> Self {
        Self { last: 10, daily: 7, weekly: 4 }
    }
}

/// How many states from before a restore are kept.
const KEEP_BEFORE_RESTORE: usize = 5;
const FORMAT: u32 = 1;

#[derive(Debug)]
pub enum Outcome {
    Created(Snapshot),
    /// Nothing changed since this version.
    Unchanged(String),
}

#[derive(Debug, Serialize)]
pub struct History {
    pub game: String,
    /// Oldest first.
    pub versions: Vec<Snapshot>,
}

/// Versioned backups in `<root>\Library\<game>\`: one JSON file per version, shared content files.
pub struct BackupStore {
    root: PathBuf,
    folders: Folders,
}

/// Held while writing. The old app locks the same file, so both cannot collide.
pub(crate) struct Lock(#[allow(dead_code)] File);

impl BackupStore {
    pub fn new(root: impl Into<PathBuf>, folders: Folders) -> Self {
        Self { root: root.into(), folders }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn folders(&self) -> &Folders {
        &self.folders
    }

    /// Reads all versions of all games. Damaged entries are reported, not fatal.
    pub fn histories(&self) -> Result<(Vec<History>, Vec<Error>)> {
        let mut histories: BTreeMap<String, History> = BTreeMap::new();
        let mut problems = Vec::new();
        for folder in list(&self.root.join("Library"))? {
            let (versions, mut failed) = read_versions(&folder)?;
            problems.append(&mut failed);
            if let Some(last) = versions.last() {
                histories.insert(last.game.to_lowercase(), History { game: last.game.clone(), versions });
            }
        }
        Ok((histories.into_values().collect(), problems))
    }

    /// Versions of one game, oldest first.
    pub fn versions(&self, game: &str) -> Result<Vec<Snapshot>> {
        read_versions(&self.game_folder(game)).map(|(versions, _)| versions)
    }

    pub fn version(&self, game: &str, id: &str) -> Result<Snapshot> {
        self.versions(game)?
            .into_iter()
            .find(|version| version.id == id)
            .ok_or_else(|| Error::UnknownVersion(id.to_owned()))
    }

    /// Stores the current saves. Fails as a whole if any file cannot be read.
    pub fn backup(&self, game: &Game, kind: Kind, retention: Retention) -> Result<Outcome> {
        if !game.has_saves() {
            return Err(Error::NoSaves(game.name.clone()));
        }
        let _lock = self.lock()?;
        let paths: Vec<String> = game.files.iter().map(|file| files::normalize(&file.path)).collect();
        let snapshot = self.capture(&game.name, kind, &paths, &game.registry)?;
        if snapshot.files.is_empty() && snapshot.registry.is_none() {
            return Err(Error::NoSaves(game.name.clone()));
        }
        let latest = self.versions(&game.name)?.into_iter().rfind(|version| version.kind != Kind::BeforeRestore);
        if let Some(latest) = latest
            && same_content(&latest, &snapshot)
        {
            return Ok(Outcome::Unchanged(latest.id));
        }
        self.write(&snapshot)?;
        self.prune(&game.name, retention)?;
        Ok(Outcome::Created(snapshot))
    }

    /// Whether a version still equals the saves on this PC. Compares size and time, not content.
    pub fn is_current(&self, snapshot: &Snapshot, game: &Game) -> bool {
        let stored: HashMap<String, &StoredFile> =
            snapshot.files.iter().map(|file| (file.location.path.to_lowercase(), file)).collect();
        let files_match = game.files.len() == stored.len()
            && game.files.iter().all(|file| {
                stored.get(&files::normalize(&file.path).to_lowercase()).is_some_and(|stored| {
                    stored.blob.size == file.size && (stored.modified.is_none() || stored.modified == file.modified)
                })
            });
        let registry_hash = || {
            let keys = registry::capture(&game.registry).ok().filter(|keys| !keys.is_empty())?;
            Some(blake3::hash(&serde_json::to_vec(&keys).ok()?).to_hex().to_string())
        };
        files_match && snapshot.registry.as_ref().map(|blob| blob.hash.clone()) == registry_hash()
    }

    /// Copies files and registry keys into the store without recording a version yet.
    pub(crate) fn capture(&self, game: &str, kind: Kind, paths: &[String], keys: &[String]) -> Result<Snapshot> {
        let folder = self.game_folder(game);
        let mut files = Vec::with_capacity(paths.len());
        for path in paths {
            if files::is_within(path, &files::normalize(&self.root.to_string_lossy())) {
                return Err(Error::BadPath(path.clone()));
            }
            // A save deleted since the scan is simply no longer part of the state.
            if let Some((blob, modified)) = store_file(&folder, path)? {
                files.push(StoredFile { location: Location::new(path, &self.folders), blob, modified });
            }
        }
        files.sort_by_key(|file| file.location.path.to_lowercase());

        let keys = registry::capture(keys)?;
        Ok(Snapshot {
            format: FORMAT,
            id: self.new_id(game),
            game: game.to_owned(),
            created: Utc::now(),
            kind,
            note: String::new(),
            locked: false,
            files,
            registry: self.store_registry(game, &keys)?,
            absent: Vec::new(),
            absent_registry: Vec::new(),
            source: None,
        })
    }

    pub(crate) fn store_registry(&self, game: &str, keys: &[KeyData]) -> Result<Option<Blob>> {
        if keys.is_empty() {
            return Ok(None);
        }
        let json = serde_json::to_vec(keys).map_err(|e| Error::Registry(e.to_string()))?;
        self.store_content(game, &mut json.as_slice()).map(Some)
    }

    pub(crate) fn store_content(&self, game: &str, content: &mut dyn Read) -> Result<Blob> {
        let folder = self.game_folder(game);
        store_stream(&folder, content, &folder)
    }

    fn new_id(&self, game: &str) -> String {
        self.free_id(game, Utc::now())
    }

    /// Version ids are timestamps, so they sort by age.
    pub(crate) fn free_id(&self, game: &str, when: DateTime<Utc>) -> String {
        let versions = self.game_folder(game).join("versions");
        let mut when = when;
        loop {
            let id = when.format("%Y%m%dT%H%M%S%3fZ").to_string();
            if !versions.join(format!("{id}.json")).exists() {
                return id;
            }
            when += Duration::from_millis(1);
        }
    }

    pub(crate) fn write(&self, snapshot: &Snapshot) -> Result<()> {
        let folder = self.game_folder(&snapshot.game).join("versions");
        fs::create_dir_all(&folder).at(&folder)?;
        let json = serde_json::to_vec_pretty(snapshot).map_err(|e| Error::Damaged(e.to_string()))?;
        write_atomically(&folder.join(format!("{}.json", snapshot.id)), |file| file.write_all(&json))
    }

    /// Changes the note or lock of a version.
    pub fn annotate(&self, game: &str, id: &str, note: Option<String>, locked: Option<bool>) -> Result<Snapshot> {
        let _lock = self.lock()?;
        let mut snapshot = self.version(game, id)?;
        snapshot.note = note.unwrap_or(snapshot.note);
        snapshot.locked = locked.unwrap_or(snapshot.locked);
        self.write(&snapshot)?;
        Ok(snapshot)
    }

    pub fn delete(&self, game: &str, id: &str) -> Result<()> {
        let _lock = self.lock()?;
        self.version(game, id)?;
        self.remove(game, &[id.to_owned()])
    }

    /// Applies the retention rules to one game. The caller holds the lock.
    pub(crate) fn prune(&self, game: &str, retention: Retention) -> Result<()> {
        let versions = self.versions(game)?;
        let keep = keep(&versions, retention);
        let expired: Vec<String> =
            versions.into_iter().map(|version| version.id).filter(|id| !keep.contains(id)).collect();
        if expired.is_empty() { Ok(()) } else { self.remove(game, &expired) }
    }

    fn remove(&self, game: &str, ids: &[String]) -> Result<()> {
        let folder = self.game_folder(game);
        for id in ids {
            let path = folder.join("versions").join(format!("{id}.json"));
            fs::remove_file(&path).at(&path)?;
        }
        // Without every version readable we cannot know which content is still needed.
        let (versions, problems) = read_versions(&folder)?;
        if !problems.is_empty() {
            return Ok(());
        }
        let used: HashSet<&str> = versions.iter().flat_map(Snapshot::blobs).map(|blob| blob.hash.as_str()).collect();
        for group in list(&folder.join("content"))? {
            // Temporary files of an interrupted backup lie next to the groups.
            if !group.is_dir() {
                continue;
            }
            for path in list(&group)? {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if !used.contains(name.as_str()) {
                    fs::remove_file(&path).at(&path)?;
                }
            }
        }
        Ok(())
    }

    /// Reads all content of a version again and compares its checksums.
    pub fn verify(&self, snapshot: &Snapshot) -> Vec<Error> {
        snapshot.blobs().filter_map(|blob| self.read_blob(&snapshot.game, blob, &mut io::sink()).err()).collect()
    }

    /// Copies verified content to `output`. On an error the output must be discarded.
    pub(crate) fn read_blob(&self, game: &str, blob: &Blob, output: &mut dyn Write) -> Result<()> {
        let path = blob_path(&self.game_folder(game), &blob.hash)?;
        let file = File::open(&path).at(&path)?;
        let mut content = zstd::Decoder::new(file).at(&path)?;
        let (hash, size) = copy_hashed(&mut content, output).at(&path)?;
        if hash == blob.hash && size == blob.size { Ok(()) } else { Err(Error::Damaged(path.display().to_string())) }
    }

    pub(crate) fn read_registry(&self, snapshot: &Snapshot) -> Result<Vec<KeyData>> {
        let Some(blob) = &snapshot.registry else { return Ok(Vec::new()) };
        let mut json = Vec::new();
        self.read_blob(&snapshot.game, blob, &mut json)?;
        serde_json::from_slice(&json).map_err(|e| Error::Damaged(e.to_string()))
    }

    pub(crate) fn lock(&self) -> Result<Lock> {
        // Do not silently recreate the folder of a drive that is not connected.
        let parent = self.root.parent().unwrap_or(&self.root);
        fs::metadata(parent).at(parent)?;
        fs::create_dir_all(&self.root).at(&self.root)?;
        let path = self.root.join(".savedock.lock");
        const SHARING_VIOLATION: i32 = 32;
        match OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(&path) {
            Ok(file) => Ok(Lock(file)),
            Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Err(Error::Busy),
            Err(e) => Err(e).at(&path),
        }
    }

    fn game_folder(&self, game: &str) -> PathBuf {
        let readable: String =
            game.chars().take(60).map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
        let hash = blake3::hash(game.to_lowercase().as_bytes()).to_hex();
        self.root.join("Library").join(format!("{}-{}", readable.trim_matches([' ', '.']), &hash[..12]))
    }
}

fn same_content(a: &Snapshot, b: &Snapshot) -> bool {
    a.registry == b.registry
        && a.files.len() == b.files.len()
        && a.files.iter().zip(&b.files).all(|(a, b)| a.location == b.location && a.blob == b.blob)
}

fn keep(versions: &[Snapshot], retention: Retention) -> HashSet<String> {
    let mut keep: HashSet<String> =
        versions.iter().filter(|version| version.locked).map(|version| version.id.clone()).collect();
    let newest = |before_restore: bool| {
        versions.iter().rev().filter(move |v| !v.locked && (v.kind == Kind::BeforeRestore) == before_restore)
    };
    keep.extend(newest(true).take(KEEP_BEFORE_RESTORE).map(|version| version.id.clone()));
    // Always keep the newest one, whatever the settings say.
    keep.extend(newest(false).take(retention.last.max(1)).map(|version| version.id.clone()));

    let day = |version: &Snapshot| version.created.with_timezone(&Local).date_naive();
    let mut days = HashSet::new();
    let mut weeks = HashSet::new();
    for version in newest(false) {
        let day = day(version);
        if days.len() < retention.daily && days.insert(day) {
            keep.insert(version.id.clone());
        }
        let week = day.iso_week();
        if weeks.len() < retention.weekly && weeks.insert((week.year(), week.week())) {
            keep.insert(version.id.clone());
        }
    }
    keep
}

fn read_versions(folder: &Path) -> Result<(Vec<Snapshot>, Vec<Error>)> {
    let mut versions: Vec<Snapshot> = Vec::new();
    let mut problems = Vec::new();
    for path in list(&folder.join("versions"))? {
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let snapshot = fs::read(&path).at(&path).and_then(|json| {
            serde_json::from_slice::<Snapshot>(&json).map_err(|e| Error::Damaged(format!("{}: {e}", path.display())))
        });
        match snapshot {
            Ok(s) if s.format == FORMAT && path.file_stem().is_some_and(|name| name == s.id.as_str()) => {
                versions.push(s);
            }
            Ok(_) => problems.push(Error::Damaged(path.display().to_string())),
            Err(error) => problems.push(error),
        }
    }
    versions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((versions, problems))
}

/// The entries of a folder. A missing folder is empty; other errors are reported.
pub(crate) fn list(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).at(folder),
    };
    entries.map(|entry| entry.map(|entry| entry.path()).at(folder)).collect()
}

/// Stores a file that a running game may still be writing to. Returns `None` if it is gone.
fn store_file(folder: &Path, path: &str) -> Result<Option<(Blob, Option<DateTime<Utc>>)>> {
    const ATTEMPTS: u32 = 4;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).at(path),
        };
        let before = file.metadata().at(path)?;
        let blob = store_stream(folder, &mut file, Path::new(path))?;
        let after = file.metadata().at(path)?;
        let modified = after.modified().ok();
        if before.len() == after.len() && blob.size == after.len() && before.modified().ok() == modified {
            return Ok(Some((blob, modified.map(DateTime::from))));
        }
    }
    Err(Error::FileChanging(path.to_owned()))
}

/// Compresses to a temporary file while hashing, then moves it to its final name.
fn store_stream(folder: &Path, content: &mut dyn Read, source: &Path) -> Result<Blob> {
    let content_folder = folder.join("content");
    fs::create_dir_all(&content_folder).at(&content_folder)?;
    let temporary = Temporary::new(&content_folder);
    let mut target = File::create(&temporary.0).at(&temporary.0)?;
    let mut encoder = zstd::Encoder::new(&mut target, 3).at(&temporary.0)?;
    let (hash, size) = copy_hashed(content, &mut encoder).at(source)?;
    encoder.finish().at(&temporary.0)?;

    let blob = Blob { hash, size };
    let path = blob_path(folder, &blob.hash)?;
    if !path.exists() {
        target.sync_all().at(&temporary.0)?;
        drop(target);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        fs::rename(&temporary.0, &path).at(&path)?;
    }
    Ok(blob)
}

fn copy_hashed(input: &mut dyn Read, output: &mut dyn Write) -> io::Result<(String, u64)> {
    let mut input = BufReader::with_capacity(128 * 1024, input);
    let mut hasher = blake3::Hasher::new();
    let mut size = 0;
    loop {
        let chunk = io::BufRead::fill_buf(&mut input)?;
        let count = chunk.len();
        if count == 0 {
            return Ok((hasher.finalize().to_hex().to_string(), size));
        }
        hasher.update(chunk);
        output.write_all(chunk)?;
        size += count as u64;
        io::BufRead::consume(&mut input, count);
    }
}

fn blob_path(folder: &Path, hash: &str) -> Result<PathBuf> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Damaged(format!("invalid checksum {hash}")));
    }
    Ok(folder.join("content").join(&hash[..2]).join(hash))
}

/// A temporary file that disappears if it was not moved to its final name.
pub(crate) struct Temporary(pub PathBuf);

impl Temporary {
    pub fn new(folder: &Path) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let time = Utc::now().timestamp_micros();
        Self(folder.join(format!(".savedock-{}-{time}-{number}.tmp", std::process::id())))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn write_atomically(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> Result<()> {
    let temporary = Temporary::new(path.parent().unwrap_or(path));
    let mut file = File::create(&temporary.0).at(&temporary.0)?;
    write(&mut file).and_then(|()| file.sync_all()).at(&temporary.0)?;
    drop(file);
    fs::rename(&temporary.0, path).at(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: usize, days_ago: i64, kind: Kind, locked: bool) -> Snapshot {
        Snapshot {
            format: FORMAT,
            id: format!("{id:03}"),
            game: "Game".into(),
            created: Utc::now() - chrono::Duration::days(days_ago),
            kind,
            note: String::new(),
            locked,
            files: Vec::new(),
            registry: None,
            absent: Vec::new(),
            absent_registry: Vec::new(),
            source: None,
        }
    }

    fn kept(versions: &[Snapshot], last: usize, daily: usize, weekly: usize) -> Vec<String> {
        let mut ids: Vec<String> = keep(versions, Retention { last, daily, weekly }).into_iter().collect();
        ids.sort();
        ids
    }

    #[test]
    fn retention_rules_add_up() {
        let mut versions = vec![version(0, 50, Kind::Manual, true)];
        versions.extend((1..=5).map(|id| version(id, 10 - id as i64, Kind::Manual, false)));
        assert_eq!(kept(&versions, 2, 0, 0), ["000", "004", "005"]);
        assert_eq!(kept(&versions, 1, 3, 0), ["000", "003", "004", "005"]);
        assert_eq!(kept(&versions, 0, 0, 0), ["000", "005"]);
    }

    #[test]
    fn restore_points_have_their_own_limit() {
        let mut versions = vec![version(0, 1, Kind::Manual, false)];
        versions.extend((1..=7).map(|id| version(id, 0, Kind::BeforeRestore, false)));
        assert_eq!(kept(&versions, 1, 0, 0), ["000", "003", "004", "005", "006", "007"]);
    }

    #[test]
    fn restored_paths_cannot_escape() {
        let folders = Folders::new([("home", Some(r"C:\Users\me".to_owned()))]);
        let resolve = |path: &str, anchor: Option<&str>| {
            let anchor = anchor.map(|rest| ("home".to_owned(), rest.to_owned()));
            Location { path: path.into(), anchor }.resolve(&folders)
        };
        assert_eq!(resolve("x", Some(r"Saves\a.sav")).unwrap(), r"C:\Users\me\Saves\a.sav");
        assert!(resolve("x", Some(r"..\other\a.sav")).is_err());
        assert!(resolve(r"C:\a\..\b", None).is_err());
        assert!(resolve(r"C:\a.txt:stream", None).is_err());
        assert!(resolve(r"\\?\C:\a", None).is_err());
        assert!(resolve(r"C:\", None).is_err());
    }
}
