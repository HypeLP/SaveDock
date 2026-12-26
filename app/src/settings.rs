use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

use savedock_core::{scan::CustomGame, store::Retention};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

const FILE: &str = "settings-v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The backup folder itself.
    pub destination: Option<String>,
    /// `de` or `en`. Without a choice the interface follows Windows.
    pub language: Option<String>,
    pub retention: Retention,
    pub online_covers: bool,
    pub custom_games: Vec<CustomGame>,
    pub hidden: BTreeSet<String>,
    /// Images the user picked, by game name.
    pub covers: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            destination: None,
            language: None,
            retention: Retention::default(),
            online_covers: true,
            custom_games: Vec::new(),
            hidden: BTreeSet::new(),
            covers: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Loads the settings, or takes over those of the old app on the first start.
    pub fn load(folder: &Path) -> Self {
        let path = folder.join(FILE);
        if path.exists() {
            return read_json(&path).unwrap_or_else(|| {
                // Keep an unreadable file for inspection instead of overwriting it.
                let _ = fs::rename(&path, folder.join("settings-v2.damaged.json"));
                Self::default()
            });
        }
        read_json::<OldSettings>(&folder.join("settings.json")).map_or_else(Self::default, Self::from)
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write_json(&folder.join(FILE), self)
    }

    pub fn is_hidden(&self, game: &str) -> bool {
        self.hidden.iter().any(|name| name.to_lowercase() == game.to_lowercase())
    }
}

/// Backups go to their own subfolder, unless the user picked that folder itself.
pub fn backup_folder(picked: &str) -> String {
    const NAME: &str = "SaveDock Backups";
    let picked = savedock_core::files::normalize(picked);
    if picked.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(NAME)) {
        picked
    } else {
        savedock_core::files::join(&picked, NAME)
    }
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&temporary, path)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OldSettings {
    destination: Option<String>,
    custom_games: Option<Vec<OldGame>>,
    hidden_games: Option<Vec<String>>,
    #[serde(default)]
    language: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OldGame {
    name: String,
    paths: Vec<String>,
}

impl From<OldSettings> for Settings {
    fn from(old: OldSettings) -> Self {
        let custom = old.custom_games.unwrap_or_default();
        Self {
            destination: old.destination.map(|folder| backup_folder(&folder)),
            language: Some(if old.language == 1 { "de" } else { "en" }.into()),
            custom_games: custom.into_iter().map(|game| CustomGame { name: game.name, paths: game.paths }).collect(),
            hidden: old.hidden_games.unwrap_or_default().into_iter().collect(),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_over_old_settings_once() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("settings.json"),
            r#"{"Destination":"D:\\","CustomGames":[{"Name":"My Game","Paths":["C:\\x"],"IconPath":null}],
                "Backup":{"Mode":0,"KeepVersions":10},"Language":1,"HiddenGames":["Other"]}"#,
        )
        .unwrap();
        let mut settings = Settings::load(folder.path());
        assert_eq!(settings.destination.as_deref(), Some(r"D:\SaveDock Backups"));
        assert_eq!(settings.language.as_deref(), Some("de"));
        assert_eq!(settings.custom_games[0].name, "My Game");
        assert!(settings.is_hidden("OTHER"));

        settings.hidden.clear();
        settings.save(folder.path()).unwrap();
        assert!(!Settings::load(folder.path()).is_hidden("Other"));
    }

    #[test]
    fn does_not_nest_the_backup_folder() {
        assert_eq!(backup_folder("E:/Saves"), r"E:\Saves\SaveDock Backups");
        assert_eq!(backup_folder(r"E:\savedock backups\"), r"E:\savedock backups");
    }

    #[test]
    fn keeps_damaged_settings() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{oops").unwrap();
        assert!(Settings::load(folder.path()).destination.is_none());
        assert!(folder.path().join("settings-v2.damaged.json").exists());
    }
}
