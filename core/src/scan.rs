use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{
    catalog::{Catalog, CatalogGame, Rule},
    files::{self, FileIndex, Found, FoundFile},
    folders::Folders,
    launchers::{Install, Launchers, Store},
    registry,
};

/// A game the user added, or extra save paths for a known game.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomGame {
    pub name: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub files: Vec<FoundFile>,
    pub registry: Vec<String>,
    pub installs: Vec<Install>,
    /// Lets the interface look up a cover, also for games from other launchers.
    pub steam_ids: Vec<String>,
    pub custom: bool,
}

impl Game {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    pub fn has_saves(&self) -> bool {
        !self.files.is_empty() || !self.registry.is_empty()
    }
}

#[derive(Debug, Serialize)]
pub struct ScanResult {
    pub games: Vec<Game>,
    /// Files with names that cannot be stored.
    pub skipped: Vec<String>,
}

pub struct Scanner<'a> {
    pub catalog: &'a Catalog,
    pub launchers: &'a Launchers,
    pub folders: &'a Folders,
    pub custom: &'a [CustomGame],
    /// Folders that never count as saves, above all the backup folder.
    pub excluded: &'a [String],
}

impl Scanner<'_> {
    pub fn run(&self) -> ScanResult {
        self.scan(None)
    }

    /// Looks at one game only, for example right before a backup.
    pub fn run_one(&self, name: &str) -> Option<Game> {
        self.scan(Some(name)).games.pop()
    }

    fn scan(&self, only: Option<&str>) -> ScanResult {
        let wanted = |name: &str| only.is_none_or(|only| same(only, name));
        let mut index = FileIndex::new(self.folders, self.excluded);
        let matcher = Matcher::new(&self.launchers.installs);
        let mut matched = HashSet::new();
        let mut games: BTreeMap<String, Game> = BTreeMap::new();

        for definition in self.catalog.games.iter().filter(|game| wanted(&game.name)) {
            let positions = matcher.find(definition);
            matched.extend(positions.iter().copied());
            let installs: Vec<Install> =
                positions.iter().map(|position| self.launchers.installs[*position].clone()).collect();

            let mut found = Found::new();
            for rule in &definition.files {
                for pattern in self.expand(rule, definition, &installs) {
                    index.find(&pattern, &mut found);
                }
            }
            let registry: Vec<String> =
                definition.registry.iter().flat_map(|rule| registry::existing(&rule.path)).collect();
            if found.is_empty() && registry.is_empty() && installs.is_empty() {
                continue;
            }
            merge(
                &mut games,
                Game {
                    name: definition.name.clone(),
                    files: found.into_values().collect(),
                    registry,
                    installs,
                    steam_ids: definition.steam.clone(),
                    custom: false,
                },
            );
        }

        // Installed games the catalog does not know. Plain Windows programs are left out.
        for (position, install) in self.launchers.installs.iter().enumerate() {
            if install.store != Store::Other && !matched.contains(&position) && wanted(&install.name) {
                let steam_ids = install.id.iter().filter(|_| install.store == Store::Steam).cloned().collect();
                merge(
                    &mut games,
                    Game {
                        name: install.name.clone(),
                        files: Vec::new(),
                        registry: Vec::new(),
                        installs: vec![install.clone()],
                        steam_ids,
                        custom: false,
                    },
                );
            }
        }

        for custom in self.custom.iter().filter(|custom| wanted(&custom.name)) {
            let mut found = Found::new();
            for path in &custom.paths {
                index.find_exact(path, &mut found);
            }
            merge(
                &mut games,
                Game {
                    name: custom.name.clone(),
                    files: found.into_values().collect(),
                    registry: Vec::new(),
                    installs: Vec::new(),
                    steam_ids: Vec::new(),
                    custom: true,
                },
            );
        }

        // Some launchers keep saves in a place that only they know.
        for game in games.values_mut() {
            let mut found = Found::new();
            for pattern in game.installs.iter().flat_map(|install| &install.save_patterns) {
                index.find(pattern, &mut found);
            }
            add_files(&mut game.files, found.into_values());
        }

        // An ordinary Windows program that only shares a game's name is no evidence of that game.
        games.retain(|_, game| {
            game.custom || game.has_saves() || game.installs.iter().any(|install| install.store != Store::Other)
        });

        ScanResult { games: games.into_values().collect(), skipped: index.skipped }
    }

    fn expand(&self, rule: &Rule, game: &CatalogGame, installs: &[Install]) -> Vec<String> {
        let uses = |name: &str| rule.path.contains(name);
        let needs_install = uses("<base>") || uses("<game>");
        let needs_root = uses("<root>");
        let needs_id = uses("<storeGameId>");
        let fill = |install: Option<&str>, root: Option<&str>, id: Option<&str>| {
            fill(&rule.path, |name| match name {
                "base" => install,
                "game" => install.and_then(|path| path.rsplit('\\').next()),
                "root" => root,
                "storeGameId" => id,
                // The numeric account id has several notations, so accept any folder there.
                "storeUserId" => Some("*"),
                other => self.folders.get(other),
            })
        };

        if !needs_install && !needs_root && !needs_id {
            return fill(None, None, None).into_iter().collect();
        }

        let mut result = Vec::new();
        if !needs_install && rule.allows("steam") {
            for root in &self.launchers.steam_roots {
                if needs_id {
                    result.extend(game.steam.iter().filter_map(|id| fill(None, Some(root), Some(id))));
                } else {
                    result.extend(fill(None, Some(root), None));
                }
            }
        }
        for install in installs.iter().filter(|install| rule.allows(install.store.id())) {
            result.extend(fill(Some(&install.folder), install.root.as_deref(), install.id.as_deref()));
        }
        result
    }
}

