use crate::model::{
    CoachDomain, JumpTarget, MatchRecord, PlayerMatchStats, RoundSummary, TeamSide,
};
use crate::theme::{
    self, ACCENT_GOLD, BG_HOVER, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use crate::ui::{
    AnalysisSubTab, NavTab, UiAction, UiContext, UiState, aim_hitbox, duel_inspector,
    economy_tside, home, radar_view,
};
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Grid, Layout, Margin,
    Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    let Some(m) = uctx.selected_match else {
        render_no_match_selected(ui, state, uctx, actions);
        return;
    };

    let selected_player = crate::ui::resolve_selected_player(
        m,
        uctx.selected_player_steam_id,
        &uctx.settings.player_steam_id,
    );

    render_match_header(ui, state, m, selected_player, uctx, actions);
    ui.add_space(8.0);
    render_sub_nav(ui, state);
    ui.add_space(8.0);

    match state.analysis_sub_tab {
        AnalysisSubTab::Summary => {
            ScrollArea::vertical()
                .id_salt("analysis_summary_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    render_summary(ui, state, m, selected_player, uctx, actions);
                });
        }
        AnalysisSubTab::AimHitbox => {
            ScrollArea::vertical()
                .id_salt("analysis_aim_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    aim_hitbox::render(ui, m, selected_player);
                });
        }
        AnalysisSubTab::Duels => {
            duel_inspector::render(ui, state, m, selected_player);
        }
        AnalysisSubTab::Radar => {
            radar_view::render(ui, state, m, selected_player);
        }
        AnalysisSubTab::EconomyTSide => {
            ScrollArea::vertical()
                .id_salt("analysis_econ_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    economy_tside::render(ui, state, m, selected_player, actions);
                });
        }
    }
}

fn render_no_match_selected(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::ui_text("Henüz Seçili Maç Yok", 15.0, TEXT_PRIMARY).strong());
        ui.add_space(4.0);
        ui.label(theme::ui_text(
            "Maç Kütüphanesinden bir maç seçin veya yeni bir .dem dosyası açın.",
            12.5,
            TEXT_SECONDARY,
        ));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::accent_button(ui, "+ .dem Dosyası Seç").clicked() {
                actions.push(UiAction::OpenDemoDialog);
            }
            if theme::subtle_button(ui, "Maç Kütüphanesine Git").clicked() {
                state.active_tab = NavTab::Matches;
            }
        });

        if !uctx.matches.is_empty() {
            ui.add_space(12.0);
            theme::hairline_h(ui);
            ui.add_space(8.0);
            ui.label(theme::ui_text("Hızlı Maç Seçimi:", 12.0, TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for entry in uctx.matches.iter().take(6) {
                    let lbl = format!(
                        "{} ({}:{})",
                        crate::ui::display_map_name(&entry.map_name),
                        entry.ct_score,
                        entry.t_score
                    );
                    if theme::subtle_button(ui, &lbl).clicked() {
                        actions.push(UiAction::SelectMatch(entry.id.clone()));
                    }
                }
            });
        }
    });
}

