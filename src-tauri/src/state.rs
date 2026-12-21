use crate::atomic::atomic_write_json;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Id,
}

impl Default for Language {
    fn default() -> Self {
        Self::En
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownVaultRef {
    pub id: String,
    pub name: String,
    pub path: String,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateConfig {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_auto_lock_minutes")]
    pub auto_lock_minutes: u32,
    #[serde(default)]
    pub known_vaults: Vec<KnownVaultRef>,
}

fn default_accent_color() -> String {
    "#3b82f6".to_string()
}

fn default_auto_lock_minutes() -> u32 {
    5
}

impl Default for AppStateConfig {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: ThemeMode::Dark,
            accent_color: default_accent_color(),
            auto_lock_minutes: default_auto_lock_minutes(),
            known_vaults: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesUpdate {
    pub language: Option<Language>,
    pub theme: Option<ThemeMode>,
    pub accent_color: Option<String>,
    pub auto_lock_minutes: Option<u32>,
}

pub fn normalize_hex_color(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        Ok(trimmed.to_ascii_lowercase())
    } else {
        Err("Invalid accent color format.".to_string())
    }
}

pub struct StateStore {
    file_path: PathBuf,
    inner: RwLock<AppStateConfig>,
}

impl StateStore {
    pub fn load_or_init(app_data_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(app_data_dir).map_err(|e| {
            format!(
                "Failed to initialize application directory '{}': {}",
                app_data_dir.display(),
                e
            )
        })?;

        let file_path = app_data_dir.join("state.json");
        let config = if file_path.exists() {
            match fs::read(&file_path) {
                Ok(bytes) => serde_json::from_slice::<AppStateConfig>(&bytes).unwrap_or_default(),
                Err(_) => AppStateConfig::default(),
            }
        } else {
            let initial = AppStateConfig::default();
            atomic_write_json(&file_path, &initial)?;
            initial
        };

        Ok(Self {
            file_path,
            inner: RwLock::new(config),
        })
    }

    pub fn snapshot(&self) -> AppStateConfig {
        self.inner
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn update_preferences(&self, patch: PreferencesUpdate) -> Result<AppStateConfig, String> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Application state lock poisoned.".to_string())?;

        if let Some(lang) = patch.language {
            guard.language = lang;
        }
        if let Some(theme) = patch.theme {
            guard.theme = theme;
        }
        if let Some(color) = patch.accent_color {
            guard.accent_color = normalize_hex_color(&color)?;
        }
        if let Some(minutes) = patch.auto_lock_minutes {
            if !(1..=120).contains(&minutes) {
                return Err("Auto-lock timeout must be between 1 and 120 minutes.".to_string());
            }
            guard.auto_lock_minutes = minutes;
        }

        let updated = guard.clone();
        atomic_write_json(&self.file_path, &updated)?;
        Ok(updated)
    }

    #[allow(dead_code)]
    pub fn upsert_known_vault(&self, vault_ref: KnownVaultRef) -> Result<AppStateConfig, String> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Application state lock poisoned.".to_string())?;

        if let Some(existing) = guard
            .known_vaults
            .iter_mut()
            .find(|v| v.id == vault_ref.id || v.path == vault_ref.path)
        {
            existing.id = vault_ref.id;
            existing.name = vault_ref.name;
            existing.path = vault_ref.path;
            existing.last_opened_at = vault_ref.last_opened_at;
        } else {
            guard.known_vaults.push(vault_ref);
        }

        let updated = guard.clone();
        atomic_write_json(&self.file_path, &updated)?;
        Ok(updated)
    }

    #[allow(dead_code)]
    pub fn remove_known_vault(&self, vault_id: &str) -> Result<AppStateConfig, String> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Application state lock poisoned.".to_string())?;

        guard.known_vaults.retain(|v| v.id != vault_id);
        let updated = guard.clone();
        atomic_write_json(&self.file_path, &updated)?;
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn state_persists_bilingual_and_theme_preferences_atomically() {
        let dir = tempdir().expect("tempdir");
        let store = StateStore::load_or_init(dir.path()).expect("init store");

        let initial = store.snapshot();
        assert_eq!(initial.language, Language::En);
        assert_eq!(initial.theme, ThemeMode::Dark);
        assert_eq!(initial.accent_color, "#3b82f6");
        assert_eq!(initial.auto_lock_minutes, 5);

        let updated = store
            .update_preferences(PreferencesUpdate {
                language: Some(Language::Id),
                theme: Some(ThemeMode::Light),
                accent_color: Some("#059669".to_string()),
                auto_lock_minutes: Some(15),
            })
            .expect("update preferences");

        assert_eq!(updated.language, Language::Id);
        assert_eq!(updated.theme, ThemeMode::Light);
        assert_eq!(updated.accent_color, "#059669");
        assert_eq!(updated.auto_lock_minutes, 15);

        // Reload from disk to verify persistence
        let reloaded = StateStore::load_or_init(dir.path()).expect("reload store");
        let snap = reloaded.snapshot();
        assert_eq!(snap.language, Language::Id);
        assert_eq!(snap.theme, ThemeMode::Light);
        assert_eq!(snap.accent_color, "#059669");
        assert_eq!(snap.auto_lock_minutes, 15);
    }

    #[test]
    fn rejects_malformed_hex_and_invalid_timeout() {
        let dir = tempdir().expect("tempdir");
        let store = StateStore::load_or_init(dir.path()).expect("init store");

        assert!(store
            .update_preferences(PreferencesUpdate {
                language: None,
                theme: None,
                accent_color: Some("not-a-color".into()),
                auto_lock_minutes: None,
            })
            .is_err());

        assert!(store
            .update_preferences(PreferencesUpdate {
                language: None,
                theme: None,
                accent_color: None,
                auto_lock_minutes: Some(0),
            })
            .is_err());
    }
}
