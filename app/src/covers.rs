use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::Value;
use ureq::Agent;

const MAX_IMAGE: u64 = 10 * 1024 * 1024;

/// Finds a portrait cover in Steam's own cache, in ours, or in the Steam store.
pub struct Covers {
    folder: PathBuf,
    agent: Agent,
}

impl Covers {
    pub fn new(folder: PathBuf) -> Self {
        let agent = Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
        Self { folder, agent }
    }

    pub fn find(&self, steam_ids: &[String], steam_roots: &[String], online: bool) -> Option<Vec<u8>> {
        let ids: Vec<&String> =
            steam_ids.iter().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).collect();
        let local = ids.iter().find_map(|id| {
            let cached = image(&self.folder.join(format!("{id}.img")));
            cached.or_else(|| steam_roots.iter().find_map(|root| steam_cache(Path::new(root), id)))
        });
        if local.is_some() || !online {
            return local;
        }
        // Extra ids are demos and old editions, so a few attempts are enough.
        ids.into_iter().take(4).find_map(|id| {
            let bytes = self.download(id)?;
            let _ = fs::create_dir_all(&self.folder);
            let _ = fs::write(self.folder.join(format!("{id}.img")), &bytes);
            Some(bytes)
        })
    }

    /// Only the public Steam id of the game is sent.
    fn download(&self, id: &str) -> Option<Vec<u8>> {
        let request = format!(
            r#"{{"ids":[{{"appid":{id}}}],"context":{{"language":"english","country_code":"US"}},"data_request":{{"include_assets":true}}}}"#
        );
        let answer: Value = self
            .agent
            .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            .query("input_json", &request)
            .call()
            .ok()?
            .body_mut()
            .read_json()
            .ok()?;
        let assets = &answer["response"]["store_items"][0]["assets"];
        let path = asset_path(assets, id)?;
        let url = format!("https://shared.akamai.steamstatic.com/store_item_assets/{path}");
        let bytes = self.agent.get(&url).call().ok()?.body_mut().with_config().limit(MAX_IMAGE).read_to_vec().ok()?;
        mime(&bytes).map(|_| bytes)
    }
}

fn asset_path(assets: &Value, id: &str) -> Option<String> {
    let file = assets["library_capsule_2x"].as_str().or(assets["library_capsule"].as_str())?;
    let path = assets["asset_url_format"].as_str()?.replace("${FILENAME}", file);
    (path.starts_with(&format!("steam/apps/{id}/")) && !path.contains("..")).then_some(path)
}

/// Steam keeps covers in `<id>\`, for newer games one folder deeper.
fn steam_cache(root: &Path, id: &str) -> Option<Vec<u8>> {
    let cache = root.join("appcache").join("librarycache");
    let game = cache.join(id);
    let mut folders = vec![game.clone()];
    folders
        .extend(fs::read_dir(&game).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|p| p.is_dir()));
    let names = ["library_600x900.jpg", "library_capsule.jpg"];
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = folders
        .iter()
        .flat_map(|folder| names.map(|name| folder.join(name)))
        .chain([cache.join(format!("{id}_library_600x900.jpg"))])
        .filter_map(|path| Some((fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();
    candidates.sort();
    candidates.into_iter().rev().find_map(|(_, path)| image(&path))
}

/// Reads a file if it is an image the interface can show.
pub fn image(path: &Path) -> Option<Vec<u8>> {
    if fs::metadata(path).ok()?.len() > MAX_IMAGE {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    mime(&bytes).map(|_| bytes)
}

pub fn mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: [u8; 4] = [0xff, 0xd8, 0xff, 0xe0];

    #[test]
    fn finds_old_and_new_steam_layouts() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join(r"appcache\librarycache");
        fs::create_dir_all(cache.join(r"10\abcdef")).unwrap();
        fs::write(cache.join(r"10\abcdef\library_capsule.jpg"), JPEG).unwrap();
        fs::write(cache.join("20_library_600x900.jpg"), JPEG).unwrap();
        fs::create_dir_all(cache.join("30")).unwrap();
        fs::write(cache.join(r"30\library_600x900.jpg"), "not an image").unwrap();
        let find = |id: &str| steam_cache(root.path(), id).is_some();
        assert!(find("10"));
        assert!(find("20"));
        assert!(!find("30"));
        assert!(!find("40"));
    }

    #[test]
    fn accepts_only_paths_of_the_same_game() {
        let assets = |format: &str| serde_json::json!({"asset_url_format": format, "library_capsule": "a/cover.jpg"});
        assert_eq!(
            asset_path(&assets("steam/apps/5/${FILENAME}?t=1"), "5").as_deref(),
            Some("steam/apps/5/a/cover.jpg?t=1")
        );
        assert!(asset_path(&assets("steam/apps/6/${FILENAME}"), "5").is_none());
        assert!(asset_path(&assets("steam/apps/5/../${FILENAME}"), "5").is_none());
    }
}
