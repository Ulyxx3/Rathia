// src/ui/game_view.rs
use std::f64::consts::TAU;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        canvas::{Canvas, Context, Line as CLine, Rectangle},
        Block, Borders, Gauge, Paragraph,
    },
    Frame,
};
use crate::game::save::format_score;
use crate::game::session::{GameSession, GameSettings};

const NOTE_COLORS_RGB: &[(u8, u8, u8)] = &[
    (0, 220, 255),   // cyan neon
    (255, 60, 210),  // rose neon
    (100, 255, 110), // vert neon
    (255, 205, 40),  // or neon
    (200, 70, 255),  // violet neon
    (255, 95, 95),   // rouge neon
];

pub struct GameView;

pub const ARENA_P_FACTOR: f64 = 0.85;
pub const ARENA_HALF: f64 = 100.0;
pub const HALF_W: f64 = ARENA_HALF;
pub const HALF_H: f64 = ARENA_HALF;
pub const DEFAULT_CELL_ASPECT: f64 = 2.0;

/// Détecte le ratio hauteur/largeur d'une cellule terminal en pixels via `crossterm::terminal::window_size()`.
pub fn detect_terminal_cell_aspect() -> Option<f64> {
    let ws = crossterm::terminal::window_size().ok()?;
    if ws.width > 0 && ws.height > 0 && ws.columns > 0 && ws.rows > 0 {
        let cell_w = ws.width as f64 / ws.columns as f64;
        let cell_h = ws.height as f64 / ws.rows as f64;
        let ratio = cell_h / cell_w;
        if ratio.is_finite() && (0.5..=4.0).contains(&ratio) {
            return Some(ratio);
        }
    }
    None
}

/// Résout le ratio de cellule effectif (réglage manuel ou auto-détection avec repli à 2.0).
#[inline]
pub fn resolve_cell_aspect(setting: f32, detected: Option<f64>) -> f64 {
    if setting > 0.0 && setting.is_finite() {
        (setting as f64).clamp(1.0, 3.0)
    } else {
        detected.unwrap_or(DEFAULT_CELL_ASPECT)
    }
}

/// Calcule le rectangle intérieur du Canvas central à partir de la zone totale du terminal.
pub fn canvas_inner_rect(terminal_area: Rect) -> Rect {
    let main_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(12),
            Constraint::Length(3),
        ])
        .split(terminal_area);

    let arena_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(16),
            Constraint::Min(20),
            Constraint::Length(20),
        ])
        .split(main_chunks[1]);

    Block::default().borders(Borders::ALL).inner(arena_chunks[1])
}

/// Calcule des bornes isotropes `(bound_x, bound_y)` pour que le carré monde reste visuellement 1:1.
pub fn compute_canvas_bounds(
    inner_w: u16,
    inner_h: u16,
    parallax_strength: f32,
    cell_aspect: f64,
) -> (f64, f64) {
    let p = effective_p_factor(parallax_strength);
    let base_bound = ARENA_HALF / p;
    let aspect = if cell_aspect.is_finite() && cell_aspect > 0.0 {
        cell_aspect
    } else {
        DEFAULT_CELL_ASPECT
    };
    let phys_ratio = (inner_w.max(1) as f64) / ((inner_h.max(1) as f64) * aspect);
    if phys_ratio >= 1.0 {
        (base_bound * phys_ratio, base_bound)
    } else {
        (base_bound, base_bound / phys_ratio)
    }
}

/// Convertit une position souris terminal `(col, row)` en coordonnées normalisées `[-1, 1]` cohérentes avec le rendu 3D.
pub fn mouse_to_normalized(
    col: u16,
    row: u16,
    terminal_area: Rect,
    parallax_strength: f32,
    sensitivity: f32,
    cell_aspect: f64,
) -> (f32, f32) {
    let inner = canvas_inner_rect(terminal_area);
    let (bound_x, bound_y) =
        compute_canvas_bounds(inner.width, inner.height, parallax_strength, cell_aspect);

    let rel_x = ((col as f64 + 0.5) - inner.x as f64) / (inner.width.max(1) as f64);
    let rel_y = ((row as f64 + 0.5) - inner.y as f64) / (inner.height.max(1) as f64);

    let canvas_x = (rel_x - 0.5) * 2.0 * bound_x;
    let canvas_y = (0.5 - rel_y) * 2.0 * bound_y;

    let cam_ratio = (parallax_strength.clamp(0.0, 1.0) as f64) / 1.5;
    let parallax_scale = (1.0 - cam_ratio).max(0.1);

    let norm_x = (canvas_x / (HALF_W * parallax_scale)) * (sensitivity as f64);
    let norm_y = (canvas_y / (HALF_H * parallax_scale)) * (sensitivity as f64);

    (norm_x as f32, norm_y as f32)
}