fn render_match_header(
    ui: &mut Ui,
    _state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            // Map & Score block
            ui.label(
                theme::ui_text(crate::ui::display_map_name(&m.map_name), 16.0, TEXT_PRIMARY)
                    .strong(),
            );
            ui.add_space(6.0);
            Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER_STRONG))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::mono_text(format!("{}", m.ct_score), 15.0, CT_BLUE).strong());
                        ui.label(theme::mono_text(":", 14.0, TEXT_DIM));
                        ui.label(theme::mono_text(format!("{}", m.t_score), 15.0, T_SAND).strong());
                    });
                });

            theme::mono_badge(
                ui,
                &theme::format_duration(m.duration_secs),
                TEXT_SECONDARY,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("{:.0} tick", m.tick_rate.max(64.0)),
                TEXT_DIM,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("{} tur", m.rounds.len()),
                TEXT_SECONDARY,
                BG_WELL,
            );

            ui.add_space(8.0);
            theme::hairline_v(ui, 20.0);
            ui.add_space(8.0);

            // Player Selector & Pin Button
            let current_name = selected_player
                .map(|p| format!("{} ({}/{})", p.name, p.kills, p.deaths))
                .unwrap_or_else(|| "Oyuncu Seç".to_owned());

            ComboBox::from_id_salt("analysis_player_select")
                .width(190.0)
                .selected_text(theme::ui_text(current_name, 12.0, ACCENT_GOLD))
                .show_ui(ui, |ui| {
                    for p in &m.players {
                        let is_sel = selected_player.is_some_and(|sp| sp.steam_id == p.steam_id);
                        let is_pinned = uctx.settings.player_steam_id == p.steam_id;
                        let pin_tag = if is_pinned { " [BEN]" } else { "" };
                        let text = format!(
                            "[{}] {}  ({}/{}){}",
                            p.start_team.label_tr(),
                            p.name,
                            p.kills,
                            p.deaths,
                            pin_tag
                        );
                        if ui.selectable_label(is_sel, text).clicked() {
                            actions.push(UiAction::SelectPlayer(p.steam_id.clone()));
                        }
                    }
                });

            if let Some(sp) = selected_player {
                let is_pinned = uctx.settings.player_steam_id == sp.steam_id;
                let pin_lbl = if is_pinned {
                    "Sabitlendi (Ben)"
                } else {
                    "Bu Benim"
                };
                let pin_resp = if is_pinned {
                    theme::accent_button(ui, pin_lbl)
                } else {
                    theme::subtle_button(ui, pin_lbl)
                };
                if pin_resp
                    .on_hover_text("Bu oyuncuyu ana profil SteamID'niz olarak sabitleyin")
                    .clicked()
                {
                    actions.push(UiAction::PinPlayer(sp.steam_id.clone()));
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "Discord").clicked() {
                    actions.push(UiAction::SendDiscordMatch(m.id.clone()));
                }
                if theme::subtle_button(ui, "Markdown Dışa Aktar").clicked() {
                    actions.push(UiAction::ExportMarkdown);
                }
            });
        });
    });
}

fn render_sub_nav(ui: &mut Ui, state: &mut UiState) {
    ui.horizontal_wrapped(|ui| {
        for sub in AnalysisSubTab::ALL {
            if theme::tab_chip(ui, sub.label_tr(), state.analysis_sub_tab == sub).clicked() {
                state.analysis_sub_tab = sub;
            }
        }
    });
}

fn render_summary(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // 1. Interactive MR12 Round Strip
    render_round_strip(ui, state, m, selected_player, actions);
    ui.add_space(10.0);

    // 2. Full 10-Player HLTV-Style Scoreboard
    render_scoreboard(ui, m, selected_player, uctx.settings.player_steam_id.as_str(), actions);
    ui.add_space(10.0);

    // 3. Rule-Engine Coach Panel
    render_full_coach_panel(ui, state, m, uctx, actions);
}

fn render_round_strip(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_header(
                ui,
                "MR12 Tur Akışı",
                Some("Sol tık: Harita & Isı Haritası  |  Sağ tık: Ekonomi"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::mono_text("T", 10.5, T_SAND));
                ui.label(theme::ui_text("/", 10.5, TEXT_DIM));
                ui.label(theme::mono_text("CT", 10.5, CT_BLUE));
                ui.label(theme::ui_text("Kazanan:", 10.5, TEXT_DIM));
            });
        });
        ui.add_space(8.0);

        if m.rounds.is_empty() {
            ui.label(theme::ui_text("Tur verisi bulunamadı.", 12.0, TEXT_DIM));
            return;
        }

        let sp_id = selected_player.map(|p| p.steam_id.as_str());

        ScrollArea::horizontal()
            .id_salt("mr12_round_strip_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (idx, r) in m.rounds.iter().enumerate() {
                        // Halftime divider after round 12 (and overtime dividers every 6 rounds after 24)
                        if idx == 12 || (idx >= 24 && (idx - 24) % 6 == 0) {
                            theme::hairline_v(ui, 44.0);
                        }
                        render_round_tile(ui, state, r, sp_id, m, actions);
                    }
                });
            });
    });
}

