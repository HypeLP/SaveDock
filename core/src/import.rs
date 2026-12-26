//! Copies backups of earlier SaveDock versions into the library. The old files stay untouched.

use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::{
    Error, Result,
    error::At,
    files::{join, normalize, split_root},
    registry::{KeyData, ValueData, to_hex, validate},
    store::{BackupStore, Kind, Location, Snapshot, StoredFile, list},
};

#[derive(Debug, Default, Serialize)]
pub struct ImportReport {
    pub imported: usize,
    /// Versions that an earlier import already copied.
    pub known: usize,
    pub problems: Vec<String>,
}

/// One old version, independent of the format it was stored in.
struct OldVersion {
    game: String,
    source: String,
    created: DateTime<Utc>,
    files: Vec<OldFile>,
    registry: Option<OldFile>,
}

struct OldFile {
    location: Location,
    modified: Option<DateTime<Utc>>,
    archive: String,
    entry: String,
    hash: Option<String>,
    size: Option<u64>,
}

impl BackupStore {
    /// Whether the backup folder contains versions made by the old app.
    pub fn has_old_backups(&self) -> bool {
        let has = |folder: &Path, file: &str| {
            list(folder).is_ok_and(|folders| folders.iter().any(|folder| folder.join(file).is_file()))
        };
        has(&self.root().join("SaveDock"), "index.json") || has(self.root(), "mapping.yaml")
    }

    pub fn import_old(&self) -> Result<ImportReport> {
        let _lock = self.lock()?;
        let mut report = ImportReport::default();
        for folder in list(&self.root().join("SaveDock"))? {
            if folder.join("index.json").is_file() {
                self.import_folder::<Sha256>(&folder, read_index(&folder), read_registry_json, &mut report);
            }
        }
        for folder in list(self.root())? {
            if folder.join("mapping.yaml").is_file() {
                let versions = self.read_mapping(&folder);
                self.import_folder::<Sha1>(&folder, versions, read_registry_text, &mut report);
            }
        }
        Ok(report)
    }

    fn import_folder<D: Digest>(
        &self,
        folder: &Path,
        versions: Result<Vec<OldVersion>>,
        parse_registry: fn(&[u8]) -> Result<Vec<KeyData>>,
        report: &mut ImportReport,
    ) {
        let versions = match versions {
            Ok(versions) => versions,
            Err(error) => return report.problems.push(format!("{}: {error}", folder.display())),
        };
        let mut archives = HashMap::new();
        for version in versions {
            match self.import_version::<D>(folder, &version, parse_registry, &mut archives) {
                Ok(true) => report.imported += 1,
                Ok(false) => report.known += 1,
                Err(error) => report.problems.push(format!("{}: {error}", version.source)),
            }
        }
    }

    fn import_version<D: Digest>(
        &self,
        folder: &Path,
        old: &OldVersion,
        parse_registry: fn(&[u8]) -> Result<Vec<KeyData>>,
        archives: &mut HashMap<String, ZipArchive<File>>,
    ) -> Result<bool> {
        if self.versions(&old.game)?.iter().any(|version| version.source.as_ref() == Some(&old.source)) {
            return Ok(false);
        }

        let mut files = Vec::with_capacity(old.files.len());
        for file in &old.files {
            file.location.resolve(self.folders())?;
            let blob = read_entry::<D, _>(folder, file, archives, |content| self.store_content(&old.game, content))?;
            files.push(StoredFile { location: file.location.clone(), blob, modified: file.modified });
        }
        files.sort_by_key(|file| file.location.path.to_lowercase());

        let mut keys = Vec::new();
        if let Some(registry) = &old.registry {
            let bytes = read_entry::<D, _>(folder, registry, archives, |content| {
                let mut bytes = Vec::new();
                content.read_to_end(&mut bytes).at(&registry.archive)?;
                Ok(bytes)
            })?;
            keys = parse_registry(&bytes)?;
            validate(&keys, &[])?;
        }
        if files.is_empty() && keys.is_empty() {
            return Err(Error::NoSaves(old.game.clone()));
        }

        self.write(&Snapshot {
            format: 1,
            id: self.free_id(&old.game, old.created),
            game: old.game.clone(),
            created: old.created,
            kind: Kind::Imported,
            note: String::new(),
            locked: false,
            files,
            registry: self.store_registry(&old.game, &keys)?,
            absent: Vec::new(),
            absent_registry: Vec::new(),
            source: Some(old.source.clone()),
        })?;
        Ok(true)
    }

