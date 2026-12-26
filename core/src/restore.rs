use std::{
    collections::HashSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    Error, Result,
    error::At,
    files, registry,
    scan::Game,
    store::{BackupStore, Kind, Location, Retention, Snapshot, StoredFile, Temporary},
};

/// Steps that take back a partly finished change, newest first.
#[derive(Default)]
pub(crate) struct Rollback(Vec<Box<dyn FnOnce() -> Result<()>>>);

impl Rollback {
    pub fn push(&mut self, step: impl FnOnce() -> Result<()> + 'static) {
        self.0.push(Box::new(step));
    }

    fn run(self, cause: Error) -> Error {
        let failures: Vec<String> =
            self.0.into_iter().rev().filter_map(|step| step().err()).map(|error| error.to_string()).collect();
        if failures.is_empty() {
            cause
        } else {
            Error::RollbackFailed { cause: Box::new(cause), failures: failures.join("; ") }
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Restored {
    pub written: usize,
    pub removed: usize,
    /// The version that holds the state from before this restore.
    pub undo: String,
}

/// What a restore will do, for confirmation by the user.
#[derive(Debug, Serialize)]
pub struct Plan {
    pub write: Vec<String>,
    /// Current saves that are not part of the version.
    pub remove: Vec<String>,
}

impl BackupStore {
    /// `exact` also removes current saves that the version does not contain.
    pub fn plan(&self, snapshot: &Snapshot, current: &Game, exact: bool) -> Result<Plan> {
        let resolve = |location: &Location| {
            let path = location.resolve(self.folders())?;
            let root = files::normalize(&self.root().to_string_lossy());
            if files::is_within(&path, &root) { Err(Error::BadPath(path)) } else { Ok(path) }
        };
        let write: Vec<String> = snapshot.files.iter().map(|file| resolve(&file.location)).collect::<Result<_>>()?;
        let mut known: HashSet<String> = HashSet::new();
        if let Some(twice) = write.iter().find(|path| !known.insert(path.to_lowercase())) {
            return Err(Error::Damaged(format!("{twice} is contained twice")));
        }

        let mut remove: Vec<String> = snapshot.absent.iter().map(resolve).collect::<Result<_>>()?;
        if exact {
            remove.extend(current.files.iter().map(|file| files::normalize(&file.path)));
        }
        remove.retain(|path| known.insert(path.to_lowercase()) && Path::new(path).is_file());
        Ok(Plan { write, remove })
    }

    /// Restores a version. The state from before is stored first, so `undo` can bring it back.
    pub fn restore(&self, current: &Game, id: &str, exact: bool) -> Result<Restored> {
        let _lock = self.lock()?;
        let snapshot = self.version(&current.name, id)?;
        self.restore_snapshot(&snapshot, current, exact)
    }

    /// Goes back to the state before the last restore. Calling it again redoes the restore.
    pub fn undo(&self, current: &Game) -> Result<Restored> {
        let _lock = self.lock()?;
        let before = self
            .versions(&current.name)?
            .into_iter()
            .rfind(|version| version.kind == Kind::BeforeRestore)
            .ok_or_else(|| Error::NothingToUndo(current.name.clone()))?;
        self.restore_snapshot(&before, current, false)
    }

    fn restore_snapshot(&self, snapshot: &Snapshot, current: &Game, exact: bool) -> Result<Restored> {
        let keys = self.read_registry(snapshot)?;
        registry::validate(&keys, &snapshot.absent_registry)?;
        if snapshot.files.is_empty()
            && keys.is_empty()
            && snapshot.absent.is_empty()
            && snapshot.absent_registry.is_empty()
        {
            return Err(Error::Damaged(format!("{} is empty", snapshot.id)));
        }
        let plan = self.plan(snapshot, current, exact)?;

        // Everything is unpacked and verified next to its destination before the first change.
        let mut staged = Vec::with_capacity(plan.write.len());
        for (file, target) in snapshot.files.iter().zip(&plan.write) {
            staged.push(self.stage(&snapshot.game, file, target)?);
        }
        let undo = self.save_current(snapshot, current, &plan, &keys)?;

        let mut rollback = Rollback::default();
        let mut replaced = Vec::new();
        let result = (|| {
            for (temporary, target) in staged.iter().zip(&plan.write) {
                move_aside(target, &mut rollback, &mut replaced)?;
                fs::rename(&temporary.0, target).at(target)?;
                let target = target.clone();
                rollback.push(move || fs::remove_file(&target).at(&target));
            }
            for target in &plan.remove {
                move_aside(target, &mut rollback, &mut replaced)?;
            }
            registry::apply(&keys, &snapshot.absent_registry, &mut rollback)
        })();
        if let Err(error) = result {
            return Err(rollback.run(error));
        }

        for path in replaced {
            // The content is safe in the undo version; a leftover here is only untidy.
            let _ = fs::remove_file(&path);
        }
        self.prune(&current.name, Retention { last: usize::MAX, daily: 0, weekly: 0 })?;
        Ok(Restored { written: plan.write.len(), removed: plan.remove.len(), undo })
    }

    fn stage(&self, game: &str, file: &StoredFile, target: &str) -> Result<Temporary> {
        let folder = Path::new(target).parent().ok_or_else(|| Error::BadPath(target.to_owned()))?;
        if Path::new(target).is_dir() {
            return Err(Error::BadPath(target.to_owned()));
        }
        fs::create_dir_all(folder).at(folder)?;
        let temporary = Temporary::new(folder);
        let mut output = File::create_new(&temporary.0).at(&temporary.0)?;
        self.read_blob(game, &file.blob, &mut output)?;
        if let Some(modified) = file.modified {
            output.set_modified(modified.into()).at(target)?;
        }
        output.sync_all().at(target)?;
        Ok(temporary)
    }

    fn save_current(
        &self,
        snapshot: &Snapshot,
        current: &Game,
        plan: &Plan,
        keys: &[registry::KeyData],
    ) -> Result<String> {
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        let mut absent = Vec::new();
        let scanned: Vec<String> = current.files.iter().map(|file| files::normalize(&file.path)).collect();
        for path in scanned.iter().chain(&plan.write).chain(&plan.remove) {
            if !seen.insert(path.to_lowercase()) {
                continue;
            }
            if Path::new(path).try_exists().at(path)? {
                paths.push(path.clone());
            } else {
                absent.push(Location::new(path, self.folders()));
            }
        }
        let mut registry_paths = current.registry.clone();
        registry_paths.extend(keys.iter().map(|key| key.path.clone()));
        // Bare parent keys are left out, because other games may live below them.
        let removed = snapshot.absent_registry.iter().filter(|key| !key.values.is_empty());
        registry_paths.extend(removed.map(|key| key.path.clone()));

        let mut before = self.capture(&current.name, Kind::BeforeRestore, &paths, &registry_paths)?;
        before.absent = absent;
        before.absent_registry = registry::absent(keys)?;
        self.write(&before)?;
        Ok(before.id)
    }
}

/// Renames an existing file, so it can be put back without copying.
fn move_aside(target: &str, rollback: &mut Rollback, replaced: &mut Vec<PathBuf>) -> Result<()> {
    let metadata = match fs::metadata(target) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).at(target),
    };
    let folder = Path::new(target).parent().ok_or_else(|| Error::BadPath(target.to_owned()))?;
    let aside = Temporary::new(folder).0.with_extension("old.tmp");
    fs::rename(target, &aside).at(target)?;

    let permissions = metadata.permissions();
    let (from, to) = (aside.clone(), target.to_owned());
    let original = permissions.clone();
    rollback.push(move || {
        fs::rename(&from, &to).at(&to)?;
        fs::set_permissions(&to, original).at(&to)
    });
    if permissions.readonly() {
        let mut writable = permissions;
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        fs::set_permissions(&aside, writable).at(target)?;
    }
    replaced.push(aside);
    Ok(())
}