fn render_round_tile(
    ui: &mut Ui,
    state: &mut UiState,
    r: &RoundSummary,
    sp_id: Option<&str>,
    m: &MatchRecord,
    actions: &mut Vec<UiAction>,
) {
    let tile_size = vec2(32.0, 44.0);
    let (rect, resp) = ui.allocate_exact_size(tile_size, Sense::click());
    let win_col = theme::side_color(r.winner);
    let is_hl = state.highlighted_round == Some(r.round);

    let bg = if resp.hovered() { BG_HOVER } else { BG_WELL };
    let border_col = if is_hl {
        ACCENT_GOLD
    } else if resp.hovered() {
        BORDER_STRONG
    } else {
        BORDER
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(if is_hl { 1.5 } else { 1.0 }, border_col),
        StrokeKind::Inside,
    );

    // Top winner bar
    let top_bar = Rect::from_min_size(rect.min, vec2(rect.width(), 4.0));
    p.rect_filled(top_bar, CornerRadius::same(2), win_col);

    // Round number
    p.text(
        pos2(rect.center().x, rect.top() + 13.0),
        Align2::CENTER_CENTER,
        format!("R{}", r.round),
        FontId::monospace(10.0),
        TEXT_PRIMARY,
    );

    // Win method badge (BOM / DEF / ELM / TME)
    let method = if r.bomb_defused {
        "DEF"
    } else if r.bomb_exploded {
        "EXP"
    } else if r.bomb_planted {
        "PLT"
    } else if r.win_reason.to_lowercase().contains("time") {
        "ZMN"
    } else {
        "ELM"
    };
    p.text(
        pos2(rect.center().x, rect.top() + 26.0),
        Align2::CENTER_CENTER,
        method,
        FontId::monospace(8.5),
        win_col,
    );

    // Bottom opening duel pip for inspected player
    if let Some(pid) = sp_id {
        let opening_col = if r.opening_killer.as_deref() == Some(pid) {
            Some(GOOD)
        } else if r.opening_victim.as_deref() == Some(pid) {
            Some(DANGER)
        } else {
            None
        };
        if let Some(oc) = opening_col {
            p.circle_filled(pos2(rect.center().x, rect.bottom() - 5.5), 2.5, oc);
        }
    }

    if resp.clicked() {
        state.apply_jump(
            &JumpTarget::Radar {
                round: Some(r.round),
                zone: None,
            },
            None,
            Some(m),
            actions,
        );
    } else if resp.secondary_clicked() {
        state.apply_jump(
            &JumpTarget::Economy {
                round: Some(r.round),
            },
            None,
            Some(m),
            actions,
        );
    }

    resp.on_hover_ui(|ui| {
        ui.set_max_width(240.0);
        ui.label(
            theme::mono_text(
                format!(
                    "Tur R{}  —  {} Kazandı ({:.1}s)",
                    r.round,
                    r.winner.label_tr(),
                    r.duration_secs
                ),
                12.0,
                win_col,
            )
            .strong(),
        );
        ui.label(theme::ui_text(format!("Sebep: {}", r.win_reason), 11.5, TEXT_PRIMARY));
        ui.label(theme::mono_text(
            format!(
                "CT: {} (${})  |  T: {} (${})",
                r.ct_buy_type.label_tr(),
                r.ct_avg_equip,
                r.t_buy_type.label_tr(),
                r.t_avg_equip
            ),
            11.0,
            TEXT_SECONDARY,
        ));
        if r.bomb_planted {
            let site = r.bomb_site.as_deref().unwrap_or("?");
            let state_txt = if r.bomb_defused {
                "İmha Edildi"
            } else if r.bomb_exploded {
                "Patladı"
            } else {
                "Kuruldu"
            };
            ui.label(theme::ui_text(
                format!("Bomba: {site} Site ({state_txt})"),
                11.0,
                ACCENT_GOLD,
            ));
        }
        if !r.opening_zone.is_empty() {
            ui.label(theme::ui_text(
                format!(
                    "Açılış: {} ({:.1}s)",
                    r.opening_zone, r.opening_time_sec
                ),
                11.0,
                TEXT_DIM,
            ));
        }
    });
}

