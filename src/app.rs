// src/app.rs
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;
use crossterm::event::{KeyCode, KeyEvent, MouseEvent, MouseEventKind};
use ratatui::{backend::Backend, text::Line, Terminal};

use crate::audio::AudioEngine;
use crate::game::save::{load_settings, save_settings, SaveManager};
use crate::game::session::{GameSession, GameSettings};
use crate::map::loader::{load_map_cover, load_map_from_file, scan_maps_directory, MapEntry};
use crate::ui::game_view::effective_p_factor;
use crate::ui::image_view::render_cover_halfblocks;
use crate::ui::settings_view::{
    adjust_setting, compute_settings_scroll, is_bool_setting, reset_setting, SETTING_COUNT,
};
use crate::ui::{GameView, MenuView, PauseView, ResultsView, SettingsView, SongSelectView};

#[derive(Debug, PartialEq, Eq)]
pub enum AppScreen {
    Menu { selected: usize },
    SongSelect { selected: usize, scroll: usize },
    Playing,
    Paused,
    Results,
    Settings { selected: usize, scroll: usize },
}

pub struct App {
    pub screen: AppScreen,
    pub maps: Vec<MapEntry>,
    pub session: Option<GameSession>,
    pub settings: GameSettings,
    pub save_manager: SaveManager,
    pub audio: AudioEngine,
    pub running: bool,
    pub last_tick: Instant,
    pub terminal_size: (u16, u16),
    pub cover_cache: Option<(usize, Vec<Line<'static>>)>,

    // Filtrage & mémoire Song Select
    pub search_query: String,
    pub search_active: bool,
    pub categories: Vec<String>,
    pub category_idx: usize,
    pub last_song_selected: usize,
    pub last_song_scroll: usize,

    // Compteur FPS glissant
    pub fps_frames: u32,
    pub fps_timer: Instant,
    pub current_fps: u32,
}

impl App {
    pub fn new() -> Self {
        let maps = scan_maps_directory(Path::new("maps"));
        let settings = load_settings();
        let save_manager = SaveManager::load();
        let mut audio = AudioEngine::new();
        audio.set_volumes(
            settings.volume_master,
            settings.volume_music,
            settings.volume_sfx,
        );

        let mut cat_set = BTreeSet::new();
        for entry in &maps {
            cat_set.insert(entry.category.clone());
        }
        let mut categories = vec!["Toutes".to_string()];
        categories.extend(cat_set);

        Self {
            screen: AppScreen::Menu { selected: 0 },
            maps,
            session: None,
            settings,
            save_manager,
            audio,
            running: true,
            last_tick: Instant::now(),
            terminal_size: (100, 30),
            cover_cache: None,
            search_query: String::new(),
            search_active: false,
            categories,
            category_idx: 0,
            last_song_selected: 0,
            last_song_scroll: 0,
            fps_frames: 0,
            fps_timer: Instant::now(),
            current_fps: 0,
        }
    }

    pub fn current_category_label(&self) -> &str {
        self.categories
            .get(self.category_idx)
            .map(|s| s.as_str())
            .unwrap_or("Toutes")
    }

