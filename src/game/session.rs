// src/game/session.rs
use serde::{Deserialize, Serialize};
use crate::audio::AudioEngine;
use crate::map::types::{MapData, HIT_BOX_SIZE, HIT_WINDOW_MS};

#[derive(Debug, Clone)]
pub struct NotePlayState {
    pub index: usize,
    pub millisecond: u32,
    pub x: f32, // [-1.0, 1.0]
    pub y: f32, // [-1.0, 1.0]
    pub is_hit: bool,
    pub is_missed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    // Visuel & 3D
    pub approach_rate: f32,
    pub approach_distance: f32,
    pub parallax_strength: f32,
    /// 0 = Carré, 1 = Squircle (défaut), 2 = Cercle
    pub note_shape: u8,
    pub note_size: f32,
    pub note_opacity: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub ghost_mode: bool,
    pub pushback: bool,

    // Gameplay & Contrôles
    pub sensitivity: f32,
    pub cursor_size: f32,
    pub hitbox_size: f32,
    pub hit_window_ms: f64,

    // Audio
    pub volume_master: f32,
    pub volume_music: f32,
    pub volume_sfx: f32,

    // Mods & Interface
    pub no_fail: bool,
    pub map_speed: f32,
    pub show_fps: bool,
    /// Ratio hauteur/largeur d'une cellule terminal (0.0 = Auto, sinon [1.0, 3.0])
    pub cell_aspect_ratio: f32,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            approach_rate: 35.0,
            approach_distance: 30.0,
            parallax_strength: 0.15,
            note_shape: 1,
            note_size: 0.35,
            note_opacity: 1.0,
            fade_in: 50.0,
            fade_out: 0.0,
            ghost_mode: false,
            pushback: false,
            sensitivity: 1.0,
            cursor_size: 0.14,
            hitbox_size: HIT_BOX_SIZE,
            hit_window_ms: HIT_WINDOW_MS,
            volume_master: 1.0,
            volume_music: 1.0,
            volume_sfx: 0.8,
            no_fail: false,
            map_speed: 1.0,
            show_fps: true,
            cell_aspect_ratio: 0.0,
        }
    }
}

impl GameSettings {
    pub fn clamp_all(&mut self) {
        self.approach_rate = self.approach_rate.clamp(10.0, 70.0);
        self.approach_distance = self.approach_distance.clamp(10.0, 60.0);
        self.parallax_strength = self.parallax_strength.clamp(0.0, 1.0);
        self.note_shape = self.note_shape.min(2);
        self.note_size = self.note_size.clamp(0.10, 0.80);
        self.note_opacity = self.note_opacity.clamp(0.20, 1.0);
        self.fade_in = self.fade_in.clamp(0.0, 100.0);
        self.fade_out = self.fade_out.clamp(0.0, 10.0);
        self.sensitivity = self.sensitivity.clamp(0.20, 5.0);
        self.cursor_size = self.cursor_size.clamp(0.04, 0.40);
        self.hitbox_size = self.hitbox_size.clamp(0.15, 1.0);
        self.hit_window_ms = self.hit_window_ms.clamp(30.0, 120.0);
        self.volume_master = self.volume_master.clamp(0.0, 1.0);
        self.volume_music = self.volume_music.clamp(0.0, 1.0);
        self.volume_sfx = self.volume_sfx.clamp(0.0, 1.0);
        self.map_speed = ((self.map_speed * 4.0).round() / 4.0).clamp(0.25, 2.0);
        if self.cell_aspect_ratio <= 0.0 || !self.cell_aspect_ratio.is_finite() {
            self.cell_aspect_ratio = 0.0;
        } else {
            self.cell_aspect_ratio = ((self.cell_aspect_ratio * 20.0).round() / 20.0).clamp(1.0, 3.0);
        }
    }

    #[inline]
    pub fn approach_time_secs(&self) -> f32 {
        self.approach_distance / self.approach_rate.max(1.0)
    }

    #[inline]
    pub fn hit_window_depth(&self) -> f32 {
        if self.pushback {
            self.hit_window_ms as f32 * self.approach_rate / 1000.0
        } else {
            0.0
        }
    }

    pub fn mods_label(&self) -> String {
        let mut mods = Vec::new();
        if self.no_fail {
            mods.push("NF".to_string());
        }
        if (self.map_speed - 1.0).abs() > 0.01 {
            mods.push(format!("{:.2}x", self.map_speed));
        }
        if self.ghost_mode {
            mods.push("GH".to_string());
        }
        if self.pushback {
            mods.push("PB".to_string());
        }
        mods.join(" • ")
    }
}