fn render_scoreboard(
    ui: &mut Ui,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
    pinned_steam_id: &str,
    actions: &mut Vec<UiAction>,
) {
    let mut ct_players: Vec<&PlayerMatchStats> = m
        .players
        .iter()
        .filter(|p| p.start_team == TeamSide::CT)
        .collect();
    let mut t_players: Vec<&PlayerMatchStats> = m
        .players
        .iter()
        .filter(|p| p.start_team == TeamSide::T)
        .collect();
    let other_players: Vec<&PlayerMatchStats> = m
        .players
        .iter()
        .filter(|p| p.start_team == TeamSide::Unknown)
        .collect();

    let cmp_rating = |a: &&PlayerMatchStats, b: &&PlayerMatchStats| {
        b.rating_2_1
            .partial_cmp(&a.rating_2_1)
            .unwrap_or(std::cmp::Ordering::Equal)
    };
    ct_players.sort_by(cmp_rating);
    t_players.sort_by(cmp_rating);

    let (ct_start_score, ct_opp) = m.team_scores_for_start_side(TeamSide::CT);
    let (t_start_score, t_opp) = m.team_scores_for_start_side(TeamSide::T);

    render_team_scoreboard_block(
        ui,
        "scoreboard_ct_block",
        &format!("CT Başlangıç Kadrosu  ({ct_start_score} : {ct_opp})"),
        CT_BLUE,
        &ct_players,
        selected_player,
        pinned_steam_id,
        actions,
    );
    ui.add_space(8.0);
    render_team_scoreboard_block(
        ui,
        "scoreboard_t_block",
        &format!("T Başlangıç Kadrosu  ({t_start_score} : {t_opp})"),
        T_SAND,
        &t_players,
        selected_player,
        pinned_steam_id,
        actions,
    );

    if !other_players.is_empty() {
        ui.add_space(8.0);
        render_team_scoreboard_block(
            ui,
            "scoreboard_other_block",
            "Diğer Oyuncular",
            TEXT_SECONDARY,
            &other_players,
            selected_player,
            pinned_steam_id,
            actions,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_team_scoreboard_block(
    ui: &mut Ui,
    grid_id: &str,
    title: &str,
    team_col: Color32,
    players: &[&PlayerMatchStats],
    selected_player: Option<&PlayerMatchStats>,
    pinned_steam_id: &str,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (bar, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
            ui.painter().rect_filled(bar, CornerRadius::same(1), team_col);
            ui.label(theme::ui_text(title, 13.0, TEXT_PRIMARY).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::ui_text(
                    "İncelemek için oyuncu satırına tıklayın",
                    11.0,
                    TEXT_DIM,
                ));
            });
        });
        ui.add_space(6.0);

        if players.is_empty() {
            ui.label(theme::ui_text("Bu tarafta oyuncu kaydı yok.", 12.0, TEXT_DIM));
            return;
        }

        ScrollArea::horizontal()
            .id_salt(format!("{grid_id}_hscroll"))
            .show(ui, |ui| {
                Grid::new(grid_id)
                    .num_columns(12)
                    .striped(true)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in [
                            "Oyuncu", "Rol", "K", "D", "A", "ADR", "KAST%", "HS%", "FK/FD",
                            "Trade", "Swing", "Rating 2.1",
                        ] {
                            ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                        }
                        ui.end_row();

                        for p in players {
                            let is_sel =
                                selected_player.is_some_and(|sp| sp.steam_id == p.steam_id);
                            let is_me = p.steam_id == pinned_steam_id;

                            let name_txt = if is_me {
                                format!("{}  [BEN]", p.name)
                            } else {
                                p.name.clone()
                            };
                            let name_col = if is_sel {
                                ACCENT_GOLD
                            } else if is_me {
                                GOOD
                            } else {
                                TEXT_PRIMARY
                            };
                            let btn = ui.add(
                                egui::Button::new(theme::ui_text(name_txt, 12.5, name_col).strong())
                                    .fill(if is_sel {
                                        theme::with_alpha(ACCENT_GOLD, 24)
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(if is_sel {
                                        Stroke::new(1.0, theme::with_alpha(ACCENT_GOLD, 120))
                                    } else {
                                        Stroke::NONE
                                    }),
                            );
                            if btn.clicked() {
                                actions.push(UiAction::SelectPlayer(p.steam_id.clone()));
                            }

                            theme::badge(ui, p.role.label_tr(), TEXT_SECONDARY, BG_WELL);
                            ui.label(theme::mono_text(format!("{}", p.kills), 12.0, TEXT_PRIMARY));
                            ui.label(theme::mono_text(
                                format!("{}", p.deaths),
                                12.0,
                                TEXT_SECONDARY,
                            ));
                            ui.label(theme::mono_text(
                                format!("{}", p.assists),
                                12.0,
                                TEXT_SECONDARY,
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.1}", p.adr),
                                12.0,
                                if p.adr >= 85.0 { GOOD } else { TEXT_PRIMARY },
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.0}%", p.kast_pct),
                                12.0,
                                if p.kast_pct >= 72.0 {
                                    GOOD
                                } else if p.kast_pct < 60.0 {
                                    WARN
                                } else {
                                    TEXT_PRIMARY
                                },
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.0}%", p.hs_pct),
                                12.0,
                                TEXT_SECONDARY,
                            ));
                            ui.label(theme::mono_text(
                                format!("{}/{}", p.opening_kills, p.opening_deaths),
                                12.0,
                                if p.opening_kills > p.opening_deaths {
                                    GOOD
                                } else if p.opening_deaths > p.opening_kills + 1 {
                                    DANGER
                                } else {
                                    TEXT_SECONDARY
                                },
                            ));
                            ui.label(theme::mono_text(
                                format!("{}/{}", p.trade_kills, p.traded_deaths),
                                12.0,
                                TEXT_SECONDARY,
                            ));
                            let swing_col = if p.round_swing > 0.5 {
                                GOOD
                            } else if p.round_swing < -0.5 {
                                DANGER
                            } else {
                                TEXT_SECONDARY
                            };
                            ui.label(theme::mono_text(
                                format!("{:+.1}%", p.round_swing),
                                12.0,
                                swing_col,
                            ));
                            ui.label(
                                theme::mono_text(
                                    format!("{:.2}", p.rating_2_1),
                                    12.5,
                                    theme::rating_color(p.rating_2_1),
                                )
                                .strong(),
                            );
                            ui.end_row();
                        }
                    });
            });
    });
}

