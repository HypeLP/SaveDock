use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use savedock_core::{
    Error,
    files::FoundFile,
    folders::Folders,
    scan::Game,
    store::{BackupStore, Kind, Outcome, Retention},
};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS},
};

const HKCU: RegKey = RegKey::predef(HKEY_CURRENT_USER);

struct Setup {
    dir: TempDir,
    store: BackupStore,
}

impl Setup {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let folders = Folders::new([("home", Some(home.to_str().unwrap().to_owned()))]);
        let store = BackupStore::new(dir.path().join("backups"), folders);
        Self { dir, store }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join("home").join(name)
    }

    fn put(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }

    fn game(&self, names: &[&str]) -> Game {
        let files = names
            .iter()
            .map(|name| self.path(name))
            .filter(|path| path.exists())
            .map(|path| FoundFile { path: path.to_str().unwrap().to_owned(), size: 0, modified: None })
            .collect();
        Game {
            name: "Game: X".into(),
            files,
            registry: Vec::new(),
            installs: Vec::new(),
            steam_ids: Vec::new(),
            custom: false,
        }
    }

    fn backup(&self, game: &Game) -> String {
        match self.store.backup(game, Kind::Manual, Retention::default()).unwrap() {
            Outcome::Created(version) => version.id,
            Outcome::Unchanged(id) => panic!("unchanged since {id}"),
        }
    }

    fn leftovers(&self) -> Vec<PathBuf> {
        fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "tmp") {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(self.dir.path(), &mut found);
        found
    }
}

#[test]
fn backs_up_restores_and_undoes() {
    let s = Setup::new();
    s.put("a.sav", "one");
    s.put("sub/b.sav", "same");
    let first = s.backup(&s.game(&["a.sav", "sub/b.sav"]));
    let old_time = fs::metadata(s.path("a.sav")).unwrap().modified().unwrap();
    assert!(matches!(
        s.store.backup(&s.game(&["a.sav", "sub/b.sav"]), Kind::Manual, Retention::default()).unwrap(),
        Outcome::Unchanged(id) if id == first
    ));

    s.put("a.sav", "two");
    fs::remove_file(s.path("sub/b.sav")).unwrap();
    s.put("new.sav", "new");
    let all = ["a.sav", "sub/b.sav", "new.sav"];
    s.backup(&s.game(&all));

    let done = s.store.restore(&s.game(&all), &first, true).unwrap();
    assert_eq!((done.written, done.removed), (2, 1));
    assert_eq!(s.read("a.sav").as_deref(), Some("one"));
    assert_eq!(s.read("sub/b.sav").as_deref(), Some("same"));
    assert_eq!(s.read("new.sav"), None);
    assert_eq!(fs::metadata(s.path("a.sav")).unwrap().modified().unwrap(), old_time);

    s.store.undo(&s.game(&all)).unwrap();
    assert_eq!(s.read("a.sav").as_deref(), Some("two"));
    assert_eq!(s.read("sub/b.sav"), None, "undo removes files the restore created");
    assert_eq!(s.read("new.sav").as_deref(), Some("new"));

    s.store.undo(&s.game(&all)).unwrap();
    assert_eq!(s.read("a.sav").as_deref(), Some("one"), "a second undo redoes the restore");
    assert_eq!(s.read("new.sav"), None);
    assert!(s.leftovers().is_empty(), "{:?}", s.leftovers());
}

#[test]
fn restoring_keeps_extra_files_unless_exact() {
    let s = Setup::new();
    s.put("a.sav", "one");
    let id = s.backup(&s.game(&["a.sav"]));
    s.put("extra.sav", "x");
    s.store.restore(&s.game(&["a.sav", "extra.sav"]), &id, false).unwrap();
    assert!(s.read("extra.sav").is_some());
}

#[test]
fn failed_restore_changes_nothing() {
    let s = Setup::new();
    s.put("a.sav", "a1");
    s.put("b.sav", "b1");
    let id = s.backup(&s.game(&["a.sav", "b.sav"]));
    s.put("a.sav", "a2");
    s.put("b.sav", "b2");

    // The game has b.sav open: readable, but it cannot be replaced.
    const SHARE_READ: u32 = 1;
    let open = OpenOptions::new().read(true).share_mode(SHARE_READ).open(s.path("b.sav")).unwrap();
    let error = s.store.restore(&s.game(&["a.sav", "b.sav"]), &id, false).unwrap_err();
    assert!(matches!(error, Error::Io { .. }), "{error}");
    drop(open);
    assert_eq!(s.read("a.sav").as_deref(), Some("a2"));
    assert_eq!(s.read("b.sav").as_deref(), Some("b2"));
    assert!(s.leftovers().is_empty(), "{:?}", s.leftovers());
}