    pub fn filtered_map_indices(&self) -> Vec<usize> {
        let query = self.search_query.trim().to_lowercase();
        let active_cat = if self.category_idx > 0 {
            self.categories.get(self.category_idx).map(|s| s.as_str())
        } else {
            None
        };

        self.maps
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if let Some(cat) = active_cat {
                    if entry.category != cat {
                        return false;
                    }
                }
                if query.is_empty() {
                    return true;
                }
                entry.title.to_lowercase().contains(&query)
                    || entry.artist.to_lowercase().contains(&query)
                    || entry.filename.to_lowercase().contains(&query)
                    || entry.difficulty_name.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn start_song(&mut self, map_index: usize) {
        if let Some(entry) = self.maps.get(map_index) {
            if let Ok(map_data) = load_map_from_file(&entry.path) {
                let session = GameSession::new(map_data, entry.id.clone(), self.settings.clone());
                self.session = Some(session);
                self.screen = AppScreen::Playing;
            }
        }
    }

    pub fn restart_current_song(&mut self) {
        if let Some(ref current) = self.session {
            let map_clone = current.map.clone();
            let map_id = current.map_id.clone();
            self.audio.stop_song();
            self.session = Some(GameSession::new(map_clone, map_id, self.settings.clone()));
            self.screen = AppScreen::Playing;
        }
    }

    fn return_to_song_select(&mut self) {
        self.screen = AppScreen::SongSelect {
            selected: self.last_song_selected,
            scroll: self.last_song_scroll,
        };
    }

    fn sync_audio_and_save_settings(&mut self) {
        self.audio.set_volumes(
            self.settings.volume_master,
            self.settings.volume_music,
            self.settings.volume_sfx,
        );
        save_settings(&self.settings);
    }

    pub fn update(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;

        if let Some(ref mut session) = self.session {
            if self.screen == AppScreen::Playing {
                session.update(dt, &mut self.audio);

                if session.is_finished() {
                    self.audio.stop_song();
                    let is_new = self.save_manager.submit_result(
                        &session.map_id,
                        session.score,
                        session.best_combo,
                        session.accuracy(),
                        &session.mods_label,
                    );
                    session.new_record = is_new;
                    self.screen = AppScreen::Results;
                }
            }
        }
    }

    pub fn handle_key_event(&mut self, key: KeyEvent) {
        match self.screen {
            AppScreen::Menu { ref mut selected } => match key.code {
                KeyCode::Up => {
                    if *selected > 0 { *selected -= 1; } else { *selected = 2; }
                }
                KeyCode::Down => {
                    if *selected < 2 { *selected += 1; } else { *selected = 0; }
                }
                KeyCode::Enter => match *selected {
                    0 => self.return_to_song_select(),
                    1 => self.screen = AppScreen::Settings { selected: 0, scroll: 0 },
                    _ => self.running = false,
                },
                KeyCode::Char('q') | KeyCode::Esc => self.running = false,
                _ => {}
            },

            AppScreen::SongSelect { selected, scroll } => {
                if self.search_active {
                    match key.code {
                        KeyCode::Enter | KeyCode::Esc => {
                            self.search_active = false;
                        }
                        KeyCode::Backspace => {
                            self.search_query.pop();
                            self.screen = AppScreen::SongSelect { selected: 0, scroll: 0 };
                        }
                        KeyCode::Char(c) => {
                            self.search_query.push(c);
                            self.screen = AppScreen::SongSelect { selected: 0, scroll: 0 };
                        }
                        _ => {}
                    }
                    return;
                }

                let filtered = self.filtered_map_indices();
                let count = filtered.len();
                let mut next_selected = if count == 0 { 0 } else { selected.min(count - 1) };
                let mut next_scroll = scroll.min(next_selected);
                let visible_height = self.terminal_size.1.saturating_sub(11).max(1) as usize;

                match key.code {
                    KeyCode::Up => {
                        if next_selected > 0 {
                            next_selected -= 1;
                            if next_selected < next_scroll {
                                next_scroll = next_selected;
                            }
                        }
                        self.screen = AppScreen::SongSelect { selected: next_selected, scroll: next_scroll };
                    }
                    KeyCode::Down => {
                        if count > 0 && next_selected + 1 < count {
                            next_selected += 1;
                            if next_selected >= next_scroll + visible_height {
                                next_scroll += 1;
                            }
                        }
                        self.screen = AppScreen::SongSelect { selected: next_selected, scroll: next_scroll };
                    }
                    KeyCode::Char('/') => {
                        self.search_active = true;
                    }
                    KeyCode::Tab => {
                        if !self.categories.is_empty() {
                            self.category_idx = (self.category_idx + 1) % self.categories.len();
                        }
                        self.screen = AppScreen::SongSelect { selected: 0, scroll: 0 };
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') => {
                        self.settings.no_fail = !self.settings.no_fail;
                        save_settings(&self.settings);
                    }
                    KeyCode::Char('g') | KeyCode::Char('G') => {
                        self.settings.ghost_mode = !self.settings.ghost_mode;
                        save_settings(&self.settings);
                    }
                    KeyCode::Char('-') => {
                        self.settings.map_speed =
                            ((self.settings.map_speed * 4.0 - 1.0).round() / 4.0).clamp(0.25, 2.0);
                        save_settings(&self.settings);
                    }
                    KeyCode::Char('+') | KeyCode::Char('=') => {
                        self.settings.map_speed =
                            ((self.settings.map_speed * 4.0 + 1.0).round() / 4.0).clamp(0.25, 2.0);
                        save_settings(&self.settings);
                    }
                    KeyCode::Enter => {
                        if let Some(&actual_idx) = filtered.get(next_selected) {
                            self.last_song_selected = next_selected;
                            self.last_song_scroll = next_scroll;
                            self.start_song(actual_idx);
                        }
                    }
                    KeyCode::Esc => {
                        if !self.search_query.is_empty() {
                            self.search_query.clear();
                            self.screen = AppScreen::SongSelect { selected: 0, scroll: 0 };
                        } else {
                            self.screen = AppScreen::Menu { selected: 0 };
                        }
                    }
                    KeyCode::Char('q') => {
                        self.screen = AppScreen::Menu { selected: 0 };
                    }
                    _ => {}
                }
            }

            AppScreen::Playing => match key.code {
                KeyCode::Char('p') | KeyCode::Esc => {
                    if let Some(ref mut session) = self.session {
                        session.paused = true;
                    }
                    self.audio.pause_song();
                    self.screen = AppScreen::Paused;
                }
                KeyCode::Char('r') => {
                    self.restart_current_song();
                }
                KeyCode::Char('q') => {
                    self.audio.stop_song();
                    self.return_to_song_select();
                }
                // Déplacement clavier optionnel
                KeyCode::Left => {
                    if let Some(ref mut session) = self.session {
                        session.cursor_x = (session.cursor_x - 0.15).max(-1.0);
                    }
                }
                KeyCode::Right => {
                    if let Some(ref mut session) = self.session {
                        session.cursor_x = (session.cursor_x + 0.15).min(1.0);
                    }
                }
                KeyCode::Up => {
                    if let Some(ref mut session) = self.session {
                        session.cursor_y = (session.cursor_y + 0.15).min(1.0);
                    }
                }
                KeyCode::Down => {
                    if let Some(ref mut session) = self.session {
                        session.cursor_y = (session.cursor_y - 0.15).max(-1.0);
                    }
                }
                _ => {}
            },

            AppScreen::Paused => match key.code {
                KeyCode::Char('p') | KeyCode::Esc | KeyCode::Char(' ') => {
                    if let Some(ref mut session) = self.session {
                        session.paused = false;
                    }
                    self.audio.resume_song();
                    self.screen = AppScreen::Playing;
                }
                KeyCode::Char('r') => {
                    self.restart_current_song();
                }
                KeyCode::Char('q') => {
                    self.audio.stop_song();
                    self.return_to_song_select();
                }
                _ => {}
            },

            AppScreen::Results => match key.code {
                KeyCode::Char('r') => {
                    self.restart_current_song();
                }
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') => {
                    self.audio.stop_song();
                    self.return_to_song_select();
                }
                _ => {}
            },

            AppScreen::Settings { selected, scroll } => {
                let visible_rows = self.terminal_size.1.saturating_sub(8).max(1) as usize;
                match key.code {
                    KeyCode::Up => {
                        let next_sel = if selected > 0 { selected - 1 } else { SETTING_COUNT - 1 };
                        let next_scroll = compute_settings_scroll(next_sel, scroll, visible_rows);
                        self.screen = AppScreen::Settings { selected: next_sel, scroll: next_scroll };
                    }
                    KeyCode::Down => {
                        let next_sel = if selected + 1 < SETTING_COUNT { selected + 1 } else { 0 };
                        let next_scroll = compute_settings_scroll(next_sel, scroll, visible_rows);
                        self.screen = AppScreen::Settings { selected: next_sel, scroll: next_scroll };
                    }
                    KeyCode::Left => {
                        adjust_setting(&mut self.settings, selected, -1);
                        self.sync_audio_and_save_settings();
                    }
                    KeyCode::Right => {
                        adjust_setting(&mut self.settings, selected, 1);
                        self.sync_audio_and_save_settings();
                    }
                    KeyCode::Char(' ') => {
                        if is_bool_setting(selected) {
                            adjust_setting(&mut self.settings, selected, 1);
                            self.sync_audio_and_save_settings();
                        }
                    }
                    KeyCode::Backspace => {
                        reset_setting(&mut self.settings, selected);
                        self.sync_audio_and_save_settings();
                    }
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                        self.screen = AppScreen::Menu { selected: 1 };
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                if self.screen == AppScreen::Playing || self.screen == AppScreen::Paused {
                    let (width, height) = self.terminal_size;

                    // Zone Canvas dans GameView :
                    // Gauche: 16 cols (HP/Combo), Droite: 20 cols (Stats), Haut: 3 lignes (Header), Bas: 3 lignes (Footer)
                    // Le Canvas a une bordure Borders::ALL (+1 pad de chaque côté)
                    let inner_x = 16.0 + 1.0;
                    let inner_w = (width.saturating_sub(16 + 20 + 2)).max(1) as f32;
                    let inner_y = 3.0 + 1.0;
                    let inner_h = (height.saturating_sub(3 + 3 + 2)).max(1) as f32;

                    let mx = mouse.column as f32;
                    let my = mouse.row as f32;

                    let rel_x = (mx - inner_x) / inner_w;
                    let rel_y = (my - inner_y) / inner_h;

                    // Compensation de la parallaxe et du facteur d'échelle Canvas pour garder
                    // le curseur Braille aligné sur le pointeur souris
                    let p = effective_p_factor(self.settings.parallax_strength) as f32;
                    let parallax_comp = (1.0 - (self.settings.parallax_strength / 1.5).min(0.65)).max(0.35);
                    let norm_x = (((rel_x - 0.5) * 2.0) / p / parallax_comp) * self.settings.sensitivity;
                    let norm_y = (((0.5 - rel_y) * 2.0) / p / parallax_comp) * self.settings.sensitivity;

                    if let Some(ref mut session) = self.session {
                        session.set_cursor(norm_x, norm_y);
                    }
                }
            }
            MouseEventKind::ScrollDown => match self.screen {
                AppScreen::SongSelect { selected, scroll } => {
                    let count = self.filtered_map_indices().len();
                    if count > 0 && selected + 1 < count {
                        let next_sel = selected + 1;
                        let visible = self.terminal_size.1.saturating_sub(11).max(1) as usize;
                        let next_scroll = if next_sel >= scroll + visible { scroll + 1 } else { scroll };
                        self.screen = AppScreen::SongSelect { selected: next_sel, scroll: next_scroll };
                    }
                }
                AppScreen::Settings { selected, scroll } => {
                    if selected + 1 < SETTING_COUNT {
                        let next_sel = selected + 1;
                        let visible = self.terminal_size.1.saturating_sub(8).max(1) as usize;
                        let next_scroll = compute_settings_scroll(next_sel, scroll, visible);
                        self.screen = AppScreen::Settings { selected: next_sel, scroll: next_scroll };
                    }
                }
                _ => {}
            },
            MouseEventKind::ScrollUp => match self.screen {
                AppScreen::SongSelect { selected, scroll } => {
                    if selected > 0 {
                        let next_sel = selected - 1;
                        let next_scroll = if next_sel < scroll { next_sel } else { scroll };
                        self.screen = AppScreen::SongSelect { selected: next_sel, scroll: next_scroll };
                    }
                }
                AppScreen::Settings { selected, scroll } => {
                    if selected > 0 {
                        let next_sel = selected - 1;
                        let visible = self.terminal_size.1.saturating_sub(8).max(1) as usize;
                        let next_scroll = compute_settings_scroll(next_sel, scroll, visible);
                        self.screen = AppScreen::Settings { selected: next_sel, scroll: next_scroll };
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub fn render<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> Result<(), std::io::Error> {
        self.fps_frames += 1;
        let elapsed = self.fps_timer.elapsed().as_secs_f32();
        if elapsed >= 0.25 {
            self.current_fps = (self.fps_frames as f32 / elapsed).round() as u32;
            self.fps_frames = 0;
            self.fps_timer = Instant::now();
        }
        let fps_opt = if self.settings.show_fps { Some(self.current_fps) } else { None };

        // Précalcul des données filtrées si on est en SongSelect (avant l'emprunt de `frame`)
        let filtered_indices = if matches!(self.screen, AppScreen::SongSelect { .. }) {
            self.filtered_map_indices()
        } else {
            Vec::new()
        };

        if let AppScreen::SongSelect { selected, .. } = self.screen {
            let clamped = if filtered_indices.is_empty() {
                None
            } else {
                filtered_indices.get(selected.min(filtered_indices.len() - 1)).copied()
            };
            if let Some(actual_idx) = clamped {
                if self.cover_cache.as_ref().map(|(idx, _)| *idx) != Some(actual_idx) {
                    let lines = if let Some(entry) = self.maps.get(actual_idx) {
                        if let Some(cover_bytes) = load_map_cover(&entry.path) {
                            render_cover_halfblocks(&cover_bytes, 24, 12).unwrap_or_default()
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    };
                    self.cover_cache = Some((actual_idx, lines));
                }
            } else {
                self.cover_cache = None;
            }
        }

        let category_label = self.current_category_label().to_string();

        terminal.draw(|frame| {
            let area = frame.area();
            self.terminal_size = (area.width, area.height);

            match self.screen {
                AppScreen::Menu { selected } => {
                    MenuView::render(frame, selected, area);
                }
                AppScreen::SongSelect { selected, scroll } => {
                    let clamped_sel = if filtered_indices.is_empty() {
                        0
                    } else {
                        selected.min(filtered_indices.len() - 1)
                    };
                    let clamped_scroll = scroll.min(clamped_sel);
                    let cover_slice = self.cover_cache.as_ref().map(|(_, l)| l.as_slice());

                    SongSelectView::render(
                        frame,
                        &self.maps,
                        &filtered_indices,
                        clamped_sel,
                        clamped_scroll,
                        &self.search_query,
                        self.search_active,
                        &category_label,
                        &self.save_manager,
                        &self.settings,
                        cover_slice,
                        fps_opt,
                        area,
                    );
                }
                AppScreen::Playing => {
                    if let Some(ref session) = self.session {
                        GameView::render(frame, session, fps_opt, area);
                    }
                }
                AppScreen::Paused => {
                    if let Some(ref session) = self.session {
                        GameView::render(frame, session, fps_opt, area);
                        PauseView::render(frame, area);
                    }
                }
                AppScreen::Results => {
                    if let Some(ref session) = self.session {
                        ResultsView::render(frame, session, area);
                    }
                }
                AppScreen::Settings { selected, scroll } => {
                    SettingsView::render(frame, &self.settings, selected, scroll, area);
                }
            }
        })?;
        Ok(())
    }
}
