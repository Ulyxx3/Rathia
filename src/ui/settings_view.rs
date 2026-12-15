// src/ui/settings_view.rs
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use crate::game::session::GameSettings;
use crate::ui::game_view::resolve_cell_aspect;

pub const SETTING_COUNT: usize = 21;

pub fn is_bool_setting(idx: usize) -> bool {
    matches!(idx, 8 | 9 | 17 | 19)
}

pub fn adjust_setting(settings: &mut GameSettings, idx: usize, dir: i8) {
    let d = dir as f32;
    match idx {
        0 => settings.approach_rate = (settings.approach_rate + 1.0 * d).clamp(10.0, 70.0),
        1 => settings.approach_distance = (settings.approach_distance + 2.0 * d).clamp(10.0, 60.0),
        2 => settings.parallax_strength = ((settings.parallax_strength * 20.0 + d).round() / 20.0).clamp(0.0, 1.0),
        3 => {
            settings.note_shape = if dir >= 0 {
                (settings.note_shape + 1) % 3
            } else {
                (settings.note_shape + 2) % 3
            };
        }
        4 => settings.note_size = ((settings.note_size * 20.0 + d).round() / 20.0).clamp(0.10, 0.80),
        5 => settings.note_opacity = ((settings.note_opacity * 20.0 + d).round() / 20.0).clamp(0.20, 1.0),
        6 => settings.fade_in = (settings.fade_in + 5.0 * d).clamp(0.0, 100.0),
        7 => settings.fade_out = ((settings.fade_out * 2.0 + d).round() / 2.0).clamp(0.0, 10.0),
        8 => settings.ghost_mode = !settings.ghost_mode,
        9 => settings.pushback = !settings.pushback,
        10 => settings.sensitivity = ((settings.sensitivity * 10.0 + d).round() / 10.0).clamp(0.20, 5.0),
        11 => settings.cursor_size = ((settings.cursor_size * 50.0 + d).round() / 50.0).clamp(0.04, 0.40),
        12 => settings.hitbox_size = ((settings.hitbox_size * 20.0 + d).round() / 20.0).clamp(0.15, 1.0),
        13 => settings.hit_window_ms = (settings.hit_window_ms + 5.0 * dir as f64).clamp(30.0, 120.0),
        14 => settings.volume_master = ((settings.volume_master * 20.0 + d).round() / 20.0).clamp(0.0, 1.0),
        15 => settings.volume_music = ((settings.volume_music * 20.0 + d).round() / 20.0).clamp(0.0, 1.0),
        16 => settings.volume_sfx = ((settings.volume_sfx * 20.0 + d).round() / 20.0).clamp(0.0, 1.0),
        17 => settings.no_fail = !settings.no_fail,
        18 => settings.map_speed = ((settings.map_speed * 4.0 + d).round() / 4.0).clamp(0.25, 2.0),
        19 => settings.show_fps = !settings.show_fps,
        20 => {
            if settings.cell_aspect_ratio <= 0.0 {
                settings.cell_aspect_ratio = if dir >= 0 { 2.05 } else { 1.95 };
            } else {
                let next = (settings.cell_aspect_ratio * 20.0 + d).round() / 20.0;
                if next < 1.0 {
                    settings.cell_aspect_ratio = 0.0;
                } else {
                    settings.cell_aspect_ratio = next.clamp(1.0, 3.0);
                }
            }
        }
        _ => {}
    }
}

pub fn reset_setting(settings: &mut GameSettings, idx: usize) {
    let def = GameSettings::default();
    match idx {
        0 => settings.approach_rate = def.approach_rate,
        1 => settings.approach_distance = def.approach_distance,
        2 => settings.parallax_strength = def.parallax_strength,
        3 => settings.note_shape = def.note_shape,
        4 => settings.note_size = def.note_size,
        5 => settings.note_opacity = def.note_opacity,
        6 => settings.fade_in = def.fade_in,
        7 => settings.fade_out = def.fade_out,
        8 => settings.ghost_mode = def.ghost_mode,
        9 => settings.pushback = def.pushback,
        10 => settings.sensitivity = def.sensitivity,
        11 => settings.cursor_size = def.cursor_size,
        12 => settings.hitbox_size = def.hitbox_size,
        13 => settings.hit_window_ms = def.hit_window_ms,
        14 => settings.volume_master = def.volume_master,
        15 => settings.volume_music = def.volume_music,
        16 => settings.volume_sfx = def.volume_sfx,
        17 => settings.no_fail = def.no_fail,
        18 => settings.map_speed = def.map_speed,
        19 => settings.show_fps = def.show_fps,
        20 => settings.cell_aspect_ratio = def.cell_aspect_ratio,
        _ => {}
    }
}