/// Calcule le facteur de marge effectif du Canvas pour garder le cadre et la barre HP 3D
/// entièrement visibles même lorsque `parallax_strength` est élevé.
#[inline]
pub fn effective_p_factor(parallax_strength: f32) -> f64 {
    let cam_ratio = (parallax_strength.clamp(0.0, 1.0) as f64) / 1.5;
    let max_ext = 1.09 + cam_ratio;
    (1.0 / (max_ext + 0.05)).min(ARENA_P_FACTOR)
}

/// Projette une coordonnée normalisée `(gx, gy)` à la profondeur `depth` avec parallaxe caméra.
#[inline]
pub fn project_3d(gx: f64, gy: f64, depth: f64, cam_x: f64, cam_y: f64) -> (f64, f64) {
    let scale = (1.0 / (1.0 + depth.max(-4.0) * 0.08)).clamp(0.05, 1.5);
    ((gx * HALF_W - cam_x) * scale, (gy * HALF_H - cam_y) * scale)
}

/// Calcule l'opacité d'une note [0.0, 1.0] selon fade-in, ghost mode, fade-out et pushback (Rusthia).
pub fn compute_note_alpha(depth: f64, time_diff_ms: f64, settings: &GameSettings) -> f32 {
    let ad = settings.approach_distance.max(1.0) as f64;
    let mut alpha = if settings.fade_in <= 0.01 {
        1.0
    } else {
        ((1.0 - depth / ad) / (settings.fade_in as f64 / 100.0)).clamp(0.0, 1.0) as f32
    };

    if settings.ghost_mode {
        alpha -= ((ad - depth) / (ad / 2.0)).min(1.0) as f32;
    } else if settings.fade_out > 0.0 {
        let hwd = settings.hit_window_depth() as f64;
        let fos = settings.fade_out as f64 / 10.0;
        let denom = (ad * fos + hwd).max(0.001);
        alpha *= ((depth + hwd) / denom).min(1.0) as f32;
    }

    if !settings.pushback && time_diff_ms <= 0.0 {
        alpha = 0.0;
    }

    (alpha * settings.note_opacity).clamp(0.0, 1.0)
}

#[inline]
fn scale_rgb(rgb: (u8, u8, u8), alpha: f32) -> Color {
    let a = alpha.clamp(0.0, 1.0);
    Color::Rgb(
        ((rgb.0 as f32) * a).round() as u8,
        ((rgb.1 as f32) * a).round() as u8,
        ((rgb.2 as f32) * a).round() as u8,
    )
}

fn draw_projected_quad(
    ctx: &mut Context<'_>,
    corners: [(f64, f64); 4],
    color: Color,
) {
    for i in 0..4 {
        let (x1, y1) = corners[i];
        let (x2, y2) = corners[(i + 1) % 4];
        ctx.draw(&CLine { x1, y1, x2, y2, color });
    }
}

fn draw_note_shape(
    ctx: &mut Context<'_>,
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
    shape: u8,
    color: Color,
    inner_color: Option<Color>,
) {
    match shape {
        0 => {
            // Carré
            ctx.draw(&Rectangle {
                x: cx - w / 2.0,
                y: cy - h / 2.0,
                width: w,
                height: h,
                color,
            });
            if let Some(ic) = inner_color {
                let iw = w * 0.7;
                let ih = h * 0.7;
                ctx.draw(&Rectangle {
                    x: cx - iw / 2.0,
                    y: cy - ih / 2.0,
                    width: iw,
                    height: ih,
                    color: ic,
                });
            }
        }
        1 => {
            // Squircle (|x|^4 + |y|^4 = 1)
            draw_superellipse(ctx, cx, cy, w / 2.0, h / 2.0, true, color);
            if let Some(ic) = inner_color {
                draw_superellipse(ctx, cx, cy, w * 0.35, h * 0.35, true, ic);
            }
        }
        _ => {
            // Cercle / ellipse compensée terminal
            draw_superellipse(ctx, cx, cy, w / 2.0, h / 2.0, false, color);
            if let Some(ic) = inner_color {
                draw_superellipse(ctx, cx, cy, w * 0.35, h * 0.35, false, ic);
            }
        }
    }
}

