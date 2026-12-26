//! A small command line for trying out the core without the user interface.

use std::{error::Error, process::ExitCode, time::Instant};

use savedock_core::{
    catalog::Catalog,
    folders::Folders,
    launchers::Launchers,
    scan::{Game, Scanner},
    store::{BackupStore, Kind, Outcome, Retention},
};

const HELP: &str = "\
savedock-cli scan [--json]
savedock-cli backup  <backup folder> [game]
savedock-cli list    <backup folder>
savedock-cli verify  <backup folder>
savedock-cli plan    <backup folder> <game> <version>
savedock-cli restore <backup folder> <game> <version> [--exact]
savedock-cli undo    <backup folder> <game>
savedock-cli import  <backup folder>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    let folders = Folders::current();
    let store = |root: &str| BackupStore::new(root, folders.clone());
    match args {
        ["scan", options @ ..] => scan(&folders, options.contains(&"--json"))?,
        ["backup", root, only @ ..] => {
            let mut failed = 0;
            for game in find(&folders, root, only.first().copied())?.into_iter().filter(Game::has_saves) {
                match store(root).backup(&game, Kind::Manual, Retention::default()) {
                    Ok(Outcome::Created(version)) => println!("{}: {}", game.name, version.id),
                    Ok(Outcome::Unchanged(id)) => println!("{}: unchanged since {id}", game.name),
                    Err(error) => {
                        failed += 1;
                        eprintln!("{}: {error}", game.name);
                    }
                }
            }
            if failed > 0 {
                return Err(format!("{failed} games could not be backed up").into());
            }
        }
        ["list", root] => {
            let (histories, problems) = store(root).histories()?;
            for history in histories {
                println!("{}", history.game);
                for version in history.versions {
                    let (files, size) = (version.files.len(), size(version.size()));
                    println!("  {}  {:?}  {files} files, {size}  {}", version.id, version.kind, version.note);
                }
            }
            problems.iter().for_each(|problem| eprintln!("{problem}"));
        }
        ["verify", root] => {
            let (histories, mut problems) = store(root).histories()?;
            for version in histories.iter().flat_map(|history| &history.versions) {
                problems.extend(store(root).verify(version));
            }
            problems.iter().for_each(|problem| eprintln!("{problem}"));
            if !problems.is_empty() {
                return Err(format!("{} problems found", problems.len()).into());
            }
            println!("All versions are intact.");
        }
        ["plan", root, game, id] => {
            let store = store(root);
            let version = store.version(game, id)?;
            let current = current(&folders, root, game)?;
            let always = store.plan(&version, &current, false)?;
            always.write.iter().for_each(|path| println!("write   {path}"));
            for path in store.plan(&version, &current, true)?.remove {
                let note = if always.remove.contains(&path) { "" } else { " (only with --exact)" };
                println!("remove  {path}{note}");
            }
        }
        ["restore", root, game, id, options @ ..] => {
            let exact = options.contains(&"--exact");
            let done = store(root).restore(&current(&folders, root, game)?, id, exact)?;
            println!("{} files written, {} removed. Undo is available.", done.written, done.removed);
        }
        ["undo", root, game] => {
            let done = store(root).undo(&current(&folders, root, game)?)?;
            println!("{} files written, {} removed.", done.written, done.removed);
        }
        ["import", root] => {
            let report = store(root).import_old()?;
            println!("{} versions imported, {} already known", report.imported, report.known);
            report.problems.iter().for_each(|problem| eprintln!("{problem}"));
        }
        _ => println!("{HELP}"),
    }
    Ok(())
}

fn scan(folders: &Folders, json: bool) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    let catalog = Catalog::bundled()?;
    let loaded = start.elapsed();
    let launchers = Launchers::discover(folders);
    let discovered = start.elapsed();
    let result = Scanner { catalog: &catalog, launchers: &launchers, folders, custom: &[], excluded: &[] }.run();
    let finished = start.elapsed();
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    for game in &result.games {
        let stores: Vec<_> = game.installs.iter().map(|install| format!("{:?}", install.store)).collect();
        let (files, keys) = (game.files.len(), game.registry.len());
        println!("{}  [{}]  {files} files, {keys} keys, {}", game.name, stores.join(", "), size(game.size()));
    }
    println!(
        "\ncatalog {} ms, launchers {} ms, search {} ms, total {} ms",
        loaded.as_millis(),
        (discovered - loaded).as_millis(),
        (finished - discovered).as_millis(),
        finished.as_millis()
    );
    Ok(())
}

fn find(folders: &Folders, root: &str, only: Option<&str>) -> Result<Vec<Game>, Box<dyn Error>> {
    let catalog = Catalog::bundled()?;
    let launchers = Launchers::discover(folders);
    let excluded = [root.to_owned()];
    let scanner = Scanner { catalog: &catalog, launchers: &launchers, folders, custom: &[], excluded: &excluded };
    Ok(match only {
        Some(name) => scanner.run_one(name).into_iter().collect(),
        None => scanner.run().games,
    })
}

/// The game's current state. A game that is gone from this PC simply has no files yet.
fn current(folders: &Folders, root: &str, name: &str) -> Result<Game, Box<dyn Error>> {
    Ok(find(folders, root, Some(name))?.pop().unwrap_or_else(|| Game { name: name.to_owned(), ..Game::default() }))
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}
