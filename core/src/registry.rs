use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use winreg::{RegKey, RegValue, enums::*};

use crate::{Error, Result, restore::Rollback};

pub(crate) const HKCU: RegKey = RegKey::predef(HKEY_CURRENT_USER);
pub(crate) const HKLM: RegKey = RegKey::predef(HKEY_LOCAL_MACHINE);

/// One registry key with its direct values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyData {
    pub path: String,
    pub values: Vec<ValueData>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueData {
    pub name: String,
    /// The Windows type number, for example 1 for a string and 4 for a DWORD.
    pub kind: u32,
    /// The raw value as hexadecimal text, so every type survives unchanged.
    pub data: String,
}

/// Keys and values that a restore is about to create.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbsentKey {
    pub path: String,
    pub values: Vec<String>,
    /// The key itself is missing too.
    pub key: bool,
}

/// Returns the locations where a catalog key exists, including the 32-bit view.
pub fn existing(path: &str) -> Vec<String> {
    let mut candidates = vec![path.replace('/', "\\")];
    if let Ok((hive, key)) = split(path)
        && hive.name == HKLM_NAME
        && !key.to_lowercase().starts_with(r"software\wow6432node\")
    {
        candidates.push(format!(r"{HKLM_NAME}\SOFTWARE\WOW6432Node\{}", &key[SOFTWARE.len()..]));
    }
    candidates.retain(|path| open(path).is_ok_and(|key| key.is_some()));
    candidates
}

/// Reads the given keys with everything below them.
pub fn capture(paths: &[String]) -> Result<Vec<KeyData>> {
    let mut keys = BTreeMap::new();
    for path in paths {
        if let Some(key) = open(path)? {
            capture_key(&key, path.trim_end_matches('\\'), &mut keys)?;
        }
    }
    Ok(keys.into_values().collect())
}

fn capture_key(key: &RegKey, path: &str, keys: &mut BTreeMap<String, KeyData>) -> Result<()> {
    if keys.contains_key(&path.to_lowercase()) {
        return Ok(());
    }
    let mut values = Vec::new();
    for value in key.enum_values() {
        let (name, value) = value.map_err(|e| failed(path, e))?;
        values.push(ValueData { name, kind: value.vtype.clone() as u32, data: to_hex(&value.bytes) });
    }
    values.sort_by_key(|value| value.name.to_lowercase());
    keys.insert(path.to_lowercase(), KeyData { path: path.to_owned(), values });
    for name in key.enum_keys() {
        let name = name.map_err(|e| failed(path, e))?;
        let child = key.open_subkey(&name).map_err(|e| failed(path, e))?;
        capture_key(&child, &format!("{path}\\{name}"), keys)?;
    }
    Ok(())
}

/// Checks everything before the first change is made.
pub fn validate(keys: &[KeyData], absent: &[AbsentKey]) -> Result<()> {
    for path in keys.iter().map(|key| &key.path).chain(absent.iter().map(|key| &key.path)) {
        split(path)?;
    }
    keys.iter().flat_map(|key| &key.values).try_for_each(|value| raw(value).map(drop))
}

/// Lists what does not exist yet and would be created by writing `keys`.
pub fn absent(keys: &[KeyData]) -> Result<Vec<AbsentKey>> {
    let mut result: BTreeMap<String, AbsentKey> = BTreeMap::new();
    for key in keys {
        let names = key.values.iter().map(|value| value.name.clone());
        if let Some(current) = open(&key.path)? {
            let values: Vec<String> = names.filter(|name| current.get_raw_value(name).is_err()).collect();
            if !values.is_empty() {
                result.insert(key.path.to_lowercase(), AbsentKey { path: key.path.clone(), values, key: false });
            }
            continue;
        }
        result
            .insert(key.path.to_lowercase(), AbsentKey { path: key.path.clone(), values: names.collect(), key: true });
        for parent in missing_parents(&key.path)? {
            let entry = AbsentKey { path: parent.clone(), values: Vec::new(), key: true };
            result.entry(parent.to_lowercase()).or_insert(entry);
        }
    }
    Ok(result.into_values().collect())
}

fn missing_parents(path: &str) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    let mut path = path;
    while let Some((parent, _)) = path.rsplit_once('\\') {
        if split(parent).is_err() || open(parent)?.is_some() {
            break;
        }
        missing.push(parent.to_owned());
        path = parent;
    }
    Ok(missing)
}

