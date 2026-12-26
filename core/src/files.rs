use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    rc::Rc,
    time::SystemTime,
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::folders::Folders;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundFile {
    pub path: String,
    pub size: u64,
    pub modified: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    File,
    Folder,
    /// A symbolic link or junction. Followed when named explicitly, never through a wildcard.
    Link,
}

#[derive(Clone)]
struct Entry {
    name: String,
    kind: Kind,
    size: u64,
    modified: Option<SystemTime>,
}

type Listing = Rc<HashMap<String, Entry>>;
pub type Found = BTreeMap<String, FoundFile>;

/// Resolves path patterns while reading every folder at most once.
///
/// The catalog has tens of thousands of patterns that share a few parent folders. Probing each
/// pattern on disk would be slow; here a missing folder costs one map lookup.
pub struct FileIndex {
    listings: HashMap<String, Option<Listing>>,
    excluded: Vec<String>,
    shared: HashSet<String>,
    /// Paths that exist but cannot be backed up, because their names are not valid Unicode.
    pub skipped: Vec<String>,
}

impl FileIndex {
    pub fn new(folders: &Folders, excluded: &[String]) -> Self {
        Self {
            listings: HashMap::new(),
            excluded: excluded.iter().map(|path| normalize(path)).collect(),
            shared: folders.shared().map(str::to_lowercase).collect(),
            skipped: Vec::new(),
        }
    }

    /// Adds all files matched by a catalog pattern. Matched folders contribute everything inside.
    pub fn find(&mut self, pattern: &str, found: &mut Found) {
        let pattern = normalize(pattern);
        if let Some((root, rest)) = split_root(&pattern) {
            let segments: Vec<&str> = rest.split('\\').filter(|part| !part.is_empty()).collect();
            if !segments.is_empty() && !segments.contains(&"..") {
                self.walk(root, &segments, found);
            }
        }
    }

    /// Adds a file or folder the user picked, without interpreting wildcards.
    pub fn find_exact(&mut self, path: &str, found: &mut Found) {
        let path = normalize(path);
        if split_root(&path).is_none() || self.is_excluded(&path) {
            return;
        }
        if let Some(entry) = stat(&path) {
            match entry.kind {
                Kind::File => add(path, &entry, found),
                _ => self.collect(&path, found),
            }
        }
    }

    pub fn subfolders(&mut self, folder: &str) -> Vec<String> {
        let mut result: Vec<String> = self.list(folder).map_or_else(Vec::new, |listing| {
            listing.values().filter(|e| e.kind == Kind::Folder).map(|e| join(folder, &e.name)).collect()
        });
        result.sort();
        result
    }

    fn is_excluded(&self, path: &str) -> bool {
        self.excluded.iter().any(|folder| is_within(path, folder))
    }

    fn walk(&mut self, folder: &str, segments: &[&str], found: &mut Found) {
        if self.is_excluded(folder) {
            return;
        }
        let Some((segment, rest)) = segments.split_first() else {
            if !self.shared.contains(&folder.to_lowercase()) {
                self.collect(folder, found);
            }
            return;
        };

        if *segment == "**" {
            self.walk(folder, rest, found);
            if !rest.is_empty() {
                for child in self.subfolders(folder) {
                    self.walk(&child, segments, found);
                }
            }
            return;
        }

        let listing = self.list(folder);
        // A literal name wins, so brackets in real folder names are not mistaken for a pattern.
        let literal = match &listing {
            Some(listing) => listing.get(&segment.to_lowercase()).cloned(),
            None if !is_pattern(segment) => stat(&join(folder, segment)),
            None => None,
        };
        if let Some(entry) = literal {
            self.enter(folder, &entry, rest, found);
        } else if is_pattern(segment)
            && let Some(listing) = listing
        {
            let pattern: Vec<char> = segment.to_lowercase().chars().collect();
            let matches: Vec<Entry> = listing
                .iter()
                .filter(|(name, entry)| {
                    entry.kind != Kind::Link && matches(&pattern, &name.chars().collect::<Vec<_>>())
                })
                .map(|(_, entry)| entry.clone())
                .collect();
            for entry in matches {
                self.enter(folder, &entry, rest, found);
            }
        }
    }

    fn enter(&mut self, folder: &str, entry: &Entry, rest: &[&str], found: &mut Found) {
        let path = join(folder, &entry.name);
        let target = if entry.kind == Kind::Link { stat(&path) } else { Some(entry.clone()) };
        match target {
            Some(Entry { kind: Kind::Folder, .. }) => self.walk(&path, rest, found),
            Some(file) if rest.is_empty() && !self.is_excluded(&path) => add(path, &file, found),
            _ => {}
        }
    }

    fn collect(&mut self, folder: &str, found: &mut Found) {
        if self.is_excluded(folder) {
            return;
        }
        let Some(listing) = self.list(folder) else { return };
        for entry in listing.values() {
            let path = join(folder, &entry.name);
            match entry.kind {
                Kind::File => add(path, entry, found),
                Kind::Folder => self.collect(&path, found),
                Kind::Link => {}
            }
        }
    }

