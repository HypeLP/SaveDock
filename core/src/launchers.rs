use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use winreg::{RegKey, enums::*};

use crate::{
    files::{is_within, join, normalize},
    folders::Folders,
    registry::{HKCU, HKLM},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    Steam,
    Epic,
    Gog,
    Ubisoft,
    Ea,
    BattleNet,
    Xbox,
    Other,
}

impl Store {
    /// The name used by the Ludusavi manifest.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Store::Steam => "steam",
            Store::Epic => "epic",
            Store::Gog => "gog",
            Store::Ubisoft => "uplay",
            Store::Ea => "ea",
            Store::BattleNet => "battlenet",
            Store::Xbox => "microsoft",
            Store::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Install {
    pub name: String,
    pub store: Store,
    pub id: Option<String>,
    pub folder: String,
    pub executable: Option<String>,
    /// What `<root>` stands for in save rules of this installation.
    pub root: Option<String>,
    pub save_patterns: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Launchers {
    pub steam_roots: Vec<String>,
    pub installs: Vec<Install>,
}

impl Launchers {
    pub fn discover(folders: &Folders) -> Self {
        let steam_roots = steam_roots();
        let mut installs: Vec<Install> = steam_roots.iter().flat_map(|root| steam(root)).collect();
        if let Some(data) = folders.get("winProgramData") {
            installs.extend(epic(&join(data, "Epic")));
        }
        if let Some(data) = folders.get("winLocalAppData") {
            installs.extend(xbox(data));
        }
        let (games, mut clients) = registry_games();
        installs.extend(games);
        clients.extend(steam_roots.iter().cloned());
        let installs = without_duplicates(without_clients(installs, &clients));
        Self { steam_roots, installs }
    }
}

/// A launcher's own folder is never an installed game, although catalog games may share its name.
/// Only the folder itself counts: games often live below it.
pub fn without_clients(mut installs: Vec<Install>, clients: &[String]) -> Vec<Install> {
    let key = |folder: &str| normalize(folder).to_lowercase();
    let clients: HashSet<String> = clients.iter().map(|folder| key(folder)).collect();
    installs.retain(|install| !clients.contains(&key(&install.folder)));
    installs
}

/// Launchers also register their games as ordinary Windows programs. Keep the better entry.
fn without_duplicates(installs: Vec<Install>) -> Vec<Install> {
    let mut known: HashMap<String, Vec<(Store, String)>> = HashMap::new();
    let (games, other): (Vec<_>, Vec<_>) = installs.into_iter().partition(|install| install.store != Store::Other);
    games
        .into_iter()
        .chain(other)
        .filter(|install| {
            let entries = known.entry(install.folder.to_lowercase()).or_default();
            let duplicate = entries.iter().any(|(store, name)| {
                if install.store == Store::Other {
                    *store != Store::Other || *name == install.name
                } else {
                    *store == install.store
                }
            });
            if !duplicate {
                entries.push((install.store, install.name.clone()));
            }
            !duplicate
        })
        .collect()
}

fn steam_roots() -> Vec<String> {
    let candidates = [
        text(&HKCU, r"Software\Valve\Steam", "SteamPath"),
        text(&HKLM, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        std::env::var("ProgramFiles(x86)").ok().map(|folder| join(&folder, "Steam")),
    ];
    let mut roots: Vec<String> = Vec::new();
    for root in candidates.into_iter().flatten().filter_map(|path| existing_folder(&path)) {
        if !roots.iter().any(|known| known.eq_ignore_ascii_case(&root)) {
            roots.push(root);
        }
    }
    roots
}

/// Reads all libraries of one Steam installation.
pub fn steam(root: &str) -> Vec<Install> {
    let mut libraries = vec![root.to_owned()];
    for (key, value) in read_vdf(&format!(r"{root}\steamapps\libraryfolders.vdf")) {
        if key.eq_ignore_ascii_case("path")
            && let Some(library) = existing_folder(&value)
            && !libraries.iter().any(|known| known.eq_ignore_ascii_case(&library))
        {
            libraries.push(library);
        }
    }

    let mut installs = Vec::new();
    for library in libraries {
        let apps = join(&library, "steamapps");
        for manifest in children(&apps) {
            let file = manifest.rsplit('\\').next().unwrap_or_default().to_lowercase();
            if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
                continue;
            }
            let values = read_vdf(&manifest);
            let value = |name: &str| {
                values.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.clone())
            };
            let (Some(name), Some(id), Some(folder)) = (value("name"), value("appid"), value("installdir")) else {
                continue;
            };
            // 228980 is "Steamworks Common Redistributables".
            if id == "228980" || name.is_empty() || folder.is_empty() {
                continue;
            }
            if let Some(folder) = existing_folder(&format!(r"{apps}\common\{folder}")) {
                installs.push(Install {
                    name,
                    store: Store::Steam,
                    id: Some(id),
                    folder,
                    executable: None,
                    root: Some(root.to_owned()),
                    save_patterns: Vec::new(),
                });
            }
        }
    }
    installs
}

/// Reads the key/value pairs of a Valve text file. Nesting does not matter for our keys.
fn read_vdf(path: &str) -> Vec<(String, String)> {
    let Ok(bytes) = fs::read(path) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    text.lines()
        .filter_map(|line| {
            let (key, rest) = quoted(line.trim())?;
            let (value, _) = quoted(rest.trim_start())?;
            Some((key, value))
        })
        .collect()
}

fn quoted(text: &str) -> Option<(String, &str)> {
    let mut result = String::new();
    let mut chars = text.strip_prefix('"')?.char_indices();
    while let Some((position, c)) = chars.next() {
        match c {
            '"' => return Some((result, &text[position + 2..])),
            '\\' => result.push(chars.next()?.1),
            _ => result.push(c),
        }
    }
    None
}

/// Reads the Epic Games Launcher data below `ProgramData\Epic`.
pub fn epic(data: &str) -> Vec<Install> {
    let mut installs: Vec<Install> = Vec::new();
    let mut ignored: Vec<String> = Vec::new();
    for file in children(&format!(r"{data}\EpicGamesLauncher\Data\Manifests")) {
        if !file.to_lowercase().ends_with(".item") {
            continue;
        }
        let Some(item) = read_json(&file) else { continue };
        let Some(folder) = item["InstallLocation"].as_str().and_then(existing_folder) else { continue };
        let id = item["AppName"].as_str().unwrap_or_default();
        let parent = item["MainGameAppName"].as_str().unwrap_or_default();
        let is_addon = !parent.is_empty() && !parent.eq_ignore_ascii_case(id);
        let is_game = item["AppCategories"].as_array().is_none_or(|categories| {
            categories.is_empty()
                || categories.iter().any(|c| c.as_str().is_some_and(|c| c.eq_ignore_ascii_case("games")))
        });
        if is_addon || !is_game || item["bIsIncompleteInstall"] == Value::Bool(true) {
            ignored.push(folder.to_lowercase());
        } else {
            installs.extend(epic_game(&item, folder));
        }
    }

    let installed = read_json(&format!(r"{data}\UnrealEngineLauncher\LauncherInstalled.dat"));
    for item in installed.iter().filter_map(|file| file["InstallationList"].as_array()).flatten() {
        if let Some(folder) = item["InstallLocation"].as_str().and_then(existing_folder)
            && !ignored.contains(&folder.to_lowercase())
            && !installs.iter().any(|known| known.folder.eq_ignore_ascii_case(&folder))
        {
            installs.extend(epic_game(item, folder));
        }
    }
    installs
}

fn epic_game(item: &Value, folder: String) -> Option<Install> {
    let id = item["AppName"].as_str().filter(|id| !id.trim().is_empty() && !id.starts_with("UE_"))?;
    let name = item["DisplayName"].as_str().filter(|name| !name.trim().is_empty()).or(folder.rsplit('\\').next())?;
    Some(Install {
        name: name.to_owned(),
        store: Store::Epic,
        id: Some(id.to_owned()),
        executable: item["LaunchExecutable"].as_str().and_then(|file| file_inside(&folder, file)),
        root: parent(&folder),
        save_patterns: Vec::new(),
        folder,
    })
}

fn xbox(local_data: &str) -> Vec<Install> {
    let mut installs = Vec::new();
    for letter in 'A'..='Z' {
        let drive = format!("{letter}:\\");
        if !is_fixed_drive(&drive) {
            continue;
        }
        let mut folders = vec![join(&drive, "XboxGames")];
        folders.extend(gaming_root(&drive));
        folders.sort_by_key(|folder| folder.to_lowercase());
        folders.dedup_by_key(|folder| folder.to_lowercase());
        for folder in folders {
            installs.extend(children(&folder).iter().filter_map(|game| xbox_game(game, local_data)));
        }
    }
    installs
}

fn is_fixed_drive(drive: &str) -> bool {
    const FIXED: u32 = 3;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(path: *const u16) -> u32;
    }
    let wide: Vec<u16> = drive.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
    unsafe { GetDriveTypeW(wide.as_ptr()) == FIXED }
}

