use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use chrono::{DateTime, Utc};
use savedock_core::{
    Error,
    catalog::Catalog,
    folders::Folders,
    launchers::{Launchers, Store},
    scan::{Game, Scanner},
    store::{BackupStore, Kind, Outcome, Snapshot},
};
use serde::{Deserialize, Serialize};

use crate::{
    covers::Covers,
    settings::{Settings, read_json, write_json},
};

/// An error the interface can translate.
#[derive(Debug, Serialize)]
pub struct UiError {
    pub code: &'static str,
    pub detail: String,
}

pub type UiResult<T> = Result<T, UiError>;

impl From<Error> for UiError {
    fn from(error: Error) -> Self {
        let code = match &error {
            Error::Io { .. } => "io",
            Error::Busy => "busy",
            Error::NoSaves(_) => "no_saves",
            Error::FileChanging(_) => "file_changing",
            Error::UnknownVersion(_) => "unknown_version",
            Error::NothingToUndo(_) => "nothing_to_undo",
            Error::Damaged(_) => "damaged",
            Error::BadPath(_) => "bad_path",
            Error::Registry(_) => "registry",
            Error::RollbackFailed { .. } => "rollback_failed",
        };
        Self { code, detail: error.to_string() }
    }
}

impl UiError {
    pub fn new(code: &'static str, detail: impl ToString) -> Self {
        Self { code, detail: detail.to_string() }
    }
}

/// The last scan, kept on disk so the next start shows games at once.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub games: Vec<Game>,
    /// For games that the scan does not link to Steam, such as those that exist only as a backup.
    pub steam_ids: BTreeMap<String, Vec<String>>,
    pub steam_roots: Vec<String>,
    pub scanned: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub settings: Settings,
    pub games: Vec<GameView>,
    pub problems: Vec<String>,
    /// Backups of the old app are waiting to be imported.
    pub old_backups: bool,
    pub scanned: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    pub name: String,
    pub status: Status,
    pub stores: Vec<Store>,
    pub files: usize,
    pub registry: usize,
    pub size: u64,
    pub played: Option<DateTime<Utc>>,
    pub hidden: bool,
    pub custom_paths: Vec<String>,
    /// Newest first.
    pub versions: Vec<VersionView>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The game has no saves on this PC.
    NoSaves,
    NotBackedUp,
    Changed,
    Current,
}

#[derive(Debug, Serialize)]
pub struct VersionView {
    pub id: String,
    pub created: DateTime<Utc>,
    pub kind: Kind,
    pub note: String,
    pub locked: bool,
    pub files: usize,
    pub size: u64,
}