    /// `None` means the folder is missing or may not be listed.
    fn list(&mut self, folder: &str) -> Option<Listing> {
        let key = folder.to_lowercase();
        if let Some(known) = self.listings.get(&key) {
            return known.clone();
        }
        let listing = fs::read_dir(folder).ok().map(|entries| {
            let mut listing = HashMap::new();
            for entry in entries.flatten() {
                let name = match entry.file_name().into_string() {
                    Ok(name) => name,
                    Err(_) => {
                        self.skipped.push(entry.path().display().to_string());
                        continue;
                    }
                };
                let Ok(metadata) = entry.metadata() else { continue };
                listing.insert(name.to_lowercase(), describe(name, &metadata));
            }
            Rc::new(listing)
        });
        self.listings.insert(key, listing.clone());
        listing
    }
}

fn describe(name: String, metadata: &fs::Metadata) -> Entry {
    let kind = match metadata.file_type() {
        kind if kind.is_symlink() => Kind::Link,
        kind if kind.is_dir() => Kind::Folder,
        _ => Kind::File,
    };
    Entry { name, kind, size: metadata.len(), modified: metadata.modified().ok() }
}

fn stat(path: &str) -> Option<Entry> {
    let name = path.rsplit('\\').next()?.to_owned();
    fs::metadata(path).ok().map(|metadata| describe(name, &metadata))
}

fn add(path: String, entry: &Entry, found: &mut Found) {
    found.entry(path.to_lowercase()).or_insert_with(|| FoundFile {
        path,
        size: entry.size,
        modified: entry.modified.map(DateTime::from),
    });
}

/// Uses backslashes and drops a trailing separator, except for a drive root.
pub fn normalize(path: &str) -> String {
    let path = path.replace('/', "\\");
    let trimmed = path.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.ends_with(':') { format!("{trimmed}\\") } else { trimmed.to_owned() }
}

pub fn join(folder: &str, name: &str) -> String {
    if folder.ends_with('\\') { format!("{folder}{name}") } else { format!("{folder}\\{name}") }
}

/// Whether `path` is `folder` or lies inside it. Both must be normalized.
pub fn is_within(path: &str, folder: &str) -> bool {
    let (path, folder) = (path.to_lowercase(), folder.to_lowercase());
    path.strip_prefix(&folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\') || folder.ends_with('\\'))
}

/// Splits `C:\a\b` or `\\server\share\a\b` into its root and the rest.
pub fn split_root(path: &str) -> Option<(&str, &str)> {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\" {
        return Some(path.split_at(3));
    }
    let share = path.strip_prefix(r"\\").filter(|rest| !rest.starts_with(['?', '.', '\\']))?;
    let server = share.find('\\')?;
    let end = share[server + 1..].find('\\')? + server + 1;
    (end > server + 1).then(|| path.split_at(end + 3))
}

fn is_pattern(segment: &str) -> bool {
    segment.contains(['*', '?', '['])
}

/// Matches one path segment. Supports `*`, `?` and character classes such as `[0-9]` or `[!a]`.
fn matches(pattern: &[char], name: &[char]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some(('*', rest)) => (0..=name.len()).any(|skip| matches(rest, &name[skip..])),
        Some(('?', rest)) => !name.is_empty() && matches(rest, &name[1..]),
        Some(('[', rest)) if rest.iter().skip(1).any(|c| *c == ']') => {
            let end = rest.iter().skip(1).position(|c| *c == ']').unwrap_or(0) + 1;
            let Some((first, tail)) = name.split_first() else { return false };
            let (negated, class) = match rest[0] {
                '!' if end > 1 => (true, &rest[1..end]),
                _ => (false, &rest[..end]),
            };
            in_class(class, *first) != negated && matches(&rest[end + 1..], tail)
        }
        Some((expected, rest)) => name.first() == Some(expected) && matches(rest, &name[1..]),
    }
}

fn in_class(class: &[char], c: char) -> bool {
    let mut rest = class;
    while let Some((first, tail)) = rest.split_first() {
        if let ['-', last, ..] = tail {
            if (*first..=*last).contains(&c) {
                return true;
            }
            rest = &tail[2..];
        } else {
            if *first == c {
                return true;
            }
            rest = tail;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_match(pattern: &str, name: &str) -> bool {
        matches(&pattern.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
    }

    #[test]
    fn segment_patterns() {
        assert!(is_match("save*.dat", "save01.dat"));
        assert!(is_match("slot?", "slot3"));
        assert!(!is_match("slot?", "slot"));
        assert!(is_match("slot[0-9]", "slot7"));
        assert!(!is_match("slot[!0-9]", "slot7"));
        assert!(!is_match("slot[0-9]", "slotx"));
        assert!(is_match("a[b", "a[b"));
    }

    #[test]
    fn roots_and_containment() {
        assert_eq!(split_root(r"C:\a\b"), Some((r"C:\", r"a\b")));
        assert_eq!(split_root(r"\\nas\share\a"), Some((r"\\nas\share\", "a")));
        assert_eq!(split_root(r"\\?\C:\a"), None);
        assert_eq!(split_root("relative"), None);
        assert!(is_within(r"C:\Games\x", r"c:\games"));
        assert!(!is_within(r"C:\Games2", r"C:\Games"));
        assert!(is_within(r"D:\x", r"D:\"));
    }
}
