use crate::model::{SquadReport, SquadStrat, SquadZoneCluster};
use crate::theme::{
    self, ACCENT_GOLD, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND,
};
use crate::ui::radar_view::{self, MapProjector};
use crate::ui::{UiAction, UiContext, UiState};
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Grid, Layout, Margin,
    Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::BTreeMap;

const COMPETITIVE_MAPS: &[&str] = &[
    "de_mirage",
    "de_inferno",
    "de_dust2",
    "de_ancient",
    "de_anubis",
    "de_nuke",
    "de_overpass",
    "de_vertigo",
    "de_train",
];

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // 1. Build Squad Panel
    render_build_squad_panel(ui, state, uctx, actions);
    ui.add_space(10.0);

    if uctx.squad_reports.is_empty() {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::ui_text(
                "Henüz oluşturulmuş takım raporu yok. Yukarıdan harita ve en fazla 5 takım arkadaşı seçip 'Takım Raporu Oluştur' butonuna tıklayın.",
                12.5,
                TEXT_SECONDARY,
            ));
        });
        return;
    }

    // 2. Squad Report Selector Tabs
    let active_report = state
        .squad
        .selected_squad_id
        .as_deref()
        .and_then(|id| uctx.squad_reports.iter().find(|r| r.id == id))
        .unwrap_or(&uctx.squad_reports[0]);
    if state.squad.selected_squad_id.as_deref() != Some(active_report.id.as_str()) {
        state.squad.selected_squad_id = Some(active_report.id.clone());
    }

    if uctx.squad_reports.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for r in uctx.squad_reports {
                let lbl = format!("{} ({})", r.name, crate::ui::display_map_name(&r.map_name));
                if theme::tab_chip(ui, &lbl, r.id == active_report.id).clicked() {
                    state.squad.selected_squad_id = Some(r.id.clone());
                    state.squad.active_strat_id = None;
                }
            }
        });
        ui.add_space(8.0);
    }

    render_squad_report(ui, state, active_report, uctx.last_feedback_log, actions);
}

