// src/ui/song_select_view.rs
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};
use crate::game::save::{format_score, SaveManager};
use crate::game::session::GameSettings;
use crate::map::loader::MapEntry;

pub struct SongSelectView;

impl SongSelectView {
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        frame: &mut Frame,
        maps: &[MapEntry],
        filtered_indices: &[usize],
        selected_index: usize,
        scroll_offset: usize,
        search_query: &str,
        search_active: bool,
        category_label: &str,
        saves: &SaveManager,
        settings: &GameSettings,
        cover_lines: Option<&[Line<'static>]>,
        fps: Option<u32>,
        area: Rect,
    ) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(10),   // Content (List + Preview)
                Constraint::Length(3), // Footer
            ])
            .split(area);

        // Header
        let mut header_spans = vec![
            Span::styled(
                " SÉLECTION DES MAPS ",
                Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("  {}/{} maps", filtered_indices.len(), maps.len())),
        ];
        if let Some(fps_val) = fps {
            header_spans.push(Span::styled("  •  ", Style::default().fg(Color::DarkGray)));
            header_spans.push(Span::styled(
                format!("FPS: {}", fps_val),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ));
        }
        let header_p = Paragraph::new(Line::from(header_spans))
            .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(header_p, chunks[0]);

        // Content : Liste à gauche (55%), Preview à droite (45%)
        let content_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(55),
                Constraint::Percentage(45),
            ])
            .split(chunks[1]);

        // Colonne gauche : Barre Recherche/Filtre + Liste scrollable
        let left_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(5),
            ])
            .split(content_chunks[0]);

        let search_cursor = if search_active { "_" } else { "" };
        let search_display = if search_query.is_empty() && !search_active {
            Span::styled("Appuyez sur [/] pour chercher...", Style::default().fg(Color::DarkGray))
        } else {
            Span::styled(
                format!("{}{}", search_query, search_cursor),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            )
        };

        let filter_p = Paragraph::new(Line::from(vec![
            Span::styled(" 🔍 ", Style::default().fg(Color::Cyan)),
            search_display,
            Span::styled("   [Tab] Catégorie: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!(" {} ", category_label),
                Style::default().fg(Color::Black).bg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(if search_active { Color::Cyan } else { Color::DarkGray })),
        );
        frame.render_widget(filter_p, left_chunks[0]);

        let max_visible = left_chunks[1].height.saturating_sub(2) as usize;
        let visible_maps = filtered_indices.iter().skip(scroll_offset).take(max_visible);

        let list_items: Vec<ListItem> = visible_maps
            .enumerate()
            .filter_map(|(rel_idx, &actual_idx)| {
                let entry = maps.get(actual_idx)?;
                let abs_idx = scroll_offset + rel_idx;
                let is_selected = abs_idx == selected_index;

                let diff_color = match entry.category.as_str() {
                    "Easy" => Color::Green,
                    "Medium" => Color::Yellow,
                    "Hard" => Color::LightRed,
                    "Logic" => Color::Magenta,
                    _ => Color::Cyan,
                };

                let prefix = if is_selected { "▶ " } else { "  " };
                let has_record = saves.get_record(&entry.id).is_some();
                let star = if has_record { "★ " } else { "" };

                let content = Line::from(vec![
                    Span::styled(prefix, Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                    Span::styled(star, Style::default().fg(Color::Yellow)),
                    Span::styled(format!("[{}] ", entry.category), Style::default().fg(diff_color)),
                    Span::styled(
                        entry.display_title(),
                        if is_selected {
                            Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::White)
                        },
                    ),
                ]);

                Some(ListItem::new(content))
            })
            .collect();

        let list_block = Block::default()
            .borders(Borders::ALL)
            .title(format!(
                " Morceaux ({}/{}) ",
                if filtered_indices.is_empty() { 0 } else { selected_index + 1 },
                filtered_indices.len()
            ))
            .border_style(Style::default().fg(Color::Cyan));

        let list = List::new(list_items).block(list_block);
        frame.render_widget(list, left_chunks[1]);

        // Preview panneau de droite
        let selected_entry = filtered_indices
            .get(selected_index)
            .and_then(|&idx| maps.get(idx));

        if let Some(entry) = selected_entry {
            let duration_secs = entry.length_ms / 1000;
            let mut preview_lines = vec![
                Line::from(vec![
                    Span::styled(" TITRE: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(&entry.title, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                ]),
                Line::from(vec![
                    Span::styled(" ARTISTE: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        if entry.artist.is_empty() { "Inconnu" } else { &entry.artist },
                        Style::default().fg(Color::LightBlue),
                    ),
                ]),
                Line::from(vec![
                    Span::styled(" DIFFICULTÉ: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(&entry.difficulty_name, Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
                    Span::styled("  •  CATÉGORIE: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(&entry.category, Style::default().fg(Color::Magenta)),
                ]),
                Line::from(vec![
                    Span::styled(" DURÉE: ", Style::default().fg(Color::DarkGray)),
                    Span::raw(format!("{:02}:{:02}", duration_secs / 60, duration_secs % 60)),
                    Span::styled("  •  NOTES: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(format!("{}", entry.note_count), Style::default().fg(Color::Cyan)),
                ]),
                Line::from(""),
            ];

            // Record sauvegardé (save.json)
            if let Some(rec) = saves.get_record(&entry.id) {
                preview_lines.push(Line::from(vec![
                    Span::styled(" ★ MEILLEUR RECORD ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
                ]));
                preview_lines.push(Line::from(vec![
                    Span::styled("   Score: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(format_score(rec.best_score), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                    Span::styled("  •  Combo: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(format!("{}x", rec.best_combo), Style::default().fg(Color::Cyan)),
                ]));
                preview_lines.push(Line::from(vec![
                    Span::styled("   Précision: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(format!("{:.2}%", rec.best_accuracy), Style::default().fg(Color::Green)),
                    if rec.best_score_mods.is_empty() {
                        Span::raw("")
                    } else {
                        Span::styled(format!("  [{}]", rec.best_score_mods), Style::default().fg(Color::Yellow))
                    },
                ]));
            } else {
                preview_lines.push(Line::from(vec![
                    Span::styled(" RECORD: ", Style::default().fg(Color::DarkGray)),
                    Span::styled("Aucun score enregistré", Style::default().fg(Color::DarkGray)),
                ]));
            }

            preview_lines.push(Line::from(""));
            // Modificateurs rapides
            let nf_badge = if settings.no_fail {
                Span::styled("OUI", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD))
            } else {
                Span::styled("NON", Style::default().fg(Color::DarkGray))
            };
            let gh_badge = if settings.ghost_mode {
                Span::styled("OUI", Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD))
            } else {
                Span::styled("NON", Style::default().fg(Color::DarkGray))
            };
            preview_lines.push(Line::from(vec![
                Span::styled(" ⚙ MODS RAPIDES : ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::styled("[N] NoFail: ", Style::default().fg(Color::Gray)),
                nf_badge,
                Span::styled("  [-/+] Vitesse: ", Style::default().fg(Color::Gray)),
                Span::styled(
                    format!("{:.2}x", settings.map_speed),
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                Span::styled("  [G] Ghost: ", Style::default().fg(Color::Gray)),
                gh_badge,
            ]));

            let has_cover = cover_lines.map(|c| !c.is_empty()).unwrap_or(false);

            if has_cover {
                let right_chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Length(14), // Image de Cover (12 lignes de pixels + 2 bordures)
                        Constraint::Min(8),     // Détails + Record + Mods
                    ])
                    .split(content_chunks[1]);

                if let Some(lines) = cover_lines {
                    let cover_p = Paragraph::new(lines.to_vec())
                        .alignment(ratatui::layout::Alignment::Center)
                        .block(
                            Block::default()
                                .borders(Borders::ALL)
                                .title(" JAQUETTE DE LA MAP ")
                                .border_style(Style::default().fg(Color::Cyan)),
                        );
                    frame.render_widget(cover_p, right_chunks[0]);
                }

                let preview_p = Paragraph::new(preview_lines)
                    .block(Block::default().borders(Borders::ALL).title(" DÉTAILS & RECORDS ").border_style(Style::default().fg(Color::DarkGray)));
                frame.render_widget(preview_p, right_chunks[1]);
            } else {
                let preview_p = Paragraph::new(preview_lines)
                    .block(Block::default().borders(Borders::ALL).title(" DÉTAILS & RECORDS ").border_style(Style::default().fg(Color::DarkGray)));
                frame.render_widget(preview_p, content_chunks[1]);
            }
        } else {
            let msg = if maps.is_empty() {
                "Aucune map trouvée dans maps/"
            } else {
                "Aucune map ne correspond au filtre"
            };
            let empty_p = Paragraph::new(msg)
                .block(Block::default().borders(Borders::ALL).title(" DÉTAILS ").border_style(Style::default().fg(Color::DarkGray)));
            frame.render_widget(empty_p, content_chunks[1]);
        }

        // Footer
        let footer_text = if search_active {
            " Tapez pour filtrer  •  [Entrée / ESC] Terminer la recherche "
        } else {
            " [↑/↓] Naviguer  •  [/] Chercher  •  [Tab] Catégorie  •  [N/-/+ /G] Mods  •  [Entrée] Jouer  •  [ESC] Menu "
        };
        let footer_p = Paragraph::new(Line::from(vec![
            Span::styled(footer_text, Style::default().fg(Color::Gray)),
        ]))
        .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
        frame.render_widget(footer_p, chunks[2]);
    }
}