/// `.GamingRoot` names a drive's custom Xbox folder: "RGBX", a count, then UTF-16 text.
fn gaming_root(drive: &str) -> Vec<String> {
    let Ok(content) = fs::read(join(drive, ".GamingRoot")) else { return Vec::new() };
    if content.len() < 10 || !content.starts_with(b"RGBX") {
        return Vec::new();
    }
    let wide: Vec<u16> = content[8..].as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16_lossy(&wide)
        .split('\0')
        .map(|folder| folder.trim_matches(['\\', '/']))
        .filter(|folder| !folder.is_empty() && !folder.contains(".."))
        .map(|folder| join(drive, folder))
        .collect()
}

pub fn xbox_game(folder: &str, local_data: &str) -> Option<Install> {
    let content = [join(folder, "Content"), folder.to_owned()]
        .into_iter()
        .find(|folder| Path::new(&join(folder, "MicrosoftGame.config")).is_file())?;
    let text = fs::read_to_string(join(&content, "MicrosoftGame.config")).ok()?;
    let document = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let element = |name: &str| document.descendants().find(|node| node.has_tag_name(name));
    let identity = element("Identity")?.attribute("Name").filter(|name| !name.is_empty())?;
    let name = element("ShellVisuals")
        .and_then(|visuals| visuals.attribute("DefaultDisplayName"))
        .filter(|name| !name.is_empty() && !name.to_lowercase().starts_with("ms-resource:"))
        .or(folder.rsplit('\\').next())?;
    let executable = document
        .descendants()
        .filter(|node| node.has_tag_name("Executable"))
        .find_map(|node| file_inside(&content, node.attribute("Name")?));
    // The whole folder belongs together; single files in it are useless.
    let save_patterns = vec![format!(r"{local_data}\Packages\{identity}_*\SystemAppData\wgs")];
    Some(Install {
        name: name.to_owned(),
        store: Store::Xbox,
        id: Some(identity.to_owned()),
        executable,
        root: parent(&content),
        save_patterns,
        folder: content,
    })
}

