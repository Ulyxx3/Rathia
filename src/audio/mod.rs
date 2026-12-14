// src/audio/mod.rs
// ==============================================================================
// Rathia — Moteur Audio (Kira)
// Fournit une horloge haute précision (~0.02ms) synchronisée sur le thread audio
// ==============================================================================

use std::io::Cursor;
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend,
    sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings},
    Tween,
};

static HIT_SFX_BYTES: &[u8] = include_bytes!("../../assets/sounds/hit.mp3");
static FAIL_SFX_BYTES: &[u8] = include_bytes!("../../assets/sounds/fail.mp3");

/// Convertit un gain linéaire [0.0, 1.0] en décibels pour Kira 0.12.
pub fn linear_to_decibels(linear: f32) -> Decibels {
    let clamped = linear.clamp(0.0, 1.0);
    if clamped <= 0.001 {
        Decibels::SILENCE
    } else {
        Decibels((20.0 * clamped.log10()).max(-60.0))
    }
}

pub struct AudioEngine {
    manager: Option<AudioManager<DefaultBackend>>,
    song_handle: Option<StaticSoundHandle>,
    hit_sound: Option<StaticSoundData>,
    fail_sound: Option<StaticSoundData>,
    volume_master: f32,
    volume_music: f32,
    volume_sfx: f32,
}

impl AudioEngine {
    pub fn new() -> Self {
        let manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()).ok();

        let hit_sound = StaticSoundData::from_cursor(Cursor::new(HIT_SFX_BYTES)).ok();
        let fail_sound = StaticSoundData::from_cursor(Cursor::new(FAIL_SFX_BYTES)).ok();

        Self {
            manager,
            song_handle: None,
            hit_sound,
            fail_sound,
            volume_master: 1.0,
            volume_music: 1.0,
            volume_sfx: 0.8,
        }
    }

    pub fn set_volumes(&mut self, master: f32, music: f32, sfx: f32) {
        self.volume_master = master.clamp(0.0, 1.0);
        self.volume_music = music.clamp(0.0, 1.0);
        self.volume_sfx = sfx.clamp(0.0, 1.0);

        let vol_db = linear_to_decibels(self.volume_master * self.volume_music);
        if let Some(ref mut handle) = self.song_handle {
            handle.set_volume(vol_db, Tween::default());
        }
    }

    pub fn play_song(
        &mut self,
        audio_bytes: &[u8],
        playback_rate: f32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(mut handle) = self.song_handle.take() {
            handle.stop(Tween::default());
        }

        if let Some(ref mut mgr) = self.manager {
            let cursor = Cursor::new(audio_bytes.to_vec());
            let sound_data = StaticSoundData::from_cursor(cursor)?;
            let vol_db = linear_to_decibels(self.volume_master * self.volume_music);
            let rate = playback_rate.clamp(0.25, 2.0) as f64;
            let settings = StaticSoundSettings::default()
                .volume(vol_db)
                .playback_rate(rate);
            let handle = mgr.play(sound_data.with_settings(settings))?;
            self.song_handle = Some(handle);
        }
        Ok(())
    }

    pub fn stop_song(&mut self) {
        if let Some(mut handle) = self.song_handle.take() {
            handle.stop(Tween::default());
        }
    }

    pub fn pause_song(&mut self) {
        if let Some(ref mut handle) = self.song_handle {
            handle.pause(Tween::default());
        }
    }

    pub fn resume_song(&mut self) {
        if let Some(ref mut handle) = self.song_handle {
            handle.resume(Tween::default());
        }
    }

    pub fn is_playing(&self) -> bool {
        self.song_handle
            .as_ref()
            .map(|h| h.state() == kira::sound::PlaybackState::Playing)
            .unwrap_or(false)
    }

    /// Position exacte en millisecondes depuis le thread audio Kira
    pub fn get_position_ms(&self) -> f64 {
        if let Some(ref handle) = self.song_handle {
            handle.position() * 1000.0
        } else {
            0.0
        }
    }

    pub fn play_hit(&mut self) {
        if let (Some(ref mut mgr), Some(ref sfx)) = (&mut self.manager, &self.hit_sound) {
            let vol_db = linear_to_decibels(self.volume_master * self.volume_sfx);
            let settings = StaticSoundSettings::default().volume(vol_db);
            let _ = mgr.play(sfx.clone().with_settings(settings));
        }
    }

    pub fn play_fail(&mut self) {
        if let (Some(ref mut mgr), Some(ref sfx)) = (&mut self.manager, &self.fail_sound) {
            let vol_db = linear_to_decibels(self.volume_master * self.volume_sfx);
            let settings = StaticSoundSettings::default().volume(vol_db);
            let _ = mgr.play(sfx.clone().with_settings(settings));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_to_decibels_matches_kira_scale() {
        assert_eq!(linear_to_decibels(0.0), Decibels::SILENCE);
        assert_eq!(linear_to_decibels(0.0005), Decibels::SILENCE);
        assert!((linear_to_decibels(1.0).0 - 0.0).abs() < 1e-4);
        assert!((linear_to_decibels(0.5).0 - (-6.0206)).abs() < 0.01);
        assert!((linear_to_decibels(2.0).0 - 0.0).abs() < 1e-4);
    }
}