fn render_build_squad_panel(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Takım Koçu Raporu Oluştur",
            Some("En fazla 5 oyuncu seçin · Rol dağılımı, trade sinerjisi ve T-planları"),
        );
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Takım Adı:", 12.0, TEXT_SECONDARY));
            ui.add(
                egui::TextEdit::singleline(&mut state.squad.squad_name)
                    .hint_text("Ana Kadro")
                    .desired_width(160.0),
            );

            ui.add_space(8.0);
            ui.label(theme::ui_text("Harita:", 12.0, TEXT_SECONDARY));
            ComboBox::from_id_salt("squad_map_combo")
                .width(135.0)
                .selected_text(crate::ui::display_map_name(&state.squad.map_name))
                .show_ui(ui, |ui| {
                    for &m in COMPETITIVE_MAPS {
                        if ui
                            .selectable_label(
                                state.squad.map_name == m,
                                crate::ui::display_map_name(m),
                            )
                            .clicked()
                        {
                            state.squad.map_name = m.to_owned();
                        }
                    }
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_build = !state.squad.selected_members.is_empty();
                let btn = ui.add_enabled(
                    can_build,
                    egui::Button::new(theme::ui_text("Takım Raporu Oluştur", 12.0, ACCENT_GOLD).strong())
                        .fill(theme::with_alpha(ACCENT_GOLD, 24))
                        .stroke(Stroke::new(1.0, with_alpha_gold(can_build)))
                        .corner_radius(CornerRadius::same(4)),
                );
                if btn.clicked() {
                    let match_ids = if state.squad.selected_matches.is_empty() {
                        let map_matches: Vec<String> = uctx
                            .matches
                            .iter()
                            .filter(|m| m.map_name == state.squad.map_name)
                            .map(|m| m.id.clone())
                            .collect();
                        if map_matches.is_empty() {
                            uctx.matches.iter().take(5).map(|m| m.id.clone()).collect()
                        } else {
                            map_matches
                        }
                    } else {
                        state.squad.selected_matches.clone()
                    };
                    let name = if state.squad.squad_name.trim().is_empty() {
                        "Takım".to_owned()
                    } else {
                        state.squad.squad_name.trim().to_owned()
                    };
                    actions.push(UiAction::BuildSquad {
                        name,
                        map_name: state.squad.map_name.clone(),
                        member_ids: state.squad.selected_members.clone(),
                        match_ids,
                    });
                }
            });
        });

        ui.add_space(8.0);

        // Candidate teammates collected from selected_match, settings, and existing squad reports
        let mut candidates: BTreeMap<String, String> = BTreeMap::new();
        if !uctx.settings.player_steam_id.is_empty() {
            let nm = if uctx.settings.player_name.is_empty() {
                "Ben".to_owned()
            } else {
                uctx.settings.player_name.clone()
            };
            candidates.insert(uctx.settings.player_steam_id.clone(), nm);
        }
        if let Some(m) = uctx.selected_match {
            for p in &m.players {
                candidates.insert(p.steam_id.clone(), p.name.clone());
            }
        }
        for sr in uctx.squad_reports {
            for mem in &sr.members {
                candidates.insert(mem.steam_id.clone(), mem.name.clone());
            }
        }

        if candidates.is_empty() {
            ui.label(theme::ui_text(
                "Oyuncu listesi için Maç Analizi'nden en az bir maç açın.",
                12.0,
                TEXT_DIM,
            ));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::ui_text(
                    format!(
                        "Oyuncular ({}/5):",
                        state.squad.selected_members.len()
                    ),
                    11.5,
                    TEXT_SECONDARY,
                ));
                for (sid, name) in &candidates {
                    let selected = state.squad.selected_members.iter().any(|x| x == sid);
                    let disabled = !selected && state.squad.selected_members.len() >= 5;
                    let resp = ui.add_enabled(
                        !disabled,
                        egui::Button::new(theme::ui_text(
                            name,
                            11.5,
                            if selected { ACCENT_GOLD } else { TEXT_PRIMARY },
                        ))
                        .fill(if selected {
                            theme::with_alpha(ACCENT_GOLD, 24)
                        } else {
                            BG_WELL
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if selected { ACCENT_GOLD } else { BORDER },
                        ))
                        .corner_radius(CornerRadius::same(4)),
                    );
                    if resp.clicked() {
                        if selected {
                            state.squad.selected_members.retain(|x| x != sid);
                        } else if state.squad.selected_members.len() < 5 {
                            state.squad.selected_members.push(sid.clone());
                        }
                    }
                }
            });
        }
    });
}

fn with_alpha_gold(enabled: bool) -> Color32 {
    if enabled {
        theme::with_alpha(ACCENT_GOLD, 160)
    } else {
        BORDER
    }
}