/// Uninstall entries of the launchers themselves.
const LAUNCHER_PROGRAMS: [&str; 12] = [
    "steam",
    "battle.net",
    "battle.net app",
    "blizzard app",
    "ea app",
    "ea desktop",
    "origin",
    "ubisoft connect",
    "uplay",
    "gog galaxy",
    "epic games launcher",
    "epic online services",
];

/// Installed programs and launcher games, and apart from them the folders of the launchers.
fn registry_games() -> (Vec<Install>, Vec<String>) {
    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let ubisoft = [r"SOFTWARE\WOW6432Node\Ubisoft\Launcher", r"SOFTWARE\Ubisoft\Launcher"]
        .iter()
        .find_map(|key| existing_folder(&text(&HKLM, key, "InstallDir")?));
    let mut installs = Vec::new();
    let mut clients: Vec<String> = ubisoft.iter().cloned().collect();
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        for (hive, path, store) in [
            (&HKLM, r"SOFTWARE\GOG.com\Games", Store::Gog),
            (&HKLM, r"SOFTWARE\Ubisoft\Launcher\Installs", Store::Ubisoft),
            (&HKLM, r"SOFTWARE\EA Games", Store::Ea),
            (&HKLM, r"SOFTWARE\Electronic Arts\EA Games", Store::Ea),
            (&HKLM, UNINSTALL, Store::Other),
            (&HKCU, UNINSTALL, Store::Other),
        ] {
            let Ok(parent) = hive.open_subkey_with_flags(path, KEY_READ | view) else { continue };
            for name in parent.enum_keys().flatten() {
                if let Ok(key) = parent.open_subkey_with_flags(&name, KEY_READ | view) {
                    let Some(install) = registry_game(&key, &name, store, ubisoft.as_deref()) else { continue };
                    if store == Store::Other && LAUNCHER_PROGRAMS.contains(&install.name.to_lowercase().as_str()) {
                        clients.push(install.folder);
                    } else {
                        installs.push(install);
                    }
                }
            }
        }
    }
    (installs, clients)
}