    /// The first prototype used Ludusavi's `mapping.yaml` with full ZIPs and differential children.
    fn read_mapping(&self, folder: &Path) -> Result<Vec<OldVersion>> {
        let path = folder.join("mapping.yaml");
        let text = fs::read_to_string(&path).at(&path)?;
        let mapping: Mapping = serde_yaml_ng::from_str(&text).map_err(|e| Error::Damaged(e.to_string()))?;
        if mapping.name.trim().is_empty() {
            return Err(Error::Damaged("mapping.yaml has no game name".into()));
        }

        let mut versions = Vec::new();
        for full in &mapping.backups {
            for diff in std::iter::once(None).chain(full.children.iter().map(Some)) {
                let selected = diff.unwrap_or(full);
                if !selected.name.to_lowercase().ends_with(".zip") {
                    continue;
                }
                let mut records: BTreeMap<&String, (&MappingFile, &str)> = BTreeMap::new();
                for part in std::iter::once(full).chain(diff) {
                    for (path, file) in &part.files {
                        match file {
                            Some(file) => records.insert(path, (file, &part.name)),
                            None => records.remove(path),
                        };
                    }
                }
                let files = records
                    .into_iter()
                    .map(|(path, (file, archive))| {
                        Ok(OldFile {
                            location: Location::new(&normalize(path), self.folders()),
                            modified: None,
                            archive: archive.to_owned(),
                            entry: mapping.entry(path)?,
                            hash: file.hash.clone(),
                            size: Some(file.size),
                        })
                    })
                    .collect::<Result<_>>()?;
                let own = diff.and_then(|diff| Some((diff.registry.as_ref()?, &diff.name)));
                let registry = own.or_else(|| Some((full.registry.as_ref()?, &full.name)));
                versions.push(OldVersion {
                    game: mapping.name.clone(),
                    source: source(folder, &selected.name),
                    created: selected.when,
                    files,
                    registry: registry.and_then(|(registry, archive)| {
                        Some(registry_file("registry.reg", archive, registry.hash.clone()?))
                    }),
                });
            }
        }
        Ok(versions)
    }
}

fn source(folder: &Path, archive: &str) -> String {
    format!("{}/{archive}", folder.file_name().unwrap_or_default().to_string_lossy())
}

fn registry_file(entry: &str, archive: &str, hash: String) -> OldFile {
    OldFile {
        location: Location { path: String::new(), anchor: None },
        modified: None,
        archive: archive.to_owned(),
        entry: entry.to_owned(),
        hash: Some(hash),
        size: None,
    }
}

/// Passes an archive entry to `read` and checks its original checksum afterwards.
fn read_entry<D: Digest, T>(
    folder: &Path,
    file: &OldFile,
    archives: &mut HashMap<String, ZipArchive<File>>,
    read: impl FnOnce(&mut dyn Read) -> Result<T>,
) -> Result<T> {
    if file.archive.contains(['/', '\\', ':']) {
        return Err(Error::BadPath(file.archive.clone()));
    }
    let path = folder.join(&file.archive);
    let damaged = || Error::Damaged(format!("{} in {}", file.entry, path.display()));
    if !archives.contains_key(&file.archive) {
        let archive = ZipArchive::new(File::open(&path).at(&path)?).map_err(|_| damaged())?;
        archives.insert(file.archive.clone(), archive);
    }
    let archive = archives.get_mut(&file.archive).ok_or_else(damaged)?;
    let entry = archive.by_name(&file.entry).map_err(|_| damaged())?;
    let mut content = Hashing { inner: entry, digest: D::new(), size: 0 };
    let result = read(&mut content)?;
    let intact = file.size.is_none_or(|size| size == content.size)
        && file.hash.as_ref().is_none_or(|hash| hash.eq_ignore_ascii_case(&to_hex(&content.digest.finalize())));
    if intact { Ok(result) } else { Err(damaged()) }
}

struct Hashing<R, D> {
    inner: R,
    digest: D,
    size: u64,
}

impl<R: Read, D: Digest> Read for Hashing<R, D> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.digest.update(&buffer[..count]);
        self.size += count as u64;
        Ok(count)
    }
}

