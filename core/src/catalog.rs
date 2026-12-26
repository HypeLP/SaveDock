use std::io::Read;

use flate2::read::GzDecoder;
use serde::Deserialize;

use crate::{Error, Result};

static BUNDLED: &[u8] = include_bytes!("../../Catalog/windows.json.gz");

/// Known games and their save locations, compiled from the Ludusavi manifest.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct Catalog {
    pub games: Vec<CatalogGame>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CatalogGame {
    pub name: String,
    pub names: Vec<String>,
    pub steam: Vec<String>,
    pub gog: Vec<String>,
    pub files: Vec<Rule>,
    pub registry: Vec<Rule>,
}

#[derive(Debug, Deserialize)]
pub struct Rule {
    pub path: String,
    /// Launchers this rule is limited to. Empty means all.
    #[serde(default)]
    pub stores: Vec<String>,
}

impl Rule {
    pub(crate) fn allows(&self, store: &str) -> bool {
        self.stores.is_empty() || self.stores.iter().any(|allowed| allowed == store)
    }
}

impl Catalog {
    pub fn bundled() -> Result<Self> {
        let mut json = Vec::new();
        GzDecoder::new(BUNDLED).read_to_end(&mut json).map_err(|e| Error::Damaged(format!("game catalog: {e}")))?;
        Self::from_json(&json)
    }

    pub fn from_json(json: &[u8]) -> Result<Self> {
        serde_json::from_slice(json).map_err(|e| Error::Damaged(format!("game catalog: {e}")))
    }
}
