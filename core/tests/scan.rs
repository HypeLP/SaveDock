use std::{fs, path::Path};

use savedock_core::{
    catalog::Catalog,
    folders::Folders,
    launchers::{self, Install, Launchers, Store},
    scan::{CustomGame, Game, Scanner},
};
use tempfile::TempDir;

/// The scanner compares real folder names, but `TEMP` may be a short 8.3 path such as `RUNNER~1`.
fn temp_dir() -> TempDir {
    let folder = text(&fs::canonicalize(std::env::temp_dir()).unwrap());
    TempDir::new_in(folder.trim_start_matches(r"\\?\")).unwrap()
}

fn put(root: &TempDir, path: &str, content: &str) -> String {
    let path = root.path().join(path.replace('/', "\\"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    text(&path)
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn folders(root: &TempDir) -> Folders {
    let path = |name: &str| Some(text(&root.path().join(name)));
    Folders::new([("home", path("user")), ("winDocuments", path(r"user\Documents")), ("winAppData", path("roaming"))])
}

fn names(game: &Game) -> Vec<&str> {
    let mut names: Vec<_> = game.files.iter().map(|file| file.path.rsplit('\\').next().unwrap()).collect();
    names.sort();
    names
}

fn install(name: &str, store: Store, id: &str, folder: String) -> Install {
    Install {
        name: name.into(),
        store,
        id: Some(id.into()),
        folder,
        executable: None,
        root: None,
        save_patterns: Vec::new(),
    }
}

#[test]
fn resolves_catalog_rules() {
    let root = temp_dir();
    put(&root, "user/Documents/Alpha/slot1/a.sav", "1");
    put(&root, "user/Documents/Alpha/slot1/a.log", "1");
    put(&root, "user/Documents/Alpha/backup/deep/b.sav", "1");
    put(&root, "roaming/Beta/12345/save.dat", "1");
    let excluded = put(&root, "roaming/Beta/999/save.dat", "1");
    put(&root, "games/Gamma [GOTY]/save/g.dat", "1");
    put(&root, "steam/userdata/77/42/remote/s.dat", "1");

    let catalog = Catalog::from_json(
        br#"[
        {"name":"Alpha","names":["Alpha"],"files":[{"path":"<winDocuments>/Alpha/**/*.SAV"}]},
        {"name":"Beta","names":["Beta"],"files":[{"path":"<winAppData>/beta/<storeUserId>"}]},
        {"name":"Gamma","names":["Gamma"],"steam":["42"],"files":[
            {"path":"<base>/save","stores":["steam"]},{"path":"<root>/userdata/<storeUserId>/<storeGameId>/remote"}]},
        {"name":"Greedy","names":["Greedy"],"files":[{"path":"<winDocuments>"},{"path":"<winDocuments>/../x"}]},
        {"name":"Missing","names":["Missing"],"files":[{"path":"<winDocuments>/Missing"},{"path":"<unknown>/x"}]}]"#,
    )
    .unwrap();
    let launchers = Launchers {
        steam_roots: vec![text(&root.path().join("steam"))],
        installs: vec![
            install("Gamma", Store::Steam, "42", text(&root.path().join("games\\Gamma [GOTY]"))),
            install("Unknown Game", Store::Epic, "x", text(&root.path().join("games"))),
            install("Some Tool", Store::Other, "x", text(&root.path().join("tools"))),
        ],
    };
    let custom =
        [CustomGame { name: "ALPHA".into(), paths: vec![text(&root.path().join("user\\Documents\\Alpha\\slot1"))] }];
    let folders = folders(&root);
    let excluded = [text(Path::new(&excluded).parent().unwrap())];
    let scanner =
        Scanner { catalog: &catalog, launchers: &launchers, folders: &folders, custom: &custom, excluded: &excluded };

    let games = scanner.run().games;
    let found: Vec<_> = games.iter().map(|game| (game.name.as_str(), names(game))).collect();
    assert_eq!(
        found,
        [
            ("Alpha", vec!["a.log", "a.sav", "b.sav"]),
            ("Beta", vec!["save.dat"]),
            ("Gamma", vec!["g.dat", "s.dat"]),
            ("Unknown Game", vec![]),
        ]
    );
    assert_eq!(names(&scanner.run_one("gamma").unwrap()), ["g.dat", "s.dat"]);
    assert!(scanner.run_one("Missing").is_none());
}

#[test]
fn same_name_with_another_steam_id_does_not_match() {
    let root = temp_dir();
    put(&root, "games/Doom/save.dat", "1");
    let catalog =
        Catalog::from_json(br#"[{"name":"Doom","names":["Doom"],"steam":["1"],"files":[{"path":"<base>/*.dat"}]}]"#)
            .unwrap();
    let launchers = Launchers {
        steam_roots: Vec::new(),
        installs: vec![install("Doom", Store::Steam, "2", text(&root.path().join("games\\Doom")))],
    };
    let folders = folders(&root);
    let games =
        Scanner { catalog: &catalog, launchers: &launchers, folders: &folders, custom: &[], excluded: &[] }.run().games;
    assert_eq!(games.len(), 1);
    assert!(games[0].files.is_empty());
}

/// Scans with one catalog game and returns the listed names, checking `run_one` against them.
fn listed(root: &TempDir, catalog: &str, installs: Vec<Install>) -> Vec<String> {
    let catalog = Catalog::from_json(catalog.as_bytes()).unwrap();
    let launchers = Launchers { steam_roots: Vec::new(), installs };
    let folders = folders(root);
    let scanner = Scanner { catalog: &catalog, launchers: &launchers, folders: &folders, custom: &[], excluded: &[] };
    let games: Vec<String> = scanner.run().games.into_iter().map(|game| game.name).collect();
    for game in &catalog.games {
        assert_eq!(scanner.run_one(&game.name).is_some(), games.contains(&game.name), "{}", game.name);
    }
    games
}

#[test]
fn launcher_folders_are_no_installations() {
    let root = temp_dir();
    let steam = text(Path::new(&put(&root, "steam/steam.exe", "")).parent().unwrap());
    let game = text(Path::new(&put(&root, "steam/steamapps/common/Game/game.exe", "")).parent().unwrap());
    let installs = vec![install("Steam", Store::Other, "x", steam.clone()), install("Game", Store::Steam, "5", game)];
    // Windows writes the same folder in different ways.
    let installs = launchers::without_clients(installs, &[format!(r"{}\", steam.to_uppercase().replace('\\', "/"))]);
    let catalog = r#"[{"name":"Where's My Helmet?","names":["Steam","Where's My Helmet?"],"files":[]}]"#;
    assert_eq!(listed(&root, catalog, installs), ["Game"]);
}

#[test]
fn programs_without_saves_are_not_games() {
    let root = temp_dir();
    let program = text(Path::new(&put(&root, "programs/Obsidian/Obsidian.exe", "")).parent().unwrap());
    let catalog = r#"[{"name":"Obsidian","names":["Obsidian"],"files":[{"path":"<base>/Saved Games"}]}]"#;
    let installs = vec![install("Obsidian", Store::Other, "x", program)];
    assert!(listed(&root, catalog, installs.clone()).is_empty());

    put(&root, "programs/Obsidian/Saved Games/slot.sav", "1");
    assert_eq!(listed(&root, catalog, installs), ["Obsidian"]);
}

#[test]
fn reads_steam_libraries() {
    let root = temp_dir();
    let library = root.path().join("second");
    let escaped = text(&library).replace('\\', r"\\");
    put(
        &root,
        "steam/steamapps/libraryfolders.vdf",
        &format!("\"libraryfolders\"\n{{\n\t\"path\"\t\t\"{escaped}\"\n}}"),
    );
    put(&root, "second/steamapps/common/Game/game.exe", "");
    let manifest = |id, name| {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\"{id}\"\n\t\"name\"\t\"{name}\"\n\t\"installdir\"\t\"Game\"\n}}")
    };
    put(&root, "second/steamapps/appmanifest_5.acf", &manifest("5", r#"The \"Game\""#));
    put(&root, "second/steamapps/appmanifest_228980.acf", &manifest("228980", "Redist"));
    let found = launchers::steam(&text(&root.path().join("steam")));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), found[0].id.as_deref()), ("The \"Game\"", Some("5")));
}

#[test]
fn reads_epic_manifests_without_addons() {
    let root = temp_dir();
    let game = text(Path::new(&put(&root, "games/Epic/game.exe", "")).parent().unwrap());
    let addon = text(Path::new(&put(&root, "games/Addon/x", "")).parent().unwrap());
    let item = |id: &str, folder: &str, parent: &str| {
        serde_json::json!({"AppName": id, "DisplayName": "Epic Game", "InstallLocation": folder,
            "MainGameAppName": parent, "LaunchExecutable": "game.exe", "AppCategories": ["public", "games"]})
        .to_string()
    };
    put(&root, "Epic/EpicGamesLauncher/Data/Manifests/a.item", &item("a", &game, "a"));
    put(&root, "Epic/EpicGamesLauncher/Data/Manifests/b.item", &item("b", &addon, "a"));
    let found = launchers::epic(&text(&root.path().join("Epic")));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].executable.as_deref(), Some(format!(r"{game}\game.exe").as_str()));
}

#[test]
fn reads_xbox_config() {
    let root = temp_dir();
    put(
        &root,
        "XboxGames/Cool Game/Content/MicrosoftGame.config",
        r#"<?xml version="1.0"?><Game><Identity Name="Studio.Cool"/><ShellVisuals DefaultDisplayName="ms-resource:x"/></Game>"#,
    );
    let found = launchers::xbox_game(&text(&root.path().join("XboxGames\\Cool Game")), r"C:\Local").unwrap();
    assert_eq!(found.name, "Cool Game");
    assert_eq!(found.save_patterns, [r"C:\Local\Packages\Studio.Cool_*\SystemAppData\wgs"]);
}

#[test]
fn bundled_catalog_loads() {
    assert!(Catalog::bundled().unwrap().games.len() > 50_000);
}
