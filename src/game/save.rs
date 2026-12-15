// src/game/save.rs
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use super::session::GameSettings;

const SAVE_FILE_PATH: &str = "save.json";
const SETTINGS_FILE_PATH: &str = "settings.json";

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct SaveData {
    pub scores: HashMap<String, MapRecord>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct MapRecord {
    pub best_score: i64,
    pub best_combo: u32,
    pub best_accuracy: f64,
    #[serde(default)]
    pub best_score_mods: String,
}

#[derive(Debug, Clone)]
pub struct SaveManager {
    pub data: SaveData,
    path: PathBuf,
}

impl Default for SaveManager {
    fn default() -> Self {
        Self {
            data: SaveData::default(),
            path: PathBuf::from(SAVE_FILE_PATH),
        }
    }
}

impl SaveManager {
    pub fn load() -> Self {
        Self::load_from(SAVE_FILE_PATH)
    }

    pub fn load_from(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(data) = serde_json::from_str(&content) {
                    return Self { data, path };
                }
            }
        }
        Self {
            data: SaveData::default(),
            path,
        }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = fs::write(&self.path, json);
        }
    }

    /// Enregistre le résultat d'une partie et retourne `true` si un record (score ou combo) a été battu.
    pub fn submit_result(
        &mut self,
        map_id: &str,
        score: i64,
        combo: u32,
        accuracy: f64,
        mods_label: &str,
    ) -> bool {
        let entry = self.data.scores.entry(map_id.to_string()).or_default();
        let mut updated = false;

        if score > entry.best_score {
            entry.best_score = score;
            entry.best_accuracy = accuracy;
            entry.best_score_mods = mods_label.to_string();
            updated = true;
        }
        if combo > entry.best_combo {
            entry.best_combo = combo;
            updated = true;
        }

        if updated {
            self.save();
        }
        updated
    }

    pub fn get_record(&self, map_id: &str) -> Option<&MapRecord> {
        self.data.scores.get(map_id)
    }
}

pub fn load_settings() -> GameSettings {
    load_settings_from(Path::new(SETTINGS_FILE_PATH))
}

pub fn load_settings_from(path: &Path) -> GameSettings {
    if path.exists() {
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(mut settings) = serde_json::from_str::<GameSettings>(&content) {
                settings.clamp_all();
                return settings;
            }
        }
    }
    GameSettings::default()
}

pub fn save_settings(settings: &GameSettings) {
    save_settings_to(settings, Path::new(SETTINGS_FILE_PATH));
}

pub fn save_settings_to(settings: &GameSettings, path: &Path) {
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(path, json);
    }
}

/// Formate un score avec séparateurs de milliers (ex: 1,234,500), identique à Rusthia.
pub fn format_score(score: i64) -> String {
    let s = score.abs().to_string();
    let mut result = String::with_capacity(s.len() + s.len() / 3 + 1);
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }
    if score < 0 {
        result.push('-');
    }
    result.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rusthia_save_json_is_compatible() {
        let raw = r#"{
          "scores": {
            "revistx_touhou_-_cirnos_perfect_math_class": {
              "best_score": 4229200,
              "best_combo": 180,
              "best_accuracy": 97.60479041916167,
              "best_score_mods": ""
            },
            "legacy_without_mods": {
              "best_score": 1000,
              "best_combo": 12,
              "best_accuracy": 80.5
            }
          }
        }"#;

        let parsed: SaveData = serde_json::from_str(raw).expect("Rusthia save.json should deserialize");
        let cirno = parsed.scores.get("revistx_touhou_-_cirnos_perfect_math_class").unwrap();
        assert_eq!(cirno.best_score, 4229200);
        assert_eq!(cirno.best_combo, 180);
        assert!((cirno.best_accuracy - 97.60479).abs() < 1e-4);
        assert_eq!(cirno.best_score_mods, "");

        let legacy = parsed.scores.get("legacy_without_mods").unwrap();
        assert_eq!(legacy.best_score_mods, "");
    }

    #[test]
    fn submit_result_updates_score_and_combo_independently() {
        let temp_path = std::env::temp_dir().join("rathia_test_save.json");
        let _ = fs::remove_file(&temp_path);

        let mut mgr = SaveManager::load_from(&temp_path);
        assert!(mgr.submit_result("map_a", 5000, 40, 92.5, "1.25x"));
        assert!(!mgr.submit_result("map_a", 4000, 30, 99.0, "NF"));
        // Combo battu seul sans battre le score : met à jour best_combo, garde best_score/mods
        assert!(mgr.submit_result("map_a", 4500, 55, 88.0, "NF"));

        let reloaded = SaveManager::load_from(&temp_path);
        let rec = reloaded.get_record("map_a").unwrap();
        assert_eq!(rec.best_score, 5000);
        assert_eq!(rec.best_combo, 55);
        assert_eq!(rec.best_score_mods, "1.25x");
        assert!((rec.best_accuracy - 92.5).abs() < 1e-6);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn settings_json_empty_and_roundtrip() {
        let temp_path = std::env::temp_dir().join("rathia_test_settings.json");
        fs::write(&temp_path, "{}").unwrap();
        let loaded = load_settings_from(&temp_path);
        let def = GameSettings::default();
        assert_eq!(loaded.note_shape, def.note_shape);
        assert!((loaded.parallax_strength - def.parallax_strength).abs() < 1e-6);
        assert!((loaded.hitbox_size - def.hitbox_size).abs() < 1e-6);
        assert_eq!(loaded.cell_aspect_ratio, 0.0);

        let mut custom = def;
        custom.parallax_strength = 0.45;
        custom.note_shape = 2;
        custom.map_speed = 1.5;
        custom.cell_aspect_ratio = 2.15;
        save_settings_to(&custom, &temp_path);

        let reloaded = load_settings_from(&temp_path);
        assert!((reloaded.parallax_strength - 0.45).abs() < 1e-6);
        assert_eq!(reloaded.note_shape, 2);
        assert!((reloaded.map_speed - 1.5).abs() < 1e-6);
        assert!((reloaded.cell_aspect_ratio - 2.15).abs() < 1e-6);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn format_score_adds_commas() {
        assert_eq!(format_score(0), "0");
        assert_eq!(format_score(999), "999");
        assert_eq!(format_score(1234567), "1,234,567");
        assert_eq!(format_score(-4200), "-4,200");
    }
}