/// Replaces `<name>` placeholders. Returns `None` if one of them has no value here.
fn fill<'a>(template: &str, value: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let mut result = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>')? + start;
        result.push_str(&rest[..start]);
        result.push_str(value(&rest[start + 1..end])?);
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    Some(result)
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn merge(games: &mut BTreeMap<String, Game>, game: Game) {
    let Some(known) = games.get_mut(&game.name.to_lowercase()) else {
        games.insert(game.name.to_lowercase(), game);
        return;
    };
    add_files(&mut known.files, game.files);
    known.registry.extend(game.registry);
    known.registry.sort();
    known.registry.dedup();
    known.installs.extend(game.installs);
    known.steam_ids.extend(game.steam_ids);
    known.custom |= game.custom;
}

fn add_files(known: &mut Vec<FoundFile>, more: impl IntoIterator<Item = FoundFile>) {
    let mut paths: HashSet<String> = known.iter().map(|file| file.path.to_lowercase()).collect();
    known.extend(more.into_iter().filter(|file| paths.insert(file.path.to_lowercase())));
}

/// Finds the installations that belong to a catalog entry.
struct Matcher<'a> {
    installs: &'a [Install],
    by_id: HashMap<(Store, &'a str), Vec<usize>>,
    by_name: HashMap<String, Vec<usize>>,
}

impl<'a> Matcher<'a> {
    fn new(installs: &'a [Install]) -> Self {
        let mut by_id: HashMap<_, Vec<usize>> = HashMap::new();
        let mut by_name: HashMap<_, Vec<usize>> = HashMap::new();
        for (position, install) in installs.iter().enumerate() {
            if let Some(id) = &install.id {
                by_id.entry((install.store, id.as_str())).or_default().push(position);
            }
            let key = name_key(&install.name);
            if !key.is_empty() {
                by_name.entry(key).or_default().push(position);
            }
        }
        Self { installs, by_id, by_name }
    }

    fn find(&self, game: &CatalogGame) -> Vec<usize> {
        let ids = |store, ids: &'_ [String]| -> Vec<usize> {
            ids.iter().filter_map(|id| self.by_id.get(&(store, id.as_str()))).flatten().copied().collect()
        };
        let mut result = ids(Store::Steam, &game.steam);
        result.extend(ids(Store::Gog, &game.gog));
        for name in &game.names {
            result.extend(self.by_name.get(&name_key(name)).into_iter().flatten().copied().filter(|position| {
                // An equal name does not count if the launcher's own id says otherwise.
                let install = &self.installs[*position];
                let known = match install.store {
                    Store::Steam => &game.steam,
                    Store::Gog => &game.gog,
                    _ => return true,
                };
                known.is_empty() || install.id.as_ref().is_some_and(|id| known.contains(id))
            }));
        }
        let mut folders = HashSet::new();
        result.retain(|position| folders.insert(files::normalize(&self.installs[*position].folder).to_lowercase()));
        result
    }
}

/// Compares names without punctuation, spaces and case.
fn name_key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