fn render_full_coach_panel(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::section_header(
                ui,
                "Kural Motoru Koç Paneli",
                Some("Tüm domain bulguları ve aksiyon hedefleri"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(report) = uctx.coach_report {
                    theme::badge(
                        ui,
                        report.inferred_tier.label_tr(),
                        ACCENT_GOLD,
                        theme::with_alpha(ACCENT_GOLD, 24),
                    );
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if theme::tab_chip(ui, "Tümü", state.coach_domain_filter.is_none()).clicked() {
                state.coach_domain_filter = None;
            }
            for dom in [
                CoachDomain::Aim,
                CoachDomain::Duels,
                CoachDomain::Utility,
                CoachDomain::Economy,
                CoachDomain::TSide,
                CoachDomain::RoleSide,
                CoachDomain::MapTactics,
            ] {
                if theme::tab_chip(
                    ui,
                    dom.label_tr(),
                    state.coach_domain_filter == Some(dom),
                )
                .clicked()
                {
                    state.coach_domain_filter = Some(dom);
                }
            }
        });
        ui.add_space(8.0);

        let Some(report) = uctx.coach_report else {
            ui.label(theme::ui_text(
                "Bu maç/oyuncu için henüz koçluk raporu hesaplanmadı. Oyuncuyu 'Bu Benim' ile sabitleyin.",
                12.5,
                TEXT_SECONDARY,
            ));
            return;
        };

        Frame::new()
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::ui_text(&report.overall_verdict, 12.5, TEXT_PRIMARY));
            });
        ui.add_space(8.0);

        let filtered: Vec<_> = report
            .findings
            .iter()
            .filter(|f| {
                state
                    .coach_domain_filter
                    .is_none_or(|dom| f.domain == dom)
            })
            .collect();

        if filtered.is_empty() {
            ui.label(theme::ui_text(
                "Seçili kategoride koçluk bulgusu yok.",
                12.5,
                GOOD,
            ));
        } else {
            for finding in filtered {
                if let Some(jump) = home::render_coach_finding_card(ui, finding) {
                    state.apply_jump(&jump, None, Some(m), actions);
                }
                ui.add_space(8.0);
            }
        }

        if !report.strengths.is_empty() || !report.resolved_milestones.is_empty() {
            theme::hairline_h(ui);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for s in &report.strengths {
                    theme::badge(ui, &format!("Güçlü: {s}"), GOOD, theme::with_alpha(GOOD, 20));
                }
                for rm in &report.resolved_milestones {
                    theme::badge(
                        ui,
                        &format!("Çözüldü: {rm}"),
                        ACCENT_GOLD,
                        theme::with_alpha(ACCENT_GOLD, 20),
                    );
                }
            });
        }
    });
}