impl From<&Snapshot> for VersionView {
    fn from(version: &Snapshot) -> Self {
        Self {
            id: version.id.clone(),
            created: version.created,
            kind: version.kind,
            note: version.note.clone(),
            locked: version.locked,
            files: version.files.len(),
            size: version.size(),
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct BackupReport {
    pub created: usize,
    pub unchanged: usize,
    pub failed: Vec<Failure>,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub game: String,
    pub error: UiError,
}

pub struct App {
    folder: PathBuf,
    folders: Folders,
    settings: Mutex<Settings>,
    library: Mutex<Library>,
    catalog: OnceLock<Catalog>,
    pub covers: Covers,
}

impl App {
    pub fn new(folder: PathBuf, folders: Folders) -> Self {
        Self {
            settings: Mutex::new(Settings::load(&folder)),
            library: Mutex::new(read_json(&folder.join("library.json")).unwrap_or_default()),
            covers: Covers::new(folder.join("Covers")),
            catalog: OnceLock::new(),
            folders,
            folder,
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> UiResult<()> {
        let mut current = lock(&self.settings);
        let mut settings = current.clone();
        change(&mut settings);
        settings.save(&self.folder).map_err(|e| UiError::new("io", e))?;
        *current = settings;
        Ok(())
    }

    pub fn store(&self) -> UiResult<BackupStore> {
        let destination = self.settings().destination.ok_or(UiError::new("no_destination", ""))?;
        Ok(BackupStore::new(destination, self.folders.clone()))
    }

    pub fn library(&self) -> Library {
        lock(&self.library).clone()
    }

    fn catalog(&self) -> UiResult<&Catalog> {
        if let Some(catalog) = self.catalog.get() {
            return Ok(catalog);
        }
        let catalog = Catalog::bundled()?;
        Ok(self.catalog.get_or_init(|| catalog))
    }

    /// Looks for games and saves. With a name, only that game is updated.
    pub fn scan(&self, only: Option<&str>) -> UiResult<Vec<Game>> {
        let settings = self.settings();
        let catalog = self.catalog()?;
        let launchers = Launchers::discover(&self.folders);
        let excluded: Vec<String> = settings.destination.iter().cloned().collect();
        let scanner = Scanner {
            catalog,
            launchers: &launchers,
            folders: &self.folders,
            custom: &settings.custom_games,
            excluded: &excluded,
        };
        if let Some(name) = only {
            let found = scanner.run_one(name);
            let mut library = lock(&self.library);
            library.games.retain(|game| !same(&game.name, name));
            library.games.extend(found.clone());
            return Ok(found.into_iter().collect());
        }

        let games = scanner.run().games;
        let mut unlinked: HashSet<String> =
            games.iter().filter(|game| game.steam_ids.is_empty()).map(|game| game.name.to_lowercase()).collect();
        if let Ok(store) = self.store()
            && let Ok((histories, _)) = store.histories()
        {
            unlinked.extend(histories.into_iter().map(|history| history.game.to_lowercase()));
        }
        let steam_ids = catalog
            .games
            .iter()
            .map(|game| (game.name.to_lowercase(), &game.steam))
            .filter(|(name, _)| unlinked.contains(name))
            .map(|(name, ids)| (name, ids.clone()))
            .collect();
        let library =
            Library { games: games.clone(), steam_ids, steam_roots: launchers.steam_roots, scanned: Some(Utc::now()) };
        // The cache only speeds up the next start.
        let _ = write_json(&self.folder.join("library.json"), &library);
        *lock(&self.library) = library;
        Ok(games)
    }

    pub fn overview(&self) -> UiResult<Overview> {
        let settings = self.settings();
        let library = self.library();
        let mut problems = Vec::new();
        let mut histories = BTreeMap::new();
        let mut old_backups = false;
        let store = self.store().ok();
        if let Some(store) = &store {
            match store.histories() {
                Ok((found, damaged)) => {
                    problems.extend(damaged.iter().map(Error::to_string));
                    histories.extend(found.into_iter().map(|history| (history.game.to_lowercase(), history)));
                }
                Err(error) => problems.push(error.to_string()),
            }
            old_backups = store.has_old_backups()
                && !histories.values().flat_map(|history| &history.versions).any(|v| v.kind == Kind::Imported);
        }

        let mut games = Vec::new();
        for game in &library.games {
            let versions = histories.remove(&game.name.to_lowercase()).map_or(Vec::new(), |history| history.versions);
            games.push(view(game, &versions, &settings, store.as_ref()));
        }
        for history in histories.into_values() {
            let game = Game { name: history.game, ..Game::default() };
            games.push(view(&game, &history.versions, &settings, store.as_ref()));
        }
        games.sort_by_key(|game| game.name.to_lowercase());
        Ok(Overview { settings, games, problems, old_backups, scanned: library.scanned })
    }

    /// Backs up one game, or every game that is not hidden.
    pub fn backup(&self, only: Option<&str>, progress: impl Fn(usize, usize, &str)) -> UiResult<BackupReport> {
        let store = self.store()?;
        let settings = self.settings();
        let mut games = self.scan(only)?;
        if only.is_some() {
            if games.iter().all(|game| !game.has_saves()) {
                return Err(Error::NoSaves(only.unwrap_or_default().to_owned()).into());
            }
        } else {
            games.retain(|game| game.has_saves() && !settings.is_hidden(&game.name));
        }

        let mut report = BackupReport::default();
        for (position, game) in games.iter().enumerate() {
            progress(position, games.len(), &game.name);
            match store.backup(game, Kind::Manual, settings.retention) {
                Ok(Outcome::Created(_)) => report.created += 1,
                Ok(Outcome::Unchanged(_)) => report.unchanged += 1,
                Err(error) => report.failed.push(Failure { game: game.name.clone(), error: error.into() }),
            }
        }
        Ok(report)
    }

    /// The game's state right now, so a restore first saves what is really there.
    pub fn current(&self, name: &str) -> UiResult<Game> {
        let found = self.scan(Some(name))?.pop();
        Ok(found.unwrap_or_else(|| Game { name: name.to_owned(), ..Game::default() }))
    }

    pub fn cover(&self, name: &str) -> Option<Vec<u8>> {
        let settings = self.settings();
        let picked = settings.covers.iter().find(|(game, _)| same(game, name));
        if let Some(image) = picked.and_then(|(_, path)| crate::covers::image(path.as_ref())) {
            return Some(image);
        }
        let library = self.library();
        // The catalog also lists demos, tools and later editions. The main game usually came first.
        let by_age = |ids: &[String]| {
            let mut ids: Vec<u64> = ids.iter().filter_map(|id| id.parse().ok()).collect();
            ids.sort_unstable();
            ids.into_iter().map(|id| id.to_string())
        };
        let mut ids: Vec<String> = Vec::new();
        if let Some(game) = library.games.iter().find(|game| same(&game.name, name)) {
            let installed = game.installs.iter().filter(|install| install.store == Store::Steam);
            ids.extend(installed.filter_map(|install| install.id.clone()));
            ids.extend(by_age(&game.steam_ids));
        }
        ids.extend(library.steam_ids.get(&name.to_lowercase()).into_iter().flat_map(|ids| by_age(ids)));
        self.covers.find(&ids, &library.steam_roots, settings.online_covers)
    }

    pub fn icon(&self, name: &str) -> Option<Vec<u8>> {
        let library = self.library();
        let game = library.games.iter().find(|game| same(&game.name, name))?;
        game.installs.iter().filter_map(|install| install.executable.as_deref()).find_map(crate::icon::extract)
    }
}

pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The guarded values are replaced as a whole, so they stay valid after a panic elsewhere.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn view(game: &Game, versions: &[Snapshot], settings: &Settings, store: Option<&BackupStore>) -> GameView {
    let status = if !game.has_saves() {
        Status::NoSaves
    } else if versions.is_empty() {
        Status::NotBackedUp
    } else if store.is_some_and(|store| versions.iter().rev().any(|version| store.is_current(version, game))) {
        Status::Current
    } else {
        Status::Changed
    };
    let mut stores: Vec<Store> =
        game.installs.iter().map(|install| install.store).filter(|store| *store != Store::Other).collect();
    stores.dedup();
    let custom = settings.custom_games.iter().find(|custom| same(&custom.name, &game.name));
    GameView {
        name: game.name.clone(),
        status,
        stores,
        files: game.files.len(),
        registry: game.registry.len(),
        size: game.size(),
        played: game.files.iter().filter_map(|file| file.modified).max(),
        hidden: settings.is_hidden(&game.name),
        custom_paths: custom.map_or(Vec::new(), |custom| custom.paths.clone()),
        versions: versions.iter().rev().map(VersionView::from).collect(),
    }
}

#[cfg(test)]
mod tests {
    use savedock_core::{files::FoundFile, store::Retention};

    use super::*;

    #[test]
    fn lists_backup_only_and_custom_games_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
        let app = App::new(dir.path().join("data"), Folders::new([("home", Some(path("home")))]));
        app.change_settings(|settings| settings.destination = Some(path("backups"))).unwrap();
        std::fs::write(path("a.sav"), "1").unwrap();
        let files = vec![FoundFile { path: path("a.sav"), size: 1, modified: None }];
        let gone = Game { name: "Gone".into(), files, ..Game::default() };
        app.store().unwrap().backup(&gone, Kind::Manual, Retention::default()).unwrap();
        lock(&app.library).games = vec![Game { name: "Mine".into(), custom: true, ..Game::default() }];

        let games = app.overview().unwrap().games;
        let listed: Vec<_> = games.iter().map(|game| (game.name.as_str(), game.versions.len())).collect();
        assert_eq!(listed, [("Gone", 1), ("Mine", 0)]);
    }
}