/// Writes `keys`, then removes `absent`. Every step registers how to take it back.
pub(crate) fn apply(keys: &[KeyData], absent: &[AbsentKey], rollback: &mut Rollback) -> Result<()> {
    for entry in keys {
        let (hive, path) = split(&entry.path)?;
        let mut created = missing_parents(&entry.path)?;
        if open(&entry.path)?.is_none() {
            created.insert(0, entry.path.clone());
        }
        // Runs last-in first-out, so register parents before their children.
        for path in created.into_iter().rev() {
            rollback.push(move || remove_if_empty(&path).map(drop));
        }
        let (key, _) = hive.key.create_subkey(path).map_err(|e| failed(&entry.path, e))?;
        for value in &entry.values {
            restore_later(&key, &entry.path, &value.name, rollback);
            key.set_raw_value(&value.name, &raw(value)?).map_err(|e| failed(&entry.path, e))?;
        }
    }

    let mut absent: Vec<&AbsentKey> = absent.iter().collect();
    absent.sort_by_key(|key| std::cmp::Reverse(key.path.len()));
    for entry in absent {
        let (hive, path) = split(&entry.path)?;
        let key = match hive.key.open_subkey_with_flags(path, KEY_READ | KEY_WRITE) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(failed(&entry.path, e)),
        };
        for name in entry.values.iter().filter(|name| key.get_raw_value(name).is_ok()) {
            restore_later(&key, &entry.path, name, rollback);
            key.delete_value(name).map_err(|e| failed(&entry.path, e))?;
        }
        drop(key);
        if entry.key && remove_if_empty(&entry.path)? {
            let path = entry.path.clone();
            rollback.push(move || {
                let (hive, key) = split(&path)?;
                hive.key.create_subkey(key).map(drop).map_err(|e| failed(&path, e))
            });
        }
    }
    Ok(())
}

fn restore_later(key: &RegKey, path: &str, name: &str, rollback: &mut Rollback) {
    let previous = key.get_raw_value(name).ok();
    let (path, name) = (path.to_owned(), name.to_owned());
    rollback.push(move || {
        let (hive, sub) = split(&path)?;
        let (key, _) = hive.key.create_subkey(sub).map_err(|e| failed(&path, e))?;
        match &previous {
            Some(value) => key.set_raw_value(&name, value).map_err(|e| failed(&path, e)),
            None if key.get_raw_value(&name).is_ok() => key.delete_value(&name).map_err(|e| failed(&path, e)),
            None => Ok(()),
        }
    });
}

fn remove_if_empty(path: &str) -> Result<bool> {
    let Some(key) = open(path)? else { return Ok(false) };
    let info = key.query_info().map_err(|e| failed(path, e))?;
    if info.sub_keys > 0 || info.values > 0 {
        return Ok(false);
    }
    drop(key);
    let (hive, sub) = split(path)?;
    hive.key.delete_subkey(sub).map_err(|e| failed(path, e))?;
    Ok(true)
}

fn open(path: &str) -> Result<Option<RegKey>> {
    let (hive, key) = split(path)?;
    match hive.key.open_subkey(key) {
        Ok(key) => Ok(Some(key)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failed(path, e)),
    }
}

struct Hive {
    name: &'static str,
    key: RegKey,
}

const HKLM_NAME: &str = "HKEY_LOCAL_MACHINE";
const SOFTWARE: &str = "software\\";

/// Only keys below `Software` are accepted, so a backup can never touch Windows itself.
fn split(path: &str) -> Result<(Hive, String)> {
    let path = path.replace('/', "\\");
    let (hive, key) = path.trim_end_matches('\\').split_once('\\').unwrap_or_default();
    let hive = match hive.to_uppercase().as_str() {
        "HKEY_CURRENT_USER" | "HKCU" => Hive { name: "HKEY_CURRENT_USER", key: HKCU },
        HKLM_NAME | "HKLM" => Hive { name: HKLM_NAME, key: HKLM },
        _ => return Err(Error::Registry(path)),
    };
    if key.len() > SOFTWARE.len() && key.to_lowercase().starts_with(SOFTWARE) {
        Ok((hive, key.to_owned()))
    } else {
        Err(Error::Registry(path))
    }
}

fn failed(path: &str, source: std::io::Error) -> Error {
    Error::Io { path: path.to_owned(), source }
}

fn raw(value: &ValueData) -> Result<RegValue> {
    let vtype = match value.kind {
        0 => REG_NONE,
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        6 => REG_LINK,
        7 => REG_MULTI_SZ,
        8 => REG_RESOURCE_LIST,
        9 => REG_FULL_RESOURCE_DESCRIPTOR,
        10 => REG_RESOURCE_REQUIREMENTS_LIST,
        11 => REG_QWORD,
        kind => return Err(Error::Registry(format!("{} has type {kind}", value.name))),
    };
    let bytes = from_hex(&value.data).ok_or_else(|| Error::Registry(value.name.clone()))?;
    Ok(RegValue { bytes, vtype })
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}