fn render_squad_report(
    ui: &mut Ui,
    state: &mut UiState,
    report: &SquadReport,
    feedback_log: &[(u16, String, bool)],
    actions: &mut Vec<UiAction>,
) {
    // 1. Report Summary Banner
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text(&report.name, 15.0, TEXT_PRIMARY).strong());
            theme::badge(
                ui,
                &crate::ui::display_map_name(&report.map_name),
                ACCENT_GOLD,
                theme::with_alpha(ACCENT_GOLD, 24),
            );
            theme::mono_badge(
                ui,
                &format!("{} maç analiz", report.match_ids.len()),
                TEXT_SECONDARY,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("CT Gal% {:.0}%", report.ct_win_rate),
                CT_BLUE,
                theme::with_alpha(CT_BLUE, 22),
            );
            theme::mono_badge(
                ui,
                &format!("T Gal% {:.0}%", report.t_win_rate),
                T_SAND,
                theme::with_alpha(T_SAND, 22),
            );
        });
        if !report.notes.is_empty() {
            ui.add_space(4.0);
            ui.label(theme::ui_text(&report.notes, 12.0, TEXT_SECONDARY));
        }
    });

    ui.add_space(10.0);

    // 2. Member Role Cards — crisp 3-column wrapped grid with vertical strength badges
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Kadro Rolleri ve Bireysel Profil", None);
        ui.add_space(8.0);

        let cols = if ui.available_width() >= 900.0 { 3 } else { 2 };
        for chunk in report.members.chunks(cols) {
            theme::equal_row(ui, chunk, 10.0, |ui, _, m, col_w| {
                Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let inner_w = (col_w - 22.0).max(120.0);
                        ui.set_width(inner_w);
                        ui.set_max_width(inner_w);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(theme::ui_text(&m.name, 13.0, TEXT_PRIMARY).strong())
                                    .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                theme::badge(
                                    ui,
                                    m.recommended_role.label_tr(),
                                    ACCENT_GOLD,
                                    theme::with_alpha(ACCENT_GOLD, 24),
                                );
                            });
                        });
                        ui.add_space(5.0);
                        ui.label(theme::mono_text(
                            format!(
                                "Rating {:.2}  |  ADR {:.1}  |  KAST {:.0}%",
                                m.avg_rating, m.avg_adr, m.avg_kast
                            ),
                            11.0,
                            theme::rating_color(m.avg_rating),
                        ));
                        ui.label(theme::mono_text(
                            format!(
                                "Açılış {:.0}% · Trade {:.0}% · AWP {:.0}%",
                                m.opening_attempt_pct, m.trade_kill_pct, m.awp_kill_share
                            ),
                            10.5,
                            TEXT_SECONDARY,
                        ));
                        if !m.strengths.is_empty() {
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                for s in m.strengths.iter().take(3) {
                                    ui.add(
                                        egui::Label::new(
                                            theme::ui_text(format!("+ {s}"), 10.5, GOOD),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                        }
                    });
            });
            ui.add_space(8.0);
        }
    });

    ui.add_space(10.0);

    // 3. Two-Column Section: strict bounded split
    let total_w = ui.available_width();
    if total_w >= 880.0 {
        theme::split_2_seq(ui, 0.55, 12.0, |left_ui, right_ui| {
            render_strat_picker(left_ui, state, report, feedback_log, actions);
            left_ui.add_space(10.0);
            render_synergy_matrix(left_ui, report);
            let rw = right_ui.available_width();
            render_squad_radar_card(right_ui, state, report, rw);
        });
    } else {
        render_strat_picker(ui, state, report, feedback_log, actions);
        ui.add_space(10.0);
        render_squad_radar_card(ui, state, report, total_w);
        ui.add_space(10.0);
        render_synergy_matrix(ui, report);
    }
}