#[test]
fn damaged_content_is_never_restored() {
    let s = Setup::new();
    s.put("a.sav", "good");
    let id = s.backup(&s.game(&["a.sav"]));
    let version = s.store.version("Game: X", &id).unwrap();
    assert!(s.store.verify(&version).is_empty());

    let hash = &version.files[0].blob.hash;
    let game = fs::read_dir(s.dir.path().join("backups/Library")).unwrap().next().unwrap().unwrap().path();
    fs::write(game.join("content").join(&hash[..2]).join(hash), zstd::encode_all(&b"evil"[..], 1).unwrap()).unwrap();
    assert_eq!(s.store.verify(&version).len(), 1);
    s.put("a.sav", "current");
    assert!(matches!(s.store.restore(&s.game(&["a.sav"]), &id, false), Err(Error::Damaged(_))));
    assert_eq!(s.read("a.sav").as_deref(), Some("current"));
}

#[test]
fn unreadable_save_fails_the_whole_backup() {
    let s = Setup::new();
    s.put("a.sav", "a");
    s.put("b.sav", "b");
    let _open = OpenOptions::new().read(true).share_mode(0).open(s.path("b.sav")).unwrap();
    assert!(s.store.backup(&s.game(&["a.sav", "b.sav"]), Kind::Manual, Retention::default()).is_err());
    assert!(s.store.versions("Game: X").unwrap().is_empty());
}

#[test]
fn pruning_keeps_shared_content_and_locked_versions() {
    let s = Setup::new();
    let retention = Retention { last: 2, daily: 0, weekly: 0 };
    s.put("shared.sav", "shared");
    s.put("a.sav", "0");
    let first = s.backup(&s.game(&["a.sav", "shared.sav"]));
    s.store.annotate("game: x", &first, Some("before the boss".into()), Some(true)).unwrap();
    for i in 1..5 {
        s.put("a.sav", &i.to_string());
        s.store.backup(&s.game(&["a.sav", "shared.sav"]), Kind::Manual, retention).unwrap();
    }
    let versions = s.store.versions("Game: X").unwrap();
    assert_eq!(versions.len(), 3);
    assert_eq!((versions[0].id.as_str(), versions[0].note.as_str()), (first.as_str(), "before the boss"));
    assert!(versions.iter().all(|version| s.store.verify(version).is_empty()));

    let game = fs::read_dir(s.dir.path().join("backups/Library")).unwrap().next().unwrap().unwrap().path();
    let content = fs::read_dir(game.join("content")).unwrap().flatten();
    let stored: usize = content.map(|group| fs::read_dir(group.path()).unwrap().count()).sum();
    assert_eq!(stored, 4, "three versions of a.sav and one shared file");
}

#[test]
fn leftover_temporary_files_do_not_block_removal() {
    let s = Setup::new();
    s.put("a.sav", "1");
    let id = s.backup(&s.game(&["a.sav"]));
    let game = fs::read_dir(s.dir.path().join("backups/Library")).unwrap().next().unwrap().unwrap().path();
    fs::write(game.join("content/.savedock-1-2-3.tmp"), "half").unwrap();
    s.store.delete("Game: X", &id).unwrap();
    assert!(s.store.versions("Game: X").unwrap().is_empty());
}

#[test]
fn only_one_writer_at_a_time() {
    let s = Setup::new();
    s.put("a.sav", "a");
    fs::create_dir_all(s.dir.path().join("backups")).unwrap();
    let lock = s.dir.path().join("backups/.savedock.lock");
    let _old_app = OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(lock).unwrap();
    assert!(matches!(s.store.backup(&s.game(&["a.sav"]), Kind::Manual, Retention::default()), Err(Error::Busy)));
}

#[test]
fn registry_saves_round_trip() {
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = HKCU.delete_subkey_all(&self.0);
        }
    }
    let base = format!(r"Software\SaveDockTest-{}", std::process::id());
    let _cleanup = Cleanup(base.clone());
    let (key, _) = HKCU.create_subkey(format!(r"{base}\Game\Slot")).unwrap();
    key.set_value("level", &5u32).unwrap();
    key.set_value("name", &"Jörg").unwrap();

    let s = Setup::new();
    let mut game = s.game(&[]);
    game.registry = vec![format!(r"HKEY_CURRENT_USER\{base}\Game")];
    let id = s.backup(&game);

    key.set_value("level", &9u32).unwrap();
    key.delete_value("name").unwrap();
    s.store.restore(&game, &id, false).unwrap();
    assert_eq!(key.get_value::<u32, _>("level").unwrap(), 5);
    assert_eq!(key.get_value::<String, _>("name").unwrap(), "Jörg");
    s.store.undo(&game).unwrap();
    assert_eq!(key.get_value::<u32, _>("level").unwrap(), 9);
    assert!(key.get_value::<String, _>("name").is_err());

    // Restoring into nothing creates the keys, undoing removes them again.
    drop(key);
    HKCU.delete_subkey_all(format!(r"{base}\Game")).unwrap();
    s.store.restore(&game, &id, false).unwrap();
    assert!(HKCU.open_subkey_with_flags(format!(r"{base}\Game\Slot"), KEY_ALL_ACCESS).is_ok());
    s.store.undo(&game).unwrap();
    assert!(HKCU.open_subkey(format!(r"{base}\Game")).is_err());
}