fn registry_game(key: &RegKey, key_name: &str, source: Store, ubisoft: Option<&str>) -> Option<Install> {
    let value = |names: &[&str]| {
        names.iter().find_map(|name| key.get_value::<String, _>(name).ok().filter(|text| !text.trim().is_empty()))
    };
    let icon = value(&["DisplayIcon"]).and_then(|icon| icon_file(&icon));
    let folder = value(match source {
        Store::Gog => &["path", "InstallLocation"],
        Store::Ubisoft => &["InstallDir", "InstallLocation"],
        Store::Ea => &["Install Dir", "InstallDir", "InstallLocation"],
        _ => &["InstallLocation"],
    })
    .and_then(|folder| existing_folder(&folder))
    .or_else(|| icon.as_deref().filter(|_| source == Store::Other).and_then(parent))?;
    let name = value(&["DisplayName", "gameName"])
        .or_else(|| folder.rsplit('\\').next().filter(|_| source != Store::Other).map(str::to_owned))?;

    let publisher = value(&["Publisher"]).unwrap_or_default().to_lowercase();
    let uninstall = value(&["UninstallString"]).unwrap_or_default().to_lowercase();
    let store = match source {
        Store::Other if uninstall.contains("battle.net") && uninstall.contains("--uid") => Store::BattleNet,
        Store::Other if publisher.contains("blizzard entertainment") => Store::BattleNet,
        Store::Other if publisher == "electronic arts" || uninstall.contains("eainstaller") => Store::Ea,
        Store::Other if uninstall.contains("uplay://") => Store::Ubisoft,
        known => known,
    };
    let id = match store {
        Store::Gog => value(&["gameID"]).or_else(|| Some(key_name.to_owned())),
        Store::Ubisoft if source == Store::Ubisoft => Some(key_name.to_owned()),
        _ => None,
    };
    let ubisoft = ubisoft.filter(|_| store == Store::Ubisoft);
    let save_patterns = match (ubisoft, &id) {
        (Some(root), Some(id)) if id.bytes().all(|b| b.is_ascii_digit()) => {
            vec![format!(r"{root}\savegames\*\{id}")]
        }
        _ => Vec::new(),
    };
    Some(Install {
        name,
        store,
        id,
        executable: value(&["exe", "LaunchExecutable"]).and_then(|exe| file_inside(&folder, &exe)).or(icon),
        root: ubisoft.map(str::to_owned).or_else(|| parent(&folder)),
        save_patterns,
        folder,
    })
}

fn text(hive: &RegKey, path: &str, name: &str) -> Option<String> {
    hive.open_subkey(path).ok()?.get_value(name).ok()
}

/// `DisplayIcon` may be quoted and end in an icon number: `"C:\Game\game.exe",0`.
fn icon_file(value: &str) -> Option<String> {
    let path = match value.rsplit_once(',') {
        Some((path, number)) if number.trim().parse::<i32>().is_ok() => path,
        _ => value,
    };
    let path = normalize(path.trim().trim_matches('"'));
    let known = path.to_lowercase();
    ((known.ends_with(".exe") || known.ends_with(".ico")) && Path::new(&path).is_file()).then_some(path)
}

fn existing_folder(path: &str) -> Option<String> {
    let path = normalize(path.trim().trim_matches('"'));
    let path_ref = Path::new(&path);
    (path_ref.is_absolute() && path_ref.is_dir()).then_some(path)
}

fn file_inside(folder: &str, file: &str) -> Option<String> {
    let file = file.trim().trim_matches('"').replace('/', "\\");
    if file.is_empty() || file.split('\\').any(|part| part == "..") {
        return None;
    }
    let path = if Path::new(&file).is_absolute() { file } else { join(folder, file.trim_start_matches('\\')) };
    (is_within(&path, folder) && Path::new(&path).is_file()).then_some(path)
}

fn parent(path: &str) -> Option<String> {
    path.rsplit_once('\\').map(|(parent, _)| normalize(&format!("{parent}\\")))
}

fn children(folder: &str) -> Vec<String> {
    let mut paths: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| join(folder, &name))
        .collect();
    paths.sort();
    paths
}

fn read_json(path: &str) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}
