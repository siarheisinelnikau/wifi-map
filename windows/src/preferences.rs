use crate::{
    error::{AppError, Result},
    persistence,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    Light,
    #[default]
    Dark,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub language: String,
    pub theme: Theme,
    pub reduced_motion: bool,
    pub show_splash_on_launch: bool,
    pub check_updates_on_startup: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: "en".into(),
            theme: Theme::default(),
            reduced_motion: false,
            show_splash_on_launch: true,
            check_updates_on_startup: true,
        }
    }
}
impl Preferences {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = persistence::read_bounded(path, 16 * 1024)?;
        serde_json::from_slice(&bytes).map_err(|e| AppError::detail("preferences_error", e))
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::detail("preferences_error", e))?;
        }
        persistence::atomic_write(
            path,
            &serde_json::to_vec_pretty(self)
                .map_err(|e| AppError::detail("preferences_error", e))?,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_keep_startup_opt_out_and_locale_persistent() {
        let p = Preferences {
            language: "fr".into(),
            theme: Theme::Dark,
            reduced_motion: true,
            show_splash_on_launch: false,
            check_updates_on_startup: false,
        };
        let bytes = serde_json::to_vec(&p).unwrap();
        let q: Preferences = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(p, q);
        assert!(Preferences::default().check_updates_on_startup);
    }

    #[test]
    fn existing_preferences_keep_the_launch_splash_enabled() {
        let prefs: Preferences = serde_json::from_str(
            r#"{"language":"fr","theme":"Dark","reduced_motion":true,"check_updates_on_startup":false}"#,
        )
        .unwrap();
        assert!(prefs.show_splash_on_launch);
        assert_eq!(prefs.language, "fr");
        assert_eq!(prefs.theme, Theme::Dark);
        assert!(prefs.reduced_motion);
        assert!(!prefs.check_updates_on_startup);
    }

    #[test]
    fn missing_theme_defaults_to_dark_and_saved_light_is_preserved() {
        let legacy: Preferences = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        let light: Preferences = serde_json::from_str(r#"{"theme":"Light"}"#).unwrap();
        assert_eq!(Preferences::default().theme, Theme::Dark);
        assert_eq!(legacy.theme, Theme::Dark);
        assert_eq!(light.theme, Theme::Light);
    }
}