pub struct GameSession {
    pub map: MapData,
    pub map_id: String,
    pub notes: Vec<NotePlayState>,
    pub progress_ms: f64,
    pub pregame_ms: f64,
    pub audio_started: bool,
    pub cursor_x: f32, // [-1.0, 1.0]
    pub cursor_y: f32, // [-1.0, 1.0]
    pub score: i64,
    pub combo: u32,
    pub best_combo: u32,
    pub hits: u32,
    pub misses: u32,
    pub health: f64,
    pub health_step: f64,
    pub speed: f32,
    pub no_fail_active: bool,
    pub mods_label: String,
    pub failed: bool,
    pub completed: bool,
    pub paused: bool,
    pub new_record: bool,
    pub settings: GameSettings,
    pub last_hit_delta_ms: Option<f64>,
}

impl GameSession {
    pub fn new(map: MapData, map_id: String, settings: GameSettings) -> Self {
        let speed = settings.map_speed.clamp(0.25, 2.0);
        let no_fail_active = settings.no_fail;
        let mods_label = settings.mods_label();
        let pregame_ms = 2500.0;

        let notes = map
            .notes
            .iter()
            .map(|n| NotePlayState {
                index: n.index,
                millisecond: n.millisecond,
                x: n.x,
                y: n.y,
                is_hit: false,
                is_missed: false,
            })
            .collect();

        Self {
            map,
            map_id,
            notes,
            progress_ms: -pregame_ms * speed as f64,
            pregame_ms,
            audio_started: false,
            cursor_x: 0.0,
            cursor_y: 0.0,
            score: 0,
            combo: 0,
            best_combo: 0,
            hits: 0,
            misses: 0,
            health: 100.0,
            health_step: 15.0,
            speed,
            no_fail_active,
            mods_label,
            failed: false,
            completed: false,
            paused: false,
            new_record: false,
            settings,
            last_hit_delta_ms: None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.completed || (self.failed && !self.no_fail_active)
    }

    pub fn accuracy(&self) -> f64 {
        let total = (self.hits + self.misses) as f64;
        if total == 0.0 {
            100.0
        } else {
            (self.hits as f64 / total) * 100.0
        }
    }

    pub fn rank(&self) -> &'static str {
        if self.failed && !self.no_fail_active {
            return "F";
        }
        let acc = self.accuracy();
        if acc >= 100.0 && self.misses == 0 {
            "SS"
        } else if acc >= 95.0 {
            "S"
        } else if acc >= 88.0 {
            "A"
        } else if acc >= 75.0 {
            "B"
        } else if acc >= 60.0 {
            "C"
        } else {
            "F"
        }
    }

    pub fn approach_time_secs(&self) -> f32 {
        self.settings.approach_time_secs()
    }