fn write_zip(path: PathBuf, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn imports_ludusavi_style_backups_once() {
    let s = Setup::new();
    let folder = s.dir.path().join("backups/Old Game");
    fs::create_dir_all(&folder).unwrap();
    let home = s.path("").to_str().unwrap().replace('\\', "/");
    let (drive, rest) = home.trim_end_matches('/').split_once(":/").unwrap();
    write_zip(
        folder.join("full.zip"),
        &[(&format!("drive-{drive}/{rest}/a.sav"), b"one"), (&format!("drive-{drive}/{rest}/gone.sav"), b"x")],
    );
    write_zip(folder.join("diff.zip"), &[(&format!("drive-{drive}/{rest}/a.sav"), b"two")]);
    let yaml = format!(
        "name: Old Game\ndrives:\n  drive-{drive}: \"{drive}:\"\nbackups:\n  - name: full.zip\n    when: \"2024-01-02T03:04:05Z\"\n    files:\n      \"{drive}:/{rest}/a.sav\": {{hash: fe05bcdcdc4928012781a5f1a2a77cbb5398e106, size: 3}}\n      \"{drive}:/{rest}/gone.sav\": {{hash: 11f6ad8ec52a2984abaafd7c3b516503785c2072, size: 1}}\n    children:\n      - name: diff.zip\n        when: \"2024-01-03T03:04:05Z\"\n        files:\n          \"{drive}:/{rest}/a.sav\": {{hash: ad782ecdac770fc6eb9a62e44f90873fb97fb26b, size: 3}}\n          \"{drive}:/{rest}/gone.sav\": ~\n"
    );
    fs::write(folder.join("mapping.yaml"), yaml).unwrap();

    let report = s.store.import_old().unwrap();
    assert_eq!((report.imported, report.problems.as_slice()), (2, &[][..]));
    assert_eq!(s.store.import_old().unwrap().known, 2);

    let versions = s.store.versions("Old Game").unwrap();
    assert_eq!(versions.iter().map(|version| version.files.len()).collect::<Vec<_>>(), [2, 1]);
    let mut game = s.game(&[]);
    game.name = "Old Game".into();
    s.store.restore(&game, &versions[1].id, false).unwrap();
    assert_eq!(s.read("a.sav").as_deref(), Some("two"));
}

#[test]
fn import_reports_damaged_archives() {
    let s = Setup::new();
    let folder = s.dir.path().join("backups/SaveDock/Game-1");
    fs::create_dir_all(&folder).unwrap();
    let hash = |bytes: &[u8]| Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let snapshot = |name: &str, content: &[u8]| {
        serde_json::json!({"name": name, "when": "2025-01-01T00:00:00.1234567+00:00", "base": null,
            "registryHash": null, "hidden": false, "files": [{"path": r"C:\x\a.sav", "hash": hash(content), "size": 4,
            "when": "2025-01-01T00:00:00Z", "anchor": "home", "relative": "a.sav"}]})
    };
    write_zip(folder.join("good.zip"), &[(&format!("files/{}.bin", hash(b"good")), b"good")]);
    write_zip(folder.join("bad.zip"), &[(&format!("files/{}.bin", hash(b"fine")), b"evil")]);
    let index = serde_json::json!({"game": "Game: X", "snapshots":
        [snapshot("good.zip", b"good"), snapshot("bad.zip", b"fine"), snapshot("lost.zip", b"lost")]});
    fs::write(folder.join("index.json"), index.to_string()).unwrap();

    let report = s.store.import_old().unwrap();
    assert_eq!((report.imported, report.problems.len()), (1, 2), "{:?}", report.problems);
    let id = &s.store.versions("Game: X").unwrap()[0].id;
    s.store.restore(&s.game(&[]), id, false).unwrap();
    assert_eq!(s.read("a.sav").as_deref(), Some("good"));
}