fn render_strat_picker(
    ui: &mut Ui,
    state: &mut UiState,
    report: &SquadReport,
    feedback_log: &[(u16, String, bool)],
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::section_header(
                ui,
                "Harita Özel T-Tarafı Taktik Seçici",
                Some("Rol dağılımı ve canlı tur geri bildirimi"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::DragValue::new(&mut state.squad.feedback_round)
                        .range(1..=40)
                        .prefix("Tur R"),
                );
            });
        });
        ui.add_space(8.0);

        if report.strats.is_empty() {
            ui.label(theme::ui_text("Bu harita için tanımlı taktik bulunamadı.", 12.0, TEXT_DIM));
            return;
        }

        let active_strat: &SquadStrat = state
            .squad
            .active_strat_id
            .as_deref()
            .and_then(|sid| report.strats.iter().find(|s| s.id == sid))
            .unwrap_or(&report.strats[0]);
        if state.squad.active_strat_id.as_deref() != Some(active_strat.id.as_str()) {
            state.squad.active_strat_id = Some(active_strat.id.clone());
        }

        ui.horizontal_wrapped(|ui| {
            for s in &report.strats {
                let win_rate_txt = if s.times_used > 0 {
                    format!("{} ({}/{})", s.label, s.times_worked, s.times_used)
                } else {
                    s.label.clone()
                };
                if theme::tab_chip(ui, &win_rate_txt, s.id == active_strat.id).clicked() {
                    state.squad.active_strat_id = Some(s.id.clone());
                }
            }
        });
        ui.add_space(8.0);

        Frame::new()
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(11))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    theme::badge(
                        ui,
                        &active_strat.lane,
                        CT_BLUE,
                        theme::with_alpha(CT_BLUE, 22),
                    );
                    ui.label(theme::ui_text(&active_strat.goal, 13.0, TEXT_PRIMARY).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let rate = if active_strat.times_used > 0 {
                            format!(
                                "{}/{} işledi ({:.0}%)",
                                active_strat.times_worked,
                                active_strat.times_used,
                                active_strat.times_worked as f32 * 100.0
                                    / active_strat.times_used as f32
                            )
                        } else {
                            "Henüz denenmedi".to_owned()
                        };
                        theme::mono_badge(ui, &rate, ACCENT_GOLD, BG_PANEL);
                    });
                });

                ui.add_space(6.0);
                if !active_strat.assigned_roles.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (role, pname) in &active_strat.assigned_roles {
                            theme::badge(
                                ui,
                                &format!("{}: {}", role.label_tr(), pname),
                                TEXT_PRIMARY,
                                BG_PANEL,
                            );
                        }
                    });
                    ui.add_space(6.0);
                }

                for (idx, step) in active_strat.steps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(theme::mono_text(format!("{}.", idx + 1), 11.5, ACCENT_GOLD));
                        ui.label(theme::ui_text(step, 12.0, TEXT_SECONDARY));
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(theme::ui_text("Plan İşledi", 12.0, GOOD).strong())
                                .fill(theme::with_alpha(GOOD, 24))
                                .stroke(Stroke::new(1.0, theme::with_alpha(GOOD, 150)))
                                .corner_radius(CornerRadius::same(4)),
                        )
                        .clicked()
                    {
                        actions.push(UiAction::RecordStratFeedback {
                            squad_id: report.id.clone(),
                            strat_id: active_strat.id.clone(),
                            round: state.squad.feedback_round,
                            worked: true,
                        });
                    }
                    if theme::danger_button(ui, "İşlemedi").clicked() {
                        actions.push(UiAction::RecordStratFeedback {
                            squad_id: report.id.clone(),
                            strat_id: active_strat.id.clone(),
                            round: state.squad.feedback_round,
                            worked: false,
                        });
                    }
                });
            });

        if !feedback_log.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::ui_text("Son Geri Bildirim:", 11.0, TEXT_DIM));
                for (r, sid, worked) in feedback_log.iter().rev().take(4) {
                    let col = if *worked { GOOD } else { DANGER };
                    let tag = if *worked { "OK" } else { "X" };
                    theme::mono_badge(
                        ui,
                        &format!("R{r} {sid}: {tag}"),
                        col,
                        theme::with_alpha(col, 20),
                    );
                }
            });
        }
    });
}

fn render_synergy_matrix(ui: &mut Ui, report: &SquadReport) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Trade Sinerji Matrisi", Some("İkili takas uyumu"));
        ui.add_space(6.0);

        if report.synergy.is_empty() {
            ui.label(theme::ui_text("İkili sinerji verisi henüz yok.", 12.0, TEXT_DIM));
            return;
        }

        ScrollArea::horizontal()
            .id_salt("squad_synergy_hscroll")
            .show(ui, |ui| {
                Grid::new("squad_synergy_grid")
                    .num_columns(5)
                    .striped(true)
                    .spacing([14.0, 5.0])
                    .show(ui, |ui| {
                        for h in ["Oyuncu A", "Oyuncu B", "Verilen Trade", "Alınan Trade", "Sinerji"] {
                            ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                        }
                        ui.end_row();

                        for pair in &report.synergy {
                            ui.label(theme::ui_text(&pair.player_a, 12.0, TEXT_PRIMARY));
                            ui.label(theme::ui_text(&pair.player_b, 12.0, TEXT_PRIMARY));
                            ui.label(theme::mono_text(format!("{}", pair.trades_given), 12.0, GOOD));
                            ui.label(theme::mono_text(
                                format!("{}", pair.trades_received),
                                12.0,
                                CT_BLUE,
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.1}", pair.score),
                                12.0,
                                if pair.score >= 70.0 {
                                    GOOD
                                } else if pair.score >= 45.0 {
                                    ACCENT_GOLD
                                } else {
                                    TEXT_SECONDARY
                                },
                            ));
                            ui.end_row();
                        }
                    });
            });
    });
}