    /// Mettre à jour la session avec le delta temps et la synchronisation audio
    pub fn update(&mut self, dt_secs: f64, audio: &mut AudioEngine) {
        if self.paused || self.is_finished() {
            return;
        }

        // Compte à rebours initial avant le lancement de la musique
        if !self.audio_started {
            self.pregame_ms = (self.pregame_ms - dt_secs * 1000.0).max(0.0);
            self.progress_ms = -self.pregame_ms * self.speed as f64;

            if self.pregame_ms <= 0.0 {
                if !self.map.audio.is_empty() {
                    let _ = audio.play_song(&self.map.audio, self.speed);
                }
                self.audio_started = true;
                self.progress_ms = 0.0;
            }
        } else if audio.is_playing() {
            // Synchronisation avec l'horloge Kira haute fidélité (déjà dans l'échelle temporelle du morceau)
            self.progress_ms = audio.get_position_ms();
        } else {
            self.progress_ms += dt_secs * 1000.0 * self.speed as f64;
        }

        // Vérification de fin de chanson
        let total_length = self.map.length_ms as f64;
        let last_note_ms = self.notes.last().map(|n| n.millisecond as f64).unwrap_or(0.0);
        let end_threshold = total_length.max(last_note_ms + 1500.0 * self.speed as f64);
        if self.progress_ms > end_threshold {
            self.completed = true;
            return;
        }

        // Détection Auto-Hit (hover-to-hit) et Misses
        let progress = self.progress_ms;
        let hit_window = self.settings.hit_window_ms;
        let hit_box = self.settings.hitbox_size;
        let speed = self.speed as f64;

        for note in self.notes.iter_mut() {
            if note.is_hit || note.is_missed {
                continue;
            }

            // Écart ramené au temps réel pour préserver la même fenêtre de réaction quelle que soit la vitesse
            let delta_real = (progress - note.millisecond as f64) / speed;

            // Trop loin dans le futur
            if delta_real < -hit_window {
                break; // Les notes sont triées chronologiquement
            }

            // Dans la hit window temporelle
            if delta_real.abs() <= hit_window {
                let dx = (self.cursor_x - note.x).abs();
                let dy = (self.cursor_y - note.y).abs();

                if dx <= hit_box && dy <= hit_box {
                    // HIT !
                    note.is_hit = true;
                    self.hits += 1;
                    self.combo += 1;
                    self.best_combo = self.best_combo.max(self.combo);
                    self.score += 100 * self.combo as i64;
                    self.last_hit_delta_ms = Some(delta_real);

                    // Health formula
                    self.health_step = (self.health_step / 1.45).max(15.0);
                    self.health = (self.health + self.health_step / 1.75).min(100.0);

                    audio.play_hit();
                    continue;
                }
            }

            // Dépassé la hit window -> MISS !
            if delta_real > hit_window {
                note.is_missed = true;
                self.misses += 1;
                self.combo = 0;

                // Health decrease & escalation (fidèle à Rusthia, y compris en No Fail)
                self.health = (self.health - self.health_step).max(0.0);
                self.health_step = (self.health_step * 1.2).min(100.0);

                if self.health <= 0.0 && !self.failed {
                    self.failed = true;
                    audio.play_fail();
                    if self.no_fail_active {
                        self.health = 1.0;
                    } else {
                        audio.stop_song();
                        return;
                    }
                }

                if self.no_fail_active && self.failed && self.health < 1.0 {
                    self.health = 1.0;
                }
            }
        }
    }

    /// Déplacer le curseur directement vers des coordonnées normalisées [-1.0, 1.0]
    pub fn set_cursor(&mut self, x: f32, y: f32) {
        self.cursor_x = x.clamp(-1.0, 1.0);
        self.cursor_y = y.clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::types::NoteData;

    fn dummy_map(note_count: usize) -> MapData {
        let notes = (0..note_count)
            .map(|i| NoteData {
                index: i,
                millisecond: (i as u32 + 1) * 500,
                x: 0.9,
                y: 0.9,
            })
            .collect();
        MapData {
            id: "test_map".into(),
            title: "Test".into(),
            artist: "Artist".into(),
            mappers: vec![],
            difficulty: 1,
            difficulty_name: "Easy".into(),
            length_ms: 20_000,
            audio: Vec::new(),
            cover: Vec::new(),
            audio_ext: "mp3".into(),
            notes,
        }
    }

    #[test]
    fn mods_label_formats_active_mods() {
        let mut s = GameSettings::default();
        assert_eq!(s.mods_label(), "");

        s.no_fail = true;
        s.map_speed = 1.25;
        s.ghost_mode = true;
        s.pushback = true;
        assert_eq!(s.mods_label(), "NF • 1.25x • GH • PB");
    }

    #[test]
    fn no_fail_clamps_health_to_one_and_continues() {
        let mut settings = GameSettings::default();
        settings.no_fail = true;
        let mut session = GameSession::new(dummy_map(20), "test_map".into(), settings);
        session.audio_started = true;
        session.cursor_x = -1.0;
        session.cursor_y = -1.0;
        let mut audio = AudioEngine::new();

        // Avancer pour rater suffisamment de notes et vider les 100 HP
        for step in 0..30 {
            session.progress_ms = (step as f64 + 1.0) * 500.0;
            session.update(0.016, &mut audio);
        }

        assert!(session.failed);
        assert!(!session.is_finished());
        assert!((session.health - 1.0).abs() < 1e-6);
    }

    #[test]
    fn normal_fail_finishes_session() {
        let settings = GameSettings::default();
        let mut session = GameSession::new(dummy_map(20), "test_map".into(), settings);
        session.audio_started = true;
        session.cursor_x = -1.0;
        session.cursor_y = -1.0;
        let mut audio = AudioEngine::new();

        for step in 0..30 {
            session.progress_ms = (step as f64 + 1.0) * 500.0;
            session.update(0.016, &mut audio);
        }

        assert!(session.failed);
        assert!(session.is_finished());
        assert_eq!(session.health, 0.0);
        assert_eq!(session.rank(), "F");
    }
}