#[derive(Deserialize)]
struct Index {
    game: String,
    snapshots: Vec<IndexSnapshot>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexSnapshot {
    name: String,
    when: DateTime<Utc>,
    base: Option<String>,
    files: Vec<IndexFile>,
    registry_hash: Option<String>,
    #[serde(default)]
    hidden: bool,
}

#[derive(Deserialize)]
struct IndexFile {
    path: String,
    hash: String,
    size: u64,
    when: DateTime<Utc>,
    anchor: Option<String>,
    relative: Option<String>,
}

fn read_index(folder: &Path) -> Result<Vec<OldVersion>> {
    let path = folder.join("index.json");
    let json = fs::read(&path).at(&path)?;
    let index: Index = serde_json::from_slice(&json).map_err(|e| Error::Damaged(e.to_string()))?;
    let mut versions = Vec::new();
    for snapshot in index.snapshots.iter().filter(|snapshot| !snapshot.hidden) {
        // A differential ZIP holds only content that its full backup lacks.
        let base = snapshot.base.as_ref().and_then(|base| index.snapshots.iter().find(|s| s.name == *base));
        if snapshot.base.is_some() && base.is_none() {
            return Err(Error::Damaged(format!("the full backup for {} is missing", snapshot.name)));
        }
        let archive_with = |in_base: &dyn Fn(&IndexSnapshot) -> bool| match base {
            Some(base) if in_base(base) => base.name.clone(),
            _ => snapshot.name.clone(),
        };
        let files = snapshot
            .files
            .iter()
            .map(|file| OldFile {
                location: Location { path: file.path.clone(), anchor: file.anchor.clone().zip(file.relative.clone()) },
                modified: Some(file.when),
                archive: archive_with(&|base| base.files.iter().any(|known| known.hash == file.hash)),
                entry: format!("files/{}.bin", file.hash),
                hash: Some(file.hash.clone()),
                size: Some(file.size),
            })
            .collect();
        let registry = snapshot.registry_hash.as_ref().map(|hash| {
            let archive = archive_with(&|base| base.registry_hash.as_ref() == Some(hash));
            registry_file("registry.json", &archive, hash.clone())
        });
        versions.push(OldVersion {
            game: index.game.clone(),
            source: source(folder, &snapshot.name),
            created: snapshot.when,
            files,
            registry,
        });
    }
    Ok(versions)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OldKey {
    path: String,
    values: Vec<OldValue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OldValue {
    name: String,
    kind: i32,
    data: String,
}

fn read_registry_json(json: &[u8]) -> Result<Vec<KeyData>> {
    let keys: Vec<OldKey> = serde_json::from_slice(json).map_err(|e| Error::Registry(e.to_string()))?;
    keys.into_iter()
        .map(|key| {
            let values = key.values.into_iter().map(convert_value).collect::<Result<_>>()?;
            Ok(KeyData { path: key.path, values })
        })
        .collect()
}

/// The old format stored values as text, depending on their type.
fn convert_value(value: OldValue) -> Result<ValueData> {
    let bad = || Error::Registry(value.name.clone());
    let bytes = match value.kind {
        1 | 2 => utf16([value.data.as_str()]),
        4 => value.data.parse::<i32>().map_err(|_| bad())?.to_le_bytes().to_vec(),
        11 => value.data.parse::<i64>().map_err(|_| bad())?.to_le_bytes().to_vec(),
        7 => {
            let items: Vec<String> = serde_json::from_str(&value.data).map_err(|_| bad())?;
            utf16(items.iter().map(String::as_str).chain([""]))
        }
        3 | -1 => base64(&value.data).ok_or_else(bad)?,
        _ => return Err(bad()),
    };
    Ok(ValueData { kind: value.kind.max(0) as u32, data: to_hex(&bytes), name: value.name })
}

fn utf16<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    items.into_iter().flat_map(|item| item.encode_utf16().chain([0])).flat_map(u16::to_le_bytes).collect()
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = buffer << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    Some(bytes)
}

/// Reads the `.reg` text format.
fn read_registry_text(bytes: &[u8]) -> Result<Vec<KeyData>> {
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => {
            let wide: Vec<u16> = rest.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
            String::from_utf16_lossy(&wide)
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let mut keys: Vec<KeyData> = Vec::new();
    let mut lines = text.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with(';') || line.starts_with("Windows Registry Editor") || line == "REGEDIT4"
        {
            continue;
        }
        if let Some(path) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            keys.push(KeyData { path: path.to_owned(), values: Vec::new() });
            continue;
        }
        let mut line = line.to_owned();
        // Only hex data continues on the next line; a string may legitimately end in a backslash.
        while line.ends_with('\\') {
            line.pop();
            line.push_str(lines.next().ok_or(Error::Registry("incomplete line".into()))?);
        }
        let value = read_registry_line(&line).ok_or_else(|| Error::Registry(line.clone()))?;
        keys.last_mut().ok_or(Error::Registry(line))?.values.push(value);
    }
    Ok(keys)
}

fn read_registry_line(line: &str) -> Option<ValueData> {
    let (name, rest) = match line.strip_prefix('@') {
        Some(rest) => (String::new(), rest),
        None => unquote(line)?,
    };
    let value = rest.trim_start().strip_prefix('=')?.trim_start();
    let (kind, bytes) = if value.starts_with('"') {
        (1, utf16([unquote(value)?.0.as_str()]))
    } else if let Some(number) = value.strip_prefix("dword:") {
        (4, u32::from_str_radix(number.trim(), 16).ok()?.to_le_bytes().to_vec())
    } else {
        let (kind, data) = value.strip_prefix("hex")?.split_once(':')?;
        let kind = match kind {
            "" => 3,
            _ => u32::from_str_radix(kind.strip_prefix('(')?.strip_suffix(')')?, 16).ok()?,
        };
        let digits: String = data.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
        (kind, crate::registry::from_hex(&digits)?)
    };
    Some(ValueData { name, kind, data: to_hex(&bytes) })
}

fn unquote(text: &str) -> Option<(String, &str)> {
    let text = text.strip_prefix('"')?;
    let mut result = String::new();
    let mut chars = text.char_indices();
    while let Some((position, c)) = chars.next() {
        match c {
            '"' => return Some((result, &text[position + 1..])),
            '\\' => result.push(chars.next()?.1),
            _ => result.push(c),
        }
    }
    None
}

#[derive(Deserialize)]
struct Mapping {
    #[serde(default)]
    name: String,
    #[serde(default)]
    drives: BTreeMap<String, String>,
    #[serde(default)]
    backups: Vec<MappingBackup>,
}

#[derive(Deserialize)]
struct MappingBackup {
    name: String,
    when: DateTime<Utc>,
    #[serde(default)]
    files: BTreeMap<String, Option<MappingFile>>,
    registry: Option<MappingRegistry>,
    #[serde(default)]
    children: Vec<MappingBackup>,
}

#[derive(Deserialize)]
struct MappingFile {
    hash: Option<String>,
    size: u64,
}

#[derive(Deserialize)]
struct MappingRegistry {
    hash: Option<String>,
}

impl Mapping {
    /// `C:/a/b` is stored as `drive-C/a/b`, with the drive names listed in the file.
    fn entry(&self, path: &str) -> Result<String> {
        let path = normalize(path);
        let (root, rest) = split_root(&path).ok_or_else(|| Error::BadPath(path.clone()))?;
        let drive = self
            .drives
            .iter()
            .find(|(_, drive)| join(&normalize(drive), "").eq_ignore_ascii_case(root))
            .ok_or_else(|| Error::Damaged(format!("no drive for {path} in mapping.yaml")))?;
        Ok(format!("{}/{}", drive.0, rest.replace('\\', "/")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_registry_text() {
        let text = "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Game]\r\n\
            \"Na\\\"me\"=\"C:\\\\dir\"\r\n@=dword:0000000a\r\n\"bin\"=hex:01,02,\\\r\n  03\r\n\"q\"=hex(b):01,00,00,00,00,00,00,00\r\n";
        let keys = read_registry_text(text.as_bytes()).unwrap();
        let values = &keys[0].values;
        assert_eq!((values[0].name.as_str(), values[0].kind), ("Na\"me", 1));
        assert_eq!(values[0].data, to_hex(&utf16(["C:\\dir"])));
        assert_eq!((values[1].kind, values[1].data.as_str()), (4, "0a000000"));
        assert_eq!((values[2].kind, values[2].data.as_str()), (3, "010203"));
        assert_eq!(values[3].kind, 11);
    }

    #[test]
    fn converts_old_registry_values() {
        let json = br#"[{"Path":"HKEY_CURRENT_USER\\Software\\Game","Values":[
            {"Name":"n","Kind":4,"Data":"-1"},{"Name":"b","Kind":3,"Data":"AQID/w=="},
            {"Name":"m","Kind":7,"Data":"[\"a\",\"b\"]"}]}]"#;
        let keys = read_registry_json(json).unwrap();
        let data: Vec<&str> = keys[0].values.iter().map(|value| value.data.as_str()).collect();
        assert_eq!(data, ["ffffffff", "010203ff", "61000000620000000000"]);
    }
}
