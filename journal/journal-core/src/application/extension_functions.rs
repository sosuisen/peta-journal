//! Extension functions: folders under `settings/functions/<name>/` of the markdown folder, with
//! a `config.json` and a `main.js`, which the journal runs (see ADR 009 and ADR 122).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::config_service::ConfigService;

const FUNCTIONS_DIR: &str = "settings/functions";
const CONFIG_FILE: &str = "config.json";
const MAIN_FILE: &str = "main.js";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionFunction {
    pub dir_name: String,
    pub name: String,
    /// The folder of the function, with its `main.js` and the files it reads.
    pub dir: PathBuf,
}

#[derive(Debug)]
pub struct ExtensionFunctionService {
    config: Arc<ConfigService>,
}

impl ExtensionFunctionService {
    pub fn new(config: Arc<ConfigService>) -> ExtensionFunctionService {
        ExtensionFunctionService { config }
    }

    /// Returns the functions of the markdown folder as they are now, in the order of their
    /// folder names. Returns none when no markdown folder is chosen.
    pub fn list_functions(&self) -> Vec<ExtensionFunction> {
        let Some(dir) = self.functions_dir() else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut folders: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        folders
            .iter()
            .filter_map(|folder| function_in(folder))
            .collect()
    }

    fn functions_dir(&self) -> Option<PathBuf> {
        let markdown_dir = self.config.markdown_dir();
        (!markdown_dir.is_empty()).then(|| Path::new(&markdown_dir).join(FUNCTIONS_DIR))
    }
}

fn function_in(folder: &Path) -> Option<ExtensionFunction> {
    let dir_name = folder.file_name()?.to_string_lossy().into_owned();
    if !folder.join(MAIN_FILE).exists() {
        tracing::warn!("No main.js in function directory: {dir_name}");
        return None;
    }
    let config = std::fs::read(folder.join(CONFIG_FILE))
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| e.to_string())
        });
    match config {
        Ok(json) => {
            let name = json
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&dir_name)
                .to_string();
            Some(ExtensionFunction {
                dir_name,
                name,
                dir: folder.to_path_buf(),
            })
        }
        Err(e) => {
            tracing::warn!("Failed to read config.json in {dir_name}: {e}");
            None
        }
    }
}
