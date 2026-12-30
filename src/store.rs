use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::ManualEntry;

const STORE_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoreData {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub manual: Vec<ManualEntry>,
    #[serde(default)]
    pub hidden_auto: Vec<String>,
    /// User-defined tile order; entries not listed keep detection order.
    #[serde(default)]
    pub order: Vec<String>,
    ///UI theme id: dark, light or sepia. Empty means the default dark theme.
    #[serde(default = "default_theme")]
    pub theme: String,
}

fn default_version() -> u32 {
    STORE_VERSION
}

fn default_theme() -> String {
    "dark".to_string()
}

pub fn store_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    base.join("MWToolBox").join("store.json")
}

pub fn load() -> StoreData {
    let path = store_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return StoreData::default();
    };
    match serde_json::from_slice::<StoreData>(&bytes) {
        Ok(data) => data,
        Err(_) => {
            // Keep the broken file for diagnosis; never silently overwrite it.
            let backup = path.with_extension("json.bak");
            let _ = std::fs::copy(&path, &backup);
            StoreData::default()
        }
    }
}

pub fn save(data: &StoreData) -> Result<(), String> {
    let path = store_path();
    let dir = path.parent().ok_or("invalid store path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_data_is_empty() {
        let data = StoreData::default();
        assert!(data.manual.is_empty() && data.hidden_auto.is_empty());
    }
}
