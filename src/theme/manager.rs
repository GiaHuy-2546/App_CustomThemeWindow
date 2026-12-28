use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::{AppSettings, ThemeProfile};

pub struct ThemeManager {
    pub themes_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub icons_dir: PathBuf,
    pub settings_path: PathBuf,
    pub themes: Vec<ThemeProfile>,
    pub settings: AppSettings,
}

impl ThemeManager {
    pub fn new() -> Self {
        let base_dir = directories::ProjectDirs::from("com", "Win11ThemeStudio", "Win11ThemeStudio")
            .map(|p| p.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("./data"));
        Self::new_in_dir(base_dir)
    }

    pub fn new_in_dir(base_dir: PathBuf) -> Self {
        let themes_dir = base_dir.join("themes");
        let cache_dir = base_dir.join("cache");
        let icons_dir = base_dir.join("icons");
        let settings_path = base_dir.join("settings.json");

        let _ = fs::create_dir_all(&themes_dir);
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::create_dir_all(&icons_dir);

        let settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default();

        let mut mgr = Self {
            themes_dir,
            cache_dir,
            icons_dir,
            settings_path,
            themes: Vec::new(),
            settings,
        };

        mgr.reload_themes();
        if mgr.themes.is_empty() {
            let defaults = vec![
                ThemeProfile::preset_midnight_neon(),
                ThemeProfile::preset_sakura_glass(),
                ThemeProfile::preset_cyber_minimal(),
                ThemeProfile::preset_clean_stock(),
            ];
            for t in defaults {
                let _ = mgr.save_theme(&t);
            }
            mgr.reload_themes();
        }
        mgr
    }

    pub fn reload_themes(&mut self) {
        self.themes.clear();
        if let Ok(entries) = fs::read_dir(&self.themes_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(theme) = serde_json::from_str::<ThemeProfile>(&content) {
                            self.themes.push(theme);
                        }
                    }
                }
            }
        }
        self.themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }

    pub fn theme_file_path(&self, id: &str) -> PathBuf {
        let safe_id: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        self.themes_dir.join(format!("{}.json", safe_id))
    }

    pub fn save_theme(&mut self, theme: &ThemeProfile) -> Result<(), String> {
        let mut copy = theme.clone();
        copy.touch();
        let path = self.theme_file_path(&copy.id);
        let json = serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())?;

        if let Some(existing) = self.themes.iter_mut().find(|t| t.id == copy.id) {
            *existing = copy;
        } else {
            self.themes.push(copy);
            self.themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        }
        Ok(())
    }

    pub fn create_new_theme(&mut self, name: String, description: String) -> Result<ThemeProfile, String> {
        let mut theme = ThemeProfile::default();
        theme.id = Uuid::new_v4().to_string();
        theme.name = if name.trim().is_empty() {
            format!("Theme mới {}", self.themes.len() + 1)
        } else {
            name.trim().to_string()
        };
        theme.description = description;
        self.save_theme(&theme)?;
        Ok(theme)
    }

    pub fn duplicate_theme(&mut self, source: &ThemeProfile, new_name: Option<String>) -> Result<ThemeProfile, String> {
        let mut dup = source.clone();
        dup.id = Uuid::new_v4().to_string();
        dup.name = new_name.unwrap_or_else(|| format!("{} (Bản sao)", source.name));
        dup.created_at = chrono::Utc::now().to_rfc3339();
        dup.touch();
        self.save_theme(&dup)?;
        Ok(dup)
    }

    pub fn delete_theme(&mut self, id: &str) -> Result<(), String> {
        let path = self.theme_file_path(id);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        self.themes.retain(|t| t.id != id);
        if self.settings.active_theme_id.as_deref() == Some(id) {
            self.settings.active_theme_id = None;
            let _ = self.save_settings();
        }
        Ok(())
    }

    pub fn export_theme(&self, theme: &ThemeProfile, dest: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(theme).map_err(|e| e.to_string())?;
        fs::write(dest, json).map_err(|e| e.to_string())
    }

    pub fn import_theme(&mut self, src: &Path) -> Result<ThemeProfile, String> {
        let content = fs::read_to_string(src).map_err(|e| format!("Không đọc được file: {}", e))?;
        let mut theme: ThemeProfile =
            serde_json::from_str(&content).map_err(|e| format!("Định dạng theme không hợp lệ: {}", e))?;
        // Avoid ID collisions on import
        if self.themes.iter().any(|t| t.id == theme.id) {
            theme.id = Uuid::new_v4().to_string();
            theme.name = format!("{} (Đã nhập)", theme.name);
        }
        self.save_theme(&theme)?;
        Ok(theme)
    }

    pub fn find_by_id_or_name(&self, query: &str) -> Option<ThemeProfile> {
        self.themes
            .iter()
            .find(|t| t.id.eq_ignore_ascii_case(query) || t.name.eq_ignore_ascii_case(query))
            .cloned()
    }

    pub fn get_active_theme(&self) -> Option<ThemeProfile> {
        self.settings
            .active_theme_id
            .as_deref()
            .and_then(|id| self.find_by_id_or_name(id))
    }

    pub fn set_active_theme_id(&mut self, id: Option<String>) -> Result<(), String> {
        self.settings.active_theme_id = id;
        self.save_settings()
    }

    pub fn save_settings(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.settings).map_err(|e| e.to_string())?;
        fs::write(&self.settings_path, json).map_err(|e| e.to_string())
    }
}