fn section_title_for(idx: usize) -> Option<&'static str> {
    match idx {
        0 => Some("VISUEL & 3D"),
        10 => Some("GAMEPLAY & CONTRÔLES"),
        14 => Some("AUDIO"),
        17 => Some("MODS & INTERFACE"),
        _ => None,
    }
}

fn format_gauge(ratio: f32) -> String {
    const WIDTH: usize = 10;
    let filled = ((ratio.clamp(0.0, 1.0) * WIDTH as f32).round() as usize).min(WIDTH);
    format!("{}{}", "█".repeat(filled), "░".repeat(WIDTH - filled))
}

fn describe_setting(
    settings: &GameSettings,
    idx: usize,
    detected_cell_aspect: Option<f64>,
) -> (&'static str, String, Option<f32>, bool) {
    match idx {
        0 => ("Vitesse d'approche (AR)", format!("{:.1}", settings.approach_rate), Some((settings.approach_rate - 10.0) / 60.0), false),
        1 => ("Distance d'approche", format!("{:.0}", settings.approach_distance), Some((settings.approach_distance - 10.0) / 50.0), false),
        2 => ("Force Parallaxe", format!("{:.2}", settings.parallax_strength), Some(settings.parallax_strength), false),
        3 => {
            let name = match settings.note_shape {
                0 => "Carré",
                1 => "Squircle",
                _ => "Cercle",
            };
            ("Forme des Notes", name.to_string(), None, false)
        }
        4 => ("Taille des Notes", format!("{:.2}", settings.note_size), Some((settings.note_size - 0.10) / 0.70), false),
        5 => ("Opacité des Notes", format!("{:.0}%", settings.note_opacity * 100.0), Some((settings.note_opacity - 0.20) / 0.80), false),
        6 => ("Fade-In", format!("{:.0}%", settings.fade_in), Some(settings.fade_in / 100.0), false),
        7 => ("Fade-Out", format!("{:.1}", settings.fade_out), Some(settings.fade_out / 10.0), false),
        8 => ("Ghost Mode", if settings.ghost_mode { "ACTIVÉ" } else { "DÉSACTIVÉ" }.to_string(), None, settings.ghost_mode),
        9 => ("Mode Pushback", if settings.pushback { "ACTIVÉ" } else { "DÉSACTIVÉ" }.to_string(), None, settings.pushback),
        10 => ("Sensibilité souris", format!("{:.1}x", settings.sensitivity), Some((settings.sensitivity - 0.20) / 4.80), false),
        11 => ("Taille du Curseur", format!("{:.2}", settings.cursor_size), Some((settings.cursor_size - 0.04) / 0.36), false),
        12 => ("Taille Hitbox", format!("{:.2}", settings.hitbox_size), Some((settings.hitbox_size - 0.15) / 0.85), false),
        13 => ("Fenêtre de frappe", format!("{:.0} ms", settings.hit_window_ms), Some(((settings.hit_window_ms - 30.0) / 90.0) as f32), false),
        14 => ("Volume Maître", format!("{:.0}%", settings.volume_master * 100.0), Some(settings.volume_master), false),
        15 => ("Volume Musique", format!("{:.0}%", settings.volume_music * 100.0), Some(settings.volume_music), false),
        16 => ("Volume SFX", format!("{:.0}%", settings.volume_sfx * 100.0), Some(settings.volume_sfx), false),
        17 => ("Mode No-Fail", if settings.no_fail { "ACTIVÉ" } else { "DÉSACTIVÉ" }.to_string(), None, settings.no_fail),
        18 => ("Vitesse de la map", format!("{:.2}x", settings.map_speed), Some((settings.map_speed - 0.25) / 1.75), false),
        19 => ("Afficher FPS", if settings.show_fps { "ACTIVÉ" } else { "DÉSACTIVÉ" }.to_string(), None, settings.show_fps),
        _ => {
            let effective = resolve_cell_aspect(settings.cell_aspect_ratio, detected_cell_aspect);
            let value = if settings.cell_aspect_ratio <= 0.0 {
                format!("Auto ({:.2})", effective)
            } else {
                format!("{:.2}", settings.cell_aspect_ratio)
            };
            let ratio = (((effective - 1.0) / 2.0) as f32).clamp(0.0, 1.0);
            ("Ratio Cellule (Carré)", value, Some(ratio), false)
        }
    }
}