fn draw_superellipse(
    ctx: &mut Context<'_>,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    squircle: bool,
    color: Color,
) {
    const SEGMENTS: usize = 16;
    let mut prev: Option<(f64, f64)> = None;
    let mut first: Option<(f64, f64)> = None;

    for i in 0..SEGMENTS {
        let theta = (i as f64 / SEGMENTS as f64) * TAU;
        let cos_t = theta.cos();
        let sin_t = theta.sin();
        let (ux, uy) = if squircle {
            (cos_t.signum() * cos_t.abs().sqrt(), sin_t.signum() * sin_t.abs().sqrt())
        } else {
            (cos_t, sin_t)
        };
        let pt = (cx + rx * ux, cy + ry * uy);
        if let Some((x1, y1)) = prev {
            ctx.draw(&CLine { x1, y1, x2: pt.0, y2: pt.1, color });
        } else {
            first = Some(pt);
        }
        prev = Some(pt);
    }

    if let (Some((x1, y1)), Some((x2, y2))) = (prev, first) {
        ctx.draw(&CLine { x1, y1, x2, y2, color });
    }
}

impl GameView {
    pub fn render(
        frame: &mut Frame,
        session: &GameSession,
        fps: Option<u32>,
        cell_aspect: f64,
        area: Rect,
    ) {
        // Layout principal : Header (3 lignes), Zone de jeu centrale, Footer HUD (3 lignes)
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(12),
                Constraint::Length(3),
            ])
            .split(area);

        Self::render_header(frame, session, main_chunks[0]);
        Self::render_arena(frame, session, cell_aspect, main_chunks[1]);
        Self::render_footer(frame, session, fps, main_chunks[2]);
    }

    fn render_header(frame: &mut Frame, session: &GameSession, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(55),
                Constraint::Percentage(45),
            ])
            .split(area);

        let diff_color = match session.map.difficulty {
            1 => Color::Green,
            2 => Color::Yellow,
            3 => Color::LightRed,
            4 => Color::Red,
            5 => Color::Magenta,
            _ => Color::Cyan,
        };

        let mut title_spans = vec![
            Span::styled(" ♫ ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::styled(session.map.pretty_title(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::raw("  "),
            Span::styled(
                format!("[{}]", session.map.difficulty_label()),
                Style::default().fg(diff_color).add_modifier(Modifier::BOLD),
            ),
        ];

        if !session.mods_label.is_empty() {
            title_spans.push(Span::raw("  "));
            title_spans.push(Span::styled(
                format!("[{}]", session.mods_label),
                Style::default().fg(Color::LightYellow).add_modifier(Modifier::BOLD),
            ));
        }

        let title_p = Paragraph::new(Line::from(title_spans))
            .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(title_p, chunks[0]);

        // Progression de la chanson
        let total_secs = session.map.length_ms as f64 / 1000.0;
        let current_secs = (session.progress_ms / 1000.0).max(0.0).min(total_secs);
        let progress_ratio = if total_secs > 0.0 {
            (current_secs / total_secs).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let time_label = format!(
            "{:02}:{:02} / {:02}:{:02}",
            (current_secs as u32) / 60,
            (current_secs as u32) % 60,
            (total_secs as u32) / 60,
            (total_secs as u32) % 60,
        );

        let progress_gauge = Gauge::default()
            .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)))
            .gauge_style(Style::default().fg(Color::Cyan).bg(Color::Black))
            .ratio(progress_ratio)
            .label(time_label);

        frame.render_widget(progress_gauge, chunks[1]);
    }

    fn render_arena(frame: &mut Frame, session: &GameSession, cell_aspect: f64, area: Rect) {
        let arena_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(16),
                Constraint::Min(20),
                Constraint::Length(20),
            ])
            .split(area);

        Self::render_left_sidebar(frame, session, arena_chunks[0]);
        Self::render_3d_canvas(frame, session, cell_aspect, arena_chunks[1]);
        Self::render_right_sidebar(frame, session, arena_chunks[2]);
    }

    fn render_left_sidebar(frame: &mut Frame, session: &GameSession, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(6),
                Constraint::Min(4),
            ])
            .split(area);

        // Barre de vie (Health)
        let health_ratio = (session.health / 100.0).clamp(0.0, 1.0);
        let health_color = if session.health > 50.0 {
            Color::Green
        } else if session.health > 25.0 {
            Color::Yellow
        } else {
            Color::Red
        };

        let hp_title = if session.failed && session.no_fail_active {
            " HP (NF) "
        } else {
            " HP "
        };

        let health_block = Block::default()
            .borders(Borders::ALL)
            .title(hp_title)
            .border_style(Style::default().fg(health_color));

        let hp_gauge = Gauge::default()
            .block(health_block)
            .gauge_style(Style::default().fg(health_color).bg(Color::Black))
            .ratio(health_ratio)
            .label(format!("{:.0}%", session.health));

        frame.render_widget(hp_gauge, chunks[0]);

        // Combo
        let combo_color = if session.combo >= 100 {
            Color::Magenta
        } else if session.combo >= 50 {
            Color::Yellow
        } else if session.combo >= 20 {
            Color::Cyan
        } else {
            Color::White
        };

        let combo_lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(
                    format!(" {}", session.combo),
                    Style::default().fg(combo_color).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled(" COMBO", Style::default().fg(Color::DarkGray)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::raw(" Max: "),
                Span::styled(format!("{}", session.best_combo), Style::default().fg(Color::Gray)),
            ]),
        ];

        let combo_p = Paragraph::new(combo_lines)
            .block(Block::default().borders(Borders::ALL).title(" STREAK ").border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(combo_p, chunks[1]);
    }

    fn render_right_sidebar(frame: &mut Frame, session: &GameSession, area: Rect) {
        let rank = session.rank();
        let rank_color = match rank {
            "SS" => Color::Magenta,
            "S" => Color::Yellow,
            "A" => Color::Green,
            "B" => Color::Cyan,
            "C" => Color::LightYellow,
            _ => Color::Red,
        };

        let delta_str = match session.last_hit_delta_ms {
            Some(d) => format!(" {:+.0}ms", d),
            None => " --".to_string(),
        };

        let mut lines = vec![
            Line::from(Span::styled(" SCORE", Style::default().fg(Color::DarkGray))),
            Line::from(Span::styled(
                format!(" {}", format_score(session.score)),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(" ACCURACY", Style::default().fg(Color::DarkGray))),
            Line::from(Span::styled(
                format!(" {:.2}%", session.accuracy()),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(vec![
                Span::raw(" RANK: "),
                Span::styled(format!(" {} ", rank), Style::default().fg(rank_color).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled(" ✓ Hit:  ", Style::default().fg(Color::Green)),
                Span::raw(format!("{}", session.hits)),
            ]),
            Line::from(vec![
                Span::styled(" ✗ Miss: ", Style::default().fg(Color::Red)),
                Span::raw(format!("{}", session.misses)),
            ]),
            Line::from(vec![
                Span::styled(" Δ Time:", Style::default().fg(Color::DarkGray)),
                Span::styled(delta_str, Style::default().fg(Color::Gray)),
            ]),
        ];

        if !session.mods_label.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!(" {}", session.mods_label),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )));
        }

        let stats_p = Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL).title(" STATS ").border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(stats_p, area);
    }

    fn render_3d_canvas(frame: &mut Frame, session: &GameSession, cell_aspect: f64, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Rathia • Tunnel 3D (Hover with Mouse) ")
            .border_style(Style::default().fg(Color::Cyan));
        let inner = block.inner(area);

        let (bound_x, bound_y) = compute_canvas_bounds(
            inner.width,
            inner.height,
            session.settings.parallax_strength,
            cell_aspect,
        );

        let cam_ratio = (session.settings.parallax_strength.clamp(0.0, 1.0) as f64) / 1.5;
        let cam_x = (session.cursor_x as f64) * cam_ratio * HALF_W;
        let cam_y = (session.cursor_y as f64) * cam_ratio * HALF_H;

        let canvas = Canvas::default()
            .block(block)
            .marker(Marker::Braille)
            .x_bounds([-bound_x, bound_x])
            .y_bounds([-bound_y, bound_y])
            .paint(|ctx| {
                let max_depth = session.settings.approach_distance.max(1.0) as f64;
                let progress = session.progress_ms;
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

                // 1. Cadre avant (plan de frappe Z=0) projeté avec parallaxe
                let front_corners = corners.map(|(gx, gy)| project_3d(gx, gy, 0.0, cam_x, cam_y));
                draw_projected_quad(ctx, front_corners, Color::Rgb(45, 140, 245));

                // 2. Cadre de fond (Z = approach_distance) et 4 lignes de fuite
                let back_corners = corners.map(|(gx, gy)| project_3d(gx, gy, max_depth, cam_x, cam_y));
                let tunnel_edge_color = Color::Rgb(30, 48, 82);
                draw_projected_quad(ctx, back_corners, tunnel_edge_color);

                for i in 0..4 {
                    ctx.draw(&CLine {
                        x1: front_corners[i].0,
                        y1: front_corners[i].1,
                        x2: back_corners[i].0,
                        y2: back_corners[i].1,
                        color: tunnel_edge_color,
                    });
                }

                // 3. Anneaux de tunnel animés en profondeur
                let ring_speed = session.settings.approach_rate as f64 * 0.35;
                let scroll_offset = (progress / 1000.0) * ring_speed;
                for ring_idx in 0..3 {
                    let base = (ring_idx as f64) * (max_depth / 3.0);
                    let ring_depth = (base - scroll_offset).rem_euclid(max_depth);
                    let fade = (1.0 - ring_depth / max_depth).clamp(0.15, 0.9) as f32;
                    let ring_color = scale_rgb((36, 56, 105), fade);
                    let ring_corners = corners.map(|(gx, gy)| project_3d(gx, gy, ring_depth, cam_x, cam_y));
                    draw_projected_quad(ctx, ring_corners, ring_color);
                }

                // 4. Barre de santé 3D sous le cadre (HealthBar3d de Rusthia)
                let h = (session.health / 100.0).clamp(0.0, 1.0);
                let track_l = project_3d(-1.0, -1.07, 0.0, cam_x, cam_y);
                let track_r = project_3d(1.0, -1.07, 0.0, cam_x, cam_y);
                ctx.draw(&CLine {
                    x1: track_l.0,
                    y1: track_l.1,
                    x2: track_r.0,
                    y2: track_r.1,
                    color: Color::Rgb(28, 32, 48),
                });
                if h > 0.005 {
                    let (r, g, b) = if h > 0.5 {
                        (((1.0 - h) * 2.0 * 255.0) as u8, 255, 55)
                    } else {
                        (255, (h * 2.0 * 255.0) as u8, 30)
                    };
                    let hp_color = Color::Rgb(r, g, b);
                    for gy in [-1.062, -1.078] {
                        let p1 = project_3d(-h, gy, 0.0, cam_x, cam_y);
                        let p2 = project_3d(h, gy, 0.0, cam_x, cam_y);
                        ctx.draw(&CLine {
                            x1: p1.0,
                            y1: p1.1,
                            x2: p2.0,
                            y2: p2.1,
                            color: hp_color,
                        });
                    }
                }

                // 5. Compte à rebours pré-jeu
                if progress < 0.0 {
                    let countdown = (session.pregame_ms / 1000.0).ceil().max(1.0) as u32;
                    let (cx, cy) = project_3d(0.0, 0.0, 0.0, cam_x, cam_y);
                    let cd_size = 15.0;
                    ctx.draw(&Rectangle {
                        x: cx - cd_size,
                        y: cy - cd_size,
                        width: cd_size * 2.0,
                        height: cd_size * 2.0,
                        color: Color::Yellow,
                    });
                    ctx.print(cx, cy, format!(" GET READY: {} ", countdown));
                }

                // 6. Notes (triées du plus loin au plus proche)
                let at = session.approach_time_secs() as f64;
                let speed = session.speed as f64;
                let min_depth = if session.settings.pushback {
                    -(session.settings.hit_window_depth() as f64 + 1.0)
                } else {
                    -1.0
                };

                let mut visible_notes = Vec::new();
                for note in session.notes.iter() {
                    if note.is_hit || note.is_missed {
                        continue;
                    }
                    let time_diff = note.millisecond as f64 - progress;
                    let depth = (time_diff / (1000.0 * at)) * max_depth / speed;
                    if depth >= min_depth && depth <= max_depth {
                        visible_notes.push((note, depth, time_diff));
                    }
                }
                visible_notes.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

                for (note, depth, time_diff) in visible_notes {
                    let alpha = compute_note_alpha(depth, time_diff, &session.settings);
                    if alpha < 0.04 {
                        continue;
                    }

                    let scale = (1.0 / (1.0 + depth.max(-4.0) * 0.08)).clamp(0.05, 1.5);
                    let (proj_x, proj_y) = project_3d(note.x as f64, note.y as f64, depth, cam_x, cam_y);

                    let note_size = ((session.settings.note_size as f64) * 150.0 * scale).max(4.0);

                    let base_rgb = NOTE_COLORS_RGB[note.index % NOTE_COLORS_RGB.len()];
                    let in_hit_window = (time_diff.abs() / speed) <= session.settings.hit_window_ms;

                    let draw_rgb = if in_hit_window {
                        (
                            (base_rgb.0 as f32 * 0.3 + 255.0 * 0.7) as u8,
                            (base_rgb.1 as f32 * 0.3 + 255.0 * 0.7) as u8,
                            (base_rgb.2 as f32 * 0.3 + 255.0 * 0.7) as u8,
                        )
                    } else {
                        base_rgb
                    };

                    let outer_color = scale_rgb(draw_rgb, alpha);
                    let inner_color = if depth < 12.0 {
                        Some(scale_rgb(base_rgb, alpha))
                    } else {
                        None
                    };

                    draw_note_shape(
                        ctx,
                        proj_x,
                        proj_y,
                        note_size,
                        note_size,
                        session.settings.note_shape,
                        outer_color,
                        inner_color,
                    );
                }

                // 7. Curseur joueur projeté sur le plan Z=0 (superposition exacte avec les notes à depth=0)
                let (cur_x, cur_y) = project_3d(session.cursor_x as f64, session.cursor_y as f64, 0.0, cam_x, cam_y);
                let cur_size = ((session.settings.cursor_size as f64) * 115.0).max(4.0);

                ctx.draw(&Rectangle {
                    x: cur_x - cur_size / 2.0,
                    y: cur_y - cur_size / 2.0,
                    width: cur_size,
                    height: cur_size,
                    color: Color::White,
                });
            });

        frame.render_widget(canvas, area);
    }

    fn render_footer(frame: &mut Frame, session: &GameSession, fps: Option<u32>, area: Rect) {
        let help_text = if session.paused {
            " [P / ESC] Reprendre  •  [R] Recommencer  •  [Q] Menu "
        } else {
            " [Souris] Viser  •  [P / ESC] Pause  •  [R] Restart  •  [Q] Quitter "
        };

        let mut spans = vec![
            Span::styled(" RATHIA ", Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(help_text, Style::default().fg(Color::Gray)),
        ];

        if let Some(fps_val) = fps {
            spans.push(Span::styled("  •  ", Style::default().fg(Color::DarkGray)));
            spans.push(Span::styled(
                format!("FPS: {}", fps_val),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ));
        }

        let footer_p = Paragraph::new(Line::from(spans))
            .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));

        frame.render_widget(footer_p, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallax_cursor_and_note_overlap_exactly_at_hit_plane() {
        let cam_x = 0.75 * (0.30 / 1.5) * HALF_W;
        let cam_y = -0.5 * (0.30 / 1.5) * HALF_H;

        let note_proj = project_3d(0.75, -0.5, 0.0, cam_x, cam_y);
        let cursor_proj = project_3d(0.75, -0.5, 0.0, cam_x, cam_y);
        assert!((note_proj.0 - cursor_proj.0).abs() < 1e-9);
        assert!((note_proj.1 - cursor_proj.1).abs() < 1e-9);

        // À profondeur > 0, le décalage parallaxe est réduit par `scale`
        let far_origin = project_3d(0.0, 0.0, 20.0, cam_x, cam_y);
        let front_origin = project_3d(0.0, 0.0, 0.0, cam_x, cam_y);
        assert!(far_origin.0.abs() < front_origin.0.abs());
    }

    #[test]
    fn compute_note_alpha_handles_fade_ghost_and_pushback() {
        let mut s = GameSettings::default();
        s.fade_in = 50.0;
        s.approach_distance = 30.0;

        // Tout au fond -> alpha = 0
        assert!((compute_note_alpha(30.0, 500.0, &s) - 0.0).abs() < 1e-6);
        // À mi-chemin (depth=15, fade_in=50%) -> alpha = 1
        assert!((compute_note_alpha(15.0, 250.0, &s) - 1.0).abs() < 1e-6);
        // Passée sans pushback -> alpha = 0
        assert_eq!(compute_note_alpha(-0.5, -10.0, &s), 0.0);

        // Passée avec pushback -> reste visible
        s.pushback = true;
        assert!(compute_note_alpha(-0.5, -10.0, &s) > 0.5);

        // Ghost mode -> disparaît à l'approche du plan de frappe (depth <= ad/2)
        s.pushback = false;
        s.ghost_mode = true;
        assert_eq!(compute_note_alpha(5.0, 100.0, &s), 0.0);
    }

    #[test]
    fn square_bounds_preserve_physical_aspect_ratio() {
        let cases = [
            (120u16, 30u16, 2.0f64), // large
            (30u16, 40u16, 2.0f64),  // étroit
            (60u16, 30u16, 2.0f64),  // carré
            (100u16, 35u16, 1.8f64),
            (100u16, 35u16, 2.2f64),
        ];

        for &(w, h, aspect) in &cases {
            let parallax = 0.25f32;
            let (bx, by) = compute_canvas_bounds(w, h, parallax, aspect);
            let phys_ratio = (w as f64) / ((h as f64) * aspect);
            assert!(
                ((bx / by) - phys_ratio).abs() < 1e-9,
                "w={w} h={h} aspect={aspect}: bx/by={} != phys_ratio={phys_ratio}",
                bx / by
            );
            let expected_base = ARENA_HALF / effective_p_factor(parallax);
            assert!((bx.min(by) - expected_base).abs() < 1e-9);
        }
    }

    #[test]
    fn mouse_mapping_matches_projected_square_corners_and_center() {
        let areas = [Rect::new(0, 0, 180, 40), Rect::new(0, 0, 70, 50)];
        let cell_aspect = 2.0;

        for area in areas {
            let inner = canvas_inner_rect(area);
            for parallax in [0.0f32, 0.35f32] {
                let (bx, by) = compute_canvas_bounds(inner.width, inner.height, parallax, cell_aspect);
                let cam_ratio = (parallax as f64) / 1.5;

                for &(tx, ty) in &[(0.0f64, 0.0f64), (1.0, 1.0), (-1.0, 0.5)] {
                    let cam_x = tx * cam_ratio * HALF_W;
                    let cam_y = ty * cam_ratio * HALF_H;
                    let (px, py) = project_3d(tx, ty, 0.0, cam_x, cam_y);

                    let rel_x = (px / (2.0 * bx)) + 0.5;
                    let rel_y = 0.5 - (py / (2.0 * by));

                    let col = (inner.x as f64 + rel_x * inner.width as f64).floor() as u16;
                    let row = (inner.y as f64 + rel_y * inner.height as f64).floor() as u16;

                    let (nx, ny) =
                        mouse_to_normalized(col, row, area, parallax, 1.0, cell_aspect);

                    let tol_x = (2.0 * bx) / (inner.width as f64 * HALF_W * (1.0 - cam_ratio));
                    let tol_y = (2.0 * by) / (inner.height as f64 * HALF_H * (1.0 - cam_ratio));
                    assert!(
                        (nx as f64 - tx).abs() <= tol_x + 1e-6,
                        "area={area:?} p={parallax} target=({tx},{ty}) got nx={nx} tol={tol_x}"
                    );
                    assert!(
                        (ny as f64 - ty).abs() <= tol_y + 1e-6,
                        "area={area:?} p={parallax} target=({tx},{ty}) got ny={ny} tol={tol_y}"
                    );
                }
            }
        }
    }
}