fn render_squad_radar_card(
    ui: &mut Ui,
    state: &mut UiState,
    report: &SquadReport,
    width: f32,
) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            let inner_w = (width - 26.0).max(240.0);
            ui.set_width(inner_w);
            theme::section_header(
                ui,
                "Takım Taktik Radarı",
                Some("Hold (Mavi) · Tehlike (Kırmızı) · Plant (Altın)"),
            );
            ui.add_space(8.0);

            let side_len = inner_w.min(420.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(side_len, side_len), Sense::hover());
            let p = ui.painter_at(rect);
            let uv_full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

            radar_view::paint_radar_texture_or_grid(
                &p,
                rect,
                uv_full,
                &mut state.radar_cache,
                ui.ctx(),
                &report.map_name,
                false,
            );
            p.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, BORDER_STRONG),
                StrokeKind::Inside,
            );

            let proj = MapProjector::for_map_name(&report.map_name);
            let hover_pos = resp.hover_pos();
            let mut hovered_cluster: Option<&SquadZoneCluster> = None;

            for z in &report.zone_clusters {
                let (u, v) = proj.world_to_uv(z.avg_pos[0], z.avg_pos[1]);
                let pos = pos2(rect.left() + u * rect.width(), rect.top() + v * rect.height());
                let (col, kind_lbl) = match z.kind.as_str() {
                    "hold" => (CT_BLUE, "HOLD"),
                    "danger" => (DANGER, "TEHLİKE"),
                    "plant" => (ACCENT_GOLD, "PLANT"),
                    _ => (TEXT_SECONDARY, "BÖLGE"),
                };
                let radius = (8.0 + (z.count as f32).sqrt() * 2.5).clamp(8.0, 22.0);
                p.circle_filled(pos, radius, theme::with_alpha(col, 62));
                p.circle_stroke(pos, radius, Stroke::new(1.5, col));
                p.text(
                    pos2(pos.x, pos.y - radius - 3.0),
                    Align2::CENTER_BOTTOM,
                    format!("{} ({:.0}%)", z.zone, z.win_rate),
                    FontId::proportional(10.0),
                    TEXT_PRIMARY,
                );
                p.text(
                    pos,
                    Align2::CENTER_CENTER,
                    kind_lbl,
                    FontId::monospace(8.5),
                    col,
                );

                if hover_pos.is_some_and(|hp| hp.distance(pos) <= radius + 4.0) {
                    hovered_cluster = Some(z);
                }
            }

            if let Some(hc) = hovered_cluster {
                resp.on_hover_text(format!(
                    "{} ({}) — {}\nKoridor: {}  |  Taraf: {}\nOlay: {}  |  Kazanma: {:.1}%",
                    hc.zone,
                    hc.kind,
                    crate::ui::display_map_name(&report.map_name),
                    hc.lane,
                    hc.side.label_tr(),
                    hc.count,
                    hc.win_rate
                ));
            }

            if !report.team_t_rules.is_empty() {
                ui.add_space(10.0);
                theme::hairline_h(ui);
                ui.add_space(6.0);
                ui.label(theme::ui_text("Takım T-Tarafı Kural Skorları", 12.0, TEXT_PRIMARY).strong());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for tr in &report.team_t_rules {
                        let col = theme::rule_status_color(tr.status);
                        theme::badge(
                            ui,
                            &format!("{}: {:.0}", tr.title, tr.score),
                            col,
                            theme::with_alpha(col, 22),
                        );
                    }
                });
            }
        });
}