/// Ajuste le décalage vertical pour garder `selected_field` (et son en-tête de section) visible.
pub fn compute_settings_scroll(selected_field: usize, current_scroll: usize, visible_rows: usize) -> usize {
    if visible_rows == 0 {
        return 0;
    }
    let mut visual_line = 0usize;
    let mut selected_visual_line = 0usize;
    for idx in 0..SETTING_COUNT {
        if section_title_for(idx).is_some() {
            if idx > 0 {
                visual_line += 1; // ligne vide séparatrice
            }
            visual_line += 1; // titre section
        }
        if idx == selected_field {
            selected_visual_line = visual_line;
            break;
        }
        visual_line += 1;
    }

    let mut scroll = current_scroll;
    if selected_visual_line < scroll {
        scroll = if selected_field == 0 || section_title_for(selected_field).is_some() {
            selected_visual_line.saturating_sub(1)
        } else {
            selected_visual_line
        };
    } else if selected_visual_line >= scroll + visible_rows {
        scroll = selected_visual_line + 1 - visible_rows;
    }
    scroll
}

pub struct SettingsView;

impl SettingsView {
    pub fn render(
        frame: &mut Frame,
        settings: &GameSettings,
        selected_field: usize,
        scroll_offset: usize,
        detected_cell_aspect: Option<f64>,
        area: Rect,
    ) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(8),    // Options
                Constraint::Length(3), // Footer
            ])
            .split(area);

        // Header
        let header_p = Paragraph::new(Line::from(vec![
            Span::styled(
                " PARAMÈTRES DE JEU ",
                Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ({}/{})  •  Sauvegarde auto dans settings.json", selected_field + 1, SETTING_COUNT),
                Style::default().fg(Color::DarkGray),
            ),
        ]))
        .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(header_p, chunks[0]);

        // Construction complète des lignes avec sections
        let mut all_lines: Vec<Line> = Vec::new();
        for idx in 0..SETTING_COUNT {
            if let Some(section) = section_title_for(idx) {
                if idx > 0 {
                    all_lines.push(Line::from(""));
                }
                all_lines.push(Line::from(vec![
                    Span::styled(
                        format!(" ── {} ──", section),
                        Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD),
                    ),
                ]));
            }

            let is_sel = idx == selected_field;
            let (label, value, gauge_ratio, bool_on) =
                describe_setting(settings, idx, detected_cell_aspect);

            let prefix = if is_sel { " ▶ " } else { "   " };
            let label_style = if is_sel {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };

            let val_color = if is_bool_setting(idx) {
                if bool_on { Color::Green } else { Color::Red }
            } else {
                Color::Yellow
            };

            let mut spans = vec![
                Span::styled(prefix, Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{:<26}", label), label_style),
                Span::raw(" "),
            ];

            if let Some(ratio) = gauge_ratio {
                spans.push(Span::styled(
                    format!("[{}] ", format_gauge(ratio)),
                    Style::default().fg(if is_sel { Color::Cyan } else { Color::DarkGray }),
                ));
            }

            spans.push(Span::styled(
                format!("{:<12}", value),
                Style::default().fg(val_color).add_modifier(Modifier::BOLD),
            ));

            if is_sel {
                let hint = if is_bool_setting(idx) {
                    "  [Espace / ← / →]"
                } else {
                    "  [← / →]  [Backspace: Défaut]"
                };
                spans.push(Span::styled(hint, Style::default().fg(Color::DarkGray)));
            }

            all_lines.push(Line::from(spans));
        }

        let visible_rows = chunks[1].height.saturating_sub(2) as usize;
        let scroll = compute_settings_scroll(selected_field, scroll_offset, visible_rows);
        let visible_lines: Vec<Line> = all_lines.into_iter().skip(scroll).take(visible_rows).collect();

        let options_p = Paragraph::new(visible_lines)
            .block(Block::default().borders(Borders::ALL).title(" OPTIONS ").border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(options_p, chunks[1]);

        // Footer
        let footer_p = Paragraph::new(Line::from(vec![
            Span::styled(
                " [↑/↓ / Molette] Choisir  •  [←/→] Modifier  •  [Backspace] Défaut  •  [ESC / Entrée] Retour ",
                Style::default().fg(Color::Gray),
            ),
        ]))
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(footer_p, chunks[2]);
    }
}
