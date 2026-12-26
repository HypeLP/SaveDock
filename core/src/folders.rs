use std::collections::BTreeMap;

use crate::files;

/// Windows user folders, keyed by the placeholder names of the Ludusavi manifest.
#[derive(Debug, Clone)]
pub struct Folders(BTreeMap<String, String>);

/// Folders that saves are stored relative to, so a backup fits another user account.
const ANCHORS: [&str; 7] =
    ["home", "winDocuments", "winAppData", "winLocalAppData", "winLocalAppDataLow", "winPublic", "winProgramData"];

impl Folders {
    pub fn current() -> Self {
        let text = |path: Option<std::path::PathBuf>| path.and_then(|p| p.into_os_string().into_string().ok());
        let env = |name: &str| std::env::var(name).ok();
        let home = text(dirs::home_dir());
        Self::new([
            ("winLocalAppDataLow", home.as_ref().map(|home| format!(r"{home}\AppData\LocalLow"))),
            ("home", home),
            ("osUserName", env("USERNAME")),
            ("winAppData", text(dirs::config_dir())),
            ("winLocalAppData", text(dirs::data_local_dir())),
            ("winDocuments", text(dirs::document_dir())),
            ("winPublic", env("PUBLIC")),
            ("winProgramData", env("ProgramData")),
            ("winDir", env("SystemRoot")),
        ])
    }

    pub fn new<'a>(folders: impl IntoIterator<Item = (&'a str, Option<String>)>) -> Self {
        Self(
            folders
                .into_iter()
                .filter_map(|(name, path)| Some((name.to_owned(), files::normalize(&path?))))
                .filter(|(_, path)| !path.is_empty())
                .collect(),
        )
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// The most specific user folder containing `path`, and the path relative to it.
    pub fn anchor(&self, path: &str) -> Option<(&'static str, String)> {
        ANCHORS
            .into_iter()
            .filter_map(|name| Some((name, self.get(name)?)))
            .filter(|(_, root)| files::is_within(path, root) && path.len() > root.len() + 1)
            .max_by_key(|(_, root)| root.len())
            .map(|(name, root)| (name, path[root.len()..].trim_start_matches('\\').to_owned()))
    }

    /// Folders that hold far more than one game's saves. A catalog rule must never select them whole.
    pub(crate) fn shared(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter(|(name, _)| *name != "osUserName").map(|(_, path)| path.as_str())
    }
}
