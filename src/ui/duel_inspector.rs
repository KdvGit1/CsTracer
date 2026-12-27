use crate::model::{
    DuelEncounter, DuelOutcome, MatchRecord, PlayerMatchStats, TeamSide, WeaponClass,
};
use crate::theme::{
    self, ACCENT_GOLD, BG_HOVER, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD,
    TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use crate::ui::radar_view::{self, MapProjector};
use crate::ui::{DuelFilter, UiState};
use eframe::egui::{
    Align, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Grid, Layout, Margin, Pos2,
    Rect, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
) {
    let sp_id = selected_player.map(|p| p.steam_id.as_str());

    // 1. Filter Bar
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            for f in [
                DuelFilter::All,
                DuelFilter::Won,
                DuelFilter::Lost,
                DuelFilter::Unseen,
            ] {
                if theme::tab_chip(ui, f.label_tr(), state.duel.filter == f).clicked() {
                    state.duel.filter = f;
                }
            }

            ui.add_space(6.0);
            theme::hairline_v(ui, 18.0);
            ui.add_space(6.0);
            ui.label(theme::ui_text("Tur:", 11.5, TEXT_SECONDARY));
            let r_label = state
                .duel
                .round_filter
                .map(|r| format!("R{r}"))
                .unwrap_or_else(|| "Tümü".to_owned());
            ComboBox::from_id_salt("duel_round_filter")
                .width(80.0)
                .selected_text(theme::mono_text(r_label, 11.5, ACCENT_GOLD))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.duel.round_filter.is_none(), "Tümü")
                        .clicked()
                    {
                        state.duel.round_filter = None;
                    }
                    for r in &m.rounds {
                        if ui
                            .selectable_label(
                                state.duel.round_filter == Some(r.round),
                                format!("R{}", r.round),
                            )
                            .clicked()
                        {
                            state.duel.round_filter = Some(r.round);
                        }
                    }
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::ui_text("POV Yakınlaştırma:", 11.5, TEXT_SECONDARY));
                for z in [1.0_f32, 2.0, 4.0] {
                    let active = (state.duel.pov_zoom - z).abs() < 0.1;
                    if theme::tab_chip(ui, &format!("{z:.0}x"), active).clicked() {
                        state.duel.pov_zoom = z;
                    }
                }
            });
        });
    });

    ui.add_space(8.0);

    // Filter matching duels
    let player_duels: Vec<&DuelEncounter> = m
        .duels
        .iter()
        .filter(|d| sp_id.is_none_or(|id| d.involves(id)))
        .collect();

    let filtered: Vec<&DuelEncounter> = player_duels
        .iter()
        .copied()
        .filter(|d| {
            if let Some(rf) = state.duel.round_filter {
                if d.round != rf {
                    return false;
                }
            }
            match state.duel.filter {
                DuelFilter::All => true,
                DuelFilter::Won => sp_id
                    .map(|id| d.outcome_for(id) == DuelOutcome::Win)
                    .unwrap_or(d.outcome_for_a == DuelOutcome::Win),
                DuelFilter::Lost => sp_id
                    .map(|id| d.outcome_for(id) == DuelOutcome::Loss)
                    .unwrap_or(d.outcome_for_a == DuelOutcome::Loss),
                DuelFilter::Unseen => d.unseen_death,
            }
        })
        .collect();

    if filtered.is_empty() {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::ui_text(
                "Seçili filtrelerle eşleşen düello kaydı bulunamadı.",
                13.0,
                TEXT_SECONDARY,
            ));
        });
        return;
    }

    // Ensure a valid duel is selected
    let selected_duel = state
        .duel
        .selected_duel_id
        .as_deref()
        .and_then(|id| filtered.iter().copied().find(|d| d.id == id))
        .unwrap_or(filtered[0]);
    if state.duel.selected_duel_id.as_deref() != Some(selected_duel.id.as_str()) {
        state.duel.selected_duel_id = Some(selected_duel.id.clone());
    }

    let avail = ui.available_size();
    let list_w = if avail.x >= 980.0 { 290.0 } else { 240.0 };
    let list_ratio = (list_w / avail.x.max(400.0)).clamp(0.22, 0.34);
    let body_h = avail.y.max(460.0);

    theme::split_2_seq(ui, list_ratio, 12.0, |left_ui, right_ui| {
        let lw = left_ui.available_width();
        theme::card_frame().show(left_ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_max_width((lw - 28.0).max(160.0));
            theme::section_header(ui, "Düellolar", Some(&format!("{} kayıt", filtered.len())));
            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("duel_list_scroll")
                .max_height((body_h - 60.0).max(240.0))
                .show(ui, |ui| {
                    for d in &filtered {
                        let is_sel = d.id == selected_duel.id;
                        if render_duel_row(ui, d, sp_id, is_sel) {
                            state.duel.selected_duel_id = Some(d.id.clone());
                        }
                        ui.add_space(4.0);
                    }
                });
        });

        ScrollArea::vertical()
            .id_salt("duel_detail_scroll")
            .max_height(body_h)
            .show(right_ui, |ui| {
                render_duel_detail(ui, state, m, selected_duel, sp_id, &player_duels);
            });
    });
}

fn render_duel_row(
    ui: &mut Ui,
    d: &DuelEncounter,
    sp_id: Option<&str>,
    selected: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
    let bg = if selected {
        theme::with_alpha(ACCENT_GOLD, 24)
    } else if resp.hovered() {
        BG_HOVER
    } else {
        BG_WELL
    };
    let border = if selected { ACCENT_GOLD } else { BORDER };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(if selected { 1.4 } else { 1.0 }, border),
        StrokeKind::Inside,
    );

    let outcome = sp_id
        .map(|id| d.outcome_for(id))
        .unwrap_or(d.outcome_for_a);
    let out_col = match outcome {
        DuelOutcome::Win => GOOD,
        DuelOutcome::Loss => DANGER,
        DuelOutcome::Unresolved => TEXT_DIM,
    };
    p.rect_filled(
        Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 4.0), vec2(3.0, rect.height() - 8.0)),
        CornerRadius::same(1),
        out_col,
    );

    let (opp_name, opp_wep, my_ttd) = if sp_id == Some(d.player_b.as_str()) {
        (&d.player_a_name, &d.weapon_a, d.ttd_b_ms)
    } else {
        (&d.player_b_name, &d.weapon_b, d.ttd_a_ms)
    };

    p.text(
        pos2(rect.left() + 10.0, rect.top() + 14.0),
        Align2::LEFT_CENTER,
        format!("R{}  vs {}", d.round, opp_name),
        FontId::proportional(12.0),
        TEXT_PRIMARY,
    );

    let mut sub_parts = vec![format!("{:.1}s", d.time_sec), opp_wep.clone(), format!("{:.0}u", d.distance_units)];
    if d.smoke_between {
        sub_parts.push("Duman".to_owned());
    }
    if d.unseen_death {
        sub_parts.push("Görünmeden".to_owned());
    }
    p.text(
        pos2(rect.left() + 10.0, rect.top() + 33.0),
        Align2::LEFT_CENTER,
        sub_parts.join(" · "),
        FontId::monospace(9.8),
        TEXT_SECONDARY,
    );

    let ttd_str = my_ttd
        .map(|t| format!("{t:.0}ms"))
        .unwrap_or_else(|| "—".to_owned());
    p.text(
        pos2(rect.right() - 8.0, rect.top() + 14.0),
        Align2::RIGHT_CENTER,
        match outcome {
            DuelOutcome::Win => "KAZANDI",
            DuelOutcome::Loss => "KAYBETTİ",
            DuelOutcome::Unresolved => "BELİRSİZ",
        },
        FontId::monospace(9.5),
        out_col,
    );
    p.text(
        pos2(rect.right() - 8.0, rect.top() + 33.0),
        Align2::RIGHT_CENTER,
        ttd_str,
        FontId::monospace(10.5),
        TEXT_PRIMARY,
    );

    resp.clicked()
}

fn render_duel_detail(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    d: &DuelEncounter,
    sp_id: Option<&str>,
    all_player_duels: &[&DuelEncounter],
) {
    let me_is_b = sp_id == Some(d.player_b.as_str());
    let (me_name, me_side, me_pos, me_ang, me_wep, me_ttd) = if me_is_b {
        (
            &d.player_b_name,
            d.player_b_side,
            d.player_b_pos,
            d.player_b_angles,
            &d.weapon_b,
            d.ttd_b_ms,
        )
    } else {
        (
            &d.player_a_name,
            d.player_a_side,
            d.player_a_pos,
            d.player_a_angles,
            &d.weapon_a,
            d.ttd_a_ms,
        )
    };
    let (opp_name, opp_side, opp_pos, opp_ang, opp_wep, opp_ttd) = if me_is_b {
        (
            &d.player_a_name,
            d.player_a_side,
            d.player_a_pos,
            d.player_a_angles,
            &d.weapon_a,
            d.ttd_a_ms,
        )
    } else {
        (
            &d.player_b_name,
            d.player_b_side,
            d.player_b_pos,
            d.player_b_angles,
            &d.weapon_b,
            d.ttd_b_ms,
        )
    };

    // 1. Duel Header Card
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::mono_badge(ui, &format!("Tur R{}", d.round), ACCENT_GOLD, BG_WELL);
            theme::badge(
                ui,
                if d.zone.is_empty() { "Bölge ?" } else { &d.zone },
                TEXT_PRIMARY,
                BG_WELL,
            );
            ui.label(
                theme::ui_text(me_name, 13.0, theme::side_color(me_side)).strong(),
            );
            ui.label(theme::mono_text(format!("[{me_wep}]"), 11.5, TEXT_SECONDARY));
            ui.label(theme::ui_text("vs", 12.0, TEXT_DIM));
            ui.label(
                theme::ui_text(opp_name, 13.0, theme::side_color(opp_side)).strong(),
            );
            ui.label(theme::mono_text(format!("[{opp_wep}]"), 11.5, TEXT_SECONDARY));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if d.unseen_death {
                    theme::badge(ui, "Görünmeden Ölüm", DANGER, theme::with_alpha(DANGER, 26));
                }
                if d.smoke_between {
                    theme::badge(ui, "Arada Smoke", CT_BLUE, theme::with_alpha(CT_BLUE, 26));
                }
                theme::mono_badge(
                    ui,
                    &format!("Mesafe: {:.0} u", d.distance_units),
                    TEXT_PRIMARY,
                    BG_WELL,
                );
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let my_t = me_ttd
                .map(|t| format!("{t:.0} ms"))
                .unwrap_or_else(|| "—".to_owned());
            let opp_t = opp_ttd
                .map(|t| format!("{t:.0} ms"))
                .unwrap_or_else(|| "—".to_owned());
            ui.label(theme::mono_text(
                format!("TTD ({me_name}): {my_t}   |   TTD ({opp_name}): {opp_t}   |   Süre: {:.2}s", d.time_sec),
                11.5,
                TEXT_SECONDARY,
            ));
        });
    });

    ui.add_space(8.0);

    // 2. Side-by-Side 2D Top-Down Tactical Zoom & Crosshair-Relative POV Projection
    let total_w = ui.available_width();
    if total_w >= 560.0 {
        theme::split_2_seq(ui, 0.50, 10.0, |left_ui, right_ui| {
            let lw = left_ui.available_width();
            render_topdown_zoom_card(
                left_ui,
                lw,
                state,
                m,
                d,
                me_name,
                me_side,
                me_pos,
                me_ang,
                opp_name,
                opp_side,
                opp_pos,
                opp_ang,
            );
            let rw = right_ui.available_width();
            render_pov_reticle_card(
                right_ui,
                rw,
                state.duel.pov_zoom,
                d,
                me_pos,
                me_ang,
                opp_pos,
                opp_side,
            );
        });
    } else {
        render_topdown_zoom_card(
            ui,
            total_w,
            state,
            m,
            d,
            me_name,
            me_side,
            me_pos,
            me_ang,
            opp_name,
            opp_side,
            opp_pos,
            opp_ang,
        );
        ui.add_space(8.0);
        render_pov_reticle_card(
            ui,
            total_w,
            state.duel.pov_zoom,
            d,
            me_pos,
            me_ang,
            opp_pos,
            opp_side,
        );
    }

    ui.add_space(10.0);

    // 3. Duel Shots Timeline Table
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Düello Mermi Akışı",
            Some(&format!("{} kaydedilen atış", d.shots.len())),
        );
        ui.add_space(6.0);

        if d.shots.is_empty() {
            ui.label(theme::ui_text("Bu düelloda ayrıntılı atış kaydı yok.", 12.0, TEXT_DIM));
        } else {
            ScrollArea::horizontal()
                .id_salt("duel_shots_hscroll")
                .show(ui, |ui| {
                    Grid::new("duel_shots_grid")
                        .num_columns(8)
                        .striped(true)
                        .spacing([14.0, 5.0])
                        .show(ui, |ui| {
                            for h in [
                                "Süre", "Atıcı", "Silah", "Hız (u/s)", "İsabet", "Bölge", "Hasar",
                                "Açı Hatası",
                            ] {
                                ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                            }
                            ui.end_row();

                            for s in &d.shots {
                                ui.label(theme::mono_text(
                                    format!("{:.2}s", s.time_sec),
                                    11.5,
                                    TEXT_SECONDARY,
                                ));
                                let shooter_name = if s.shooter_steam_id == d.player_a {
                                    &d.player_a_name
                                } else {
                                    &d.player_b_name
                                };
                                let shooter_col = if s.shooter_steam_id == d.player_a {
                                    theme::side_color(d.player_a_side)
                                } else {
                                    theme::side_color(d.player_b_side)
                                };
                                ui.label(theme::ui_text(shooter_name, 11.5, shooter_col));
                                ui.label(theme::mono_text(&s.weapon, 11.5, TEXT_PRIMARY));
                                ui.label(theme::mono_text(
                                    format!("{:.0}", s.speed),
                                    11.5,
                                    if s.speed > 85.0 { DANGER } else { GOOD },
                                ));
                                ui.label(theme::mono_text(
                                    if s.hit { "İSABET" } else { "KAÇTI" },
                                    11.0,
                                    if s.hit { GOOD } else { TEXT_DIM },
                                ));
                                ui.label(theme::ui_text(
                                    if s.hitgroup.is_empty() { "—" } else { &s.hitgroup },
                                    11.5,
                                    TEXT_SECONDARY,
                                ));
                                ui.label(theme::mono_text(
                                    if s.damage > 0 {
                                        format!("-{}", s.damage)
                                    } else {
                                        "0".to_owned()
                                    },
                                    11.5,
                                    if s.damage > 0 { ACCENT_GOLD } else { TEXT_DIM },
                                ));
                                ui.label(theme::mono_text(
                                    format!("{:.2}°", s.angle_error_deg),
                                    11.5,
                                    if s.angle_error_deg <= 2.5 {
                                        GOOD
                                    } else if s.angle_error_deg <= 6.0 {
                                        WARN
                                    } else {
                                        DANGER
                                    },
                                ));
                                ui.end_row();
                            }
                        });
                });
        }
    });

    ui.add_space(10.0);

    // 4. Bottom Analytics: TTD Histogram & Weapon × Distance Matrix
    if total_w >= 560.0 {
        theme::split_2(
            ui,
            0.50,
            10.0,
            |ui| {
                let w = ui.available_width();
                render_ttd_histogram(ui, w, all_player_duels, sp_id);
            },
            |ui| {
                let w = ui.available_width();
                render_weapon_distance_matrix(ui, w, all_player_duels, sp_id);
            },
        );
    } else {
        render_ttd_histogram(ui, total_w, all_player_duels, sp_id);
        ui.add_space(8.0);
        render_weapon_distance_matrix(ui, total_w, all_player_duels, sp_id);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_topdown_zoom_card(
    ui: &mut Ui,
    width: f32,
    state: &mut UiState,
    m: &MatchRecord,
    d: &DuelEncounter,
    me_name: &str,
    me_side: TeamSide,
    me_pos: [f32; 3],
    me_ang: [f32; 2],
    opp_name: &str,
    opp_side: TeamSide,
    opp_pos: [f32; 3],
    opp_ang: [f32; 2],
) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            let inner_w = (width - 24.0).max(200.0);
            ui.set_width(inner_w);
            theme::section_header(ui, "2D Taktiksel Yakınlaştırma", Some("Görüş konisi & mermi izleri"));
            ui.add_space(6.0);

            let scene_size = inner_w.min(280.0);
            let (rect, _) = ui.allocate_exact_size(vec2(inner_w, scene_size), Sense::hover());
            let square = Rect::from_center_size(rect.center(), vec2(scene_size, scene_size));
            let p = ui.painter_at(square);

            let proj = MapProjector::for_match(m);
            let avg_z = (me_pos[2] + opp_pos[2]) * 0.5;
            let lower = proj.has_lower() && !proj.is_on_selected_floor(avg_z, false);

            let uv_a = proj.world_to_uv(me_pos[0], me_pos[1]);
            let uv_b = proj.world_to_uv(opp_pos[0], opp_pos[1]);
            let span = ((uv_a.0 - uv_b.0).abs().max((uv_a.1 - uv_b.1).abs()) * 2.2).clamp(0.14, 0.45);
            let mid_u = (uv_a.0 + uv_b.0) * 0.5;
            let mid_v = (uv_a.1 + uv_b.1) * 0.5;
            let min_u = (mid_u - span * 0.5).clamp(0.0, 1.0 - span);
            let min_v = (mid_v - span * 0.5).clamp(0.0, 1.0 - span);
            let uv_crop = Rect::from_min_max(pos2(min_u, min_v), pos2(min_u + span, min_v + span));

            radar_view::paint_radar_texture_or_grid(
                &p,
                square,
                uv_crop,
                &mut state.radar_cache,
                ui.ctx(),
                &m.map_name,
                lower,
            );
            p.rect_stroke(
                square,
                CornerRadius::same(4),
                Stroke::new(1.0, BORDER_STRONG),
                StrokeKind::Inside,
            );

            let to_scene = |wx: f32, wy: f32| -> Pos2 {
                let (u, v) = proj.world_to_uv(wx, wy);
                pos2(
                    square.left() + ((u - min_u) / span) * square.width(),
                    square.top() + ((v - min_v) / span) * square.height(),
                )
            };

            let p_me = to_scene(me_pos[0], me_pos[1]);
            let p_opp = to_scene(opp_pos[0], opp_pos[1]);

            // Directional View Cones
            let draw_cone = |origin_w: [f32; 3], yaw_deg: f32, col: Color32| {
                let origin_s = to_scene(origin_w[0], origin_w[1]);
                let fov_half = 22.0_f32;
                let ray_len = 280.0_f32;
                let a1 = (yaw_deg - fov_half).to_radians();
                let a2 = (yaw_deg + fov_half).to_radians();
                let t1 = to_scene(origin_w[0] + a1.cos() * ray_len, origin_w[1] + a1.sin() * ray_len);
                let t2 = to_scene(origin_w[0] + a2.cos() * ray_len, origin_w[1] + a2.sin() * ray_len);
                p.add(Shape::convex_polygon(
                    vec![origin_s, t1, t2],
                    theme::with_alpha(col, 48),
                    Stroke::new(1.0, theme::with_alpha(col, 150)),
                ));
            };

            let my_col = theme::side_color(me_side);
            let opp_col = theme::side_color(opp_side);
            draw_cone(me_pos, me_ang[1], my_col);
            draw_cone(opp_pos, opp_ang[1], opp_col);

            // Line of Sight
            p.line_segment(
                [p_me, p_opp],
                Stroke::new(
                    1.2,
                    if d.smoke_between {
                        theme::with_alpha(CT_BLUE, 150)
                    } else {
                        theme::with_alpha(TEXT_SECONDARY, 140)
                    },
                ),
            );

            // Smoke cloud between players if active
            if d.smoke_between {
                let mid_s = pos2((p_me.x + p_opp.x) * 0.5, (p_me.y + p_opp.y) * 0.5);
                p.circle_filled(mid_s, 22.0, theme::with_alpha(TEXT_SECONDARY, 85));
                p.circle_stroke(mid_s, 22.0, Stroke::new(1.2, CT_BLUE));
                p.text(
                    mid_s,
                    Align2::CENTER_CENTER,
                    "SMOKE",
                    FontId::monospace(9.0),
                    TEXT_PRIMARY,
                );
            }

            // Bullet Impacts
            for imp in &d.impacts {
                let ip = to_scene(imp[0], imp[1]);
                p.circle_filled(ip, 2.6, ACCENT_GOLD);
            }

            // Player Pins
            p.circle_filled(p_me, 6.0, my_col);
            p.circle_stroke(p_me, 7.5, Stroke::new(1.5, ACCENT_GOLD));
            p.text(
                pos2(p_me.x, p_me.y - 12.0),
                Align2::CENTER_BOTTOM,
                me_name,
                FontId::proportional(10.5),
                ACCENT_GOLD,
            );

            p.circle_filled(p_opp, 5.5, opp_col);
            p.circle_stroke(p_opp, 6.5, Stroke::new(1.2, TEXT_PRIMARY));
            p.text(
                pos2(p_opp.x, p_opp.y + 11.0),
                Align2::CENTER_TOP,
                opp_name,
                FontId::proportional(10.5),
                TEXT_PRIMARY,
            );
        });
}

#[allow(clippy::too_many_arguments)]
fn render_pov_reticle_card(
    ui: &mut Ui,
    width: f32,
    zoom: f32,
    d: &DuelEncounter,
    me_pos: [f32; 3],
    me_ang: [f32; 2],
    opp_pos: [f32; 3],
    opp_side: TeamSide,
) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            let inner_w = (width - 24.0).max(200.0);
            ui.set_width(inner_w);
            theme::section_header(
                ui,
                "Crosshair-Bağıl POV Projeksiyonu",
                Some(&format!("{zoom:.0}x optik nişangah")),
            );
            ui.add_space(6.0);

            let scene_h = inner_w.min(280.0);
            let (rect, _) = ui.allocate_exact_size(vec2(inner_w, scene_h), Sense::hover());
            let p = ui.painter_at(rect);

            p.rect_filled(rect, CornerRadius::same(4), BG_WELL);
            p.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, BORDER_STRONG),
                StrokeKind::Inside,
            );

            let center = rect.center();
            let px_per_deg = 7.2 * zoom;

            // Degree rings (2°, 5°, 10°)
            for deg in [2.0_f32, 5.0, 10.0] {
                let r = deg * px_per_deg;
                if r < rect.height() * 0.48 {
                    p.circle_stroke(center, r, Stroke::new(1.0, BORDER));
                    p.text(
                        pos2(center.x + 3.0, center.y - r + 2.0),
                        Align2::LEFT_TOP,
                        format!("{deg:.0}°"),
                        FontId::monospace(9.0),
                        TEXT_DIM,
                    );
                }
            }

            // Compute relative yaw/pitch error to opponent
            let dx = opp_pos[0] - me_pos[0];
            let dy = opp_pos[1] - me_pos[1];
            let dz = opp_pos[2] - me_pos[2];
            let horiz = (dx * dx + dy * dy).sqrt().max(1.0);
            let target_yaw = dy.atan2(dx).to_degrees();
            let target_pitch = -(dz.atan2(horiz).to_degrees());

            let yaw_err = wrap_deg(me_ang[1] - target_yaw);
            let pitch_err = wrap_deg(target_pitch - me_ang[0]);
            let total_err = (yaw_err * yaw_err + pitch_err * pitch_err).sqrt();

            let opp_screen = pos2(
                (center.x + yaw_err * px_per_deg).clamp(rect.left() + 18.0, rect.right() - 18.0),
                (center.y + pitch_err * px_per_deg).clamp(rect.top() + 24.0, rect.bottom() - 24.0),
            );

            // Wireframe Opponent Silhouette at relative offset
            let sil_scale = (900.0 / d.distance_units.max(250.0)).clamp(0.45, 1.8) * zoom.sqrt();
            let body_col = theme::side_color(opp_side);
            let torso = Rect::from_center_size(
                pos2(opp_screen.x, opp_screen.y + 10.0 * sil_scale),
                vec2(18.0 * sil_scale, 28.0 * sil_scale),
            );
            p.rect_filled(torso, CornerRadius::same(3), theme::with_alpha(body_col, 48));
            p.rect_stroke(
                torso,
                CornerRadius::same(3),
                Stroke::new(1.2, body_col),
                StrokeKind::Inside,
            );
            let head_center = pos2(opp_screen.x, torso.top() - 7.0 * sil_scale);
            p.circle_filled(
                head_center,
                6.0 * sil_scale,
                theme::with_alpha(ACCENT_GOLD, 60),
            );
            p.circle_stroke(head_center, 6.0 * sil_scale, Stroke::new(1.3, ACCENT_GOLD));

            // Deviation line from crosshair center to target head
            p.line_segment(
                [center, head_center],
                Stroke::new(1.1, theme::with_alpha(DANGER, 180)),
            );

            // Center Crosshair Reticle
            let ch_col = GOOD;
            p.line_segment([pos2(center.x - 10.0, center.y), pos2(center.x - 3.0, center.y)], Stroke::new(1.5, ch_col));
            p.line_segment([pos2(center.x + 3.0, center.y), pos2(center.x + 10.0, center.y)], Stroke::new(1.5, ch_col));
            p.line_segment([pos2(center.x, center.y - 10.0), pos2(center.x, center.y - 3.0)], Stroke::new(1.5, ch_col));
            p.line_segment([pos2(center.x, center.y + 3.0), pos2(center.x, center.y + 10.0)], Stroke::new(1.5, ch_col));
            p.circle_filled(center, 1.5, TEXT_PRIMARY);

            // Bottom Angle Readout Strip
            let first_speed = d
                .shots
                .first()
                .map(|s| format!("{:.0} u/s", s.speed))
                .unwrap_or_else(|| "—".to_owned());
            p.text(
                pos2(rect.left() + 8.0, rect.bottom() - 8.0),
                Align2::LEFT_BOTTOM,
                format!(
                    "Yaw: {yaw_err:+.1}°  Pitch: {pitch_err:+.1}°  Sapma: {total_err:.1}°  |  İlk Hız: {first_speed}"
                ),
                FontId::monospace(10.0),
                if total_err <= 2.5 {
                    GOOD
                } else if total_err <= 6.0 {
                    WARN
                } else {
                    DANGER
                },
            );
        });
}

fn render_ttd_histogram(
    ui: &mut Ui,
    width: f32,
    duels: &[&DuelEncounter],
    sp_id: Option<&str>,
) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            let inner_w = (width - 24.0).max(200.0);
            ui.set_width(inner_w);
            theme::section_header(ui, "TTD Reaksiyon Dağılımı", Some("Milisaniye aralıkları"));
            ui.add_space(6.0);

            let mut buckets = [0_u32; 5]; // <150, 150-220, 220-300, 300-450, 450+
            for d in duels {
                let ttd = if sp_id == Some(d.player_b.as_str()) {
                    d.ttd_b_ms
                } else {
                    d.ttd_a_ms
                };
                if let Some(ms) = ttd {
                    if ms < 150.0 {
                        buckets[0] += 1;
                    } else if ms < 220.0 {
                        buckets[1] += 1;
                    } else if ms < 300.0 {
                        buckets[2] += 1;
                    } else if ms < 450.0 {
                        buckets[3] += 1;
                    } else {
                        buckets[4] += 1;
                    }
                }
            }

            let labels = ["<150ms", "150-220", "220-300", "300-450", "450ms+"];
            let colors = [GOOD, CT_BLUE, ACCENT_GOLD, T_SAND, DANGER];
            let max_c = (*buckets.iter().max().unwrap_or(&1)).max(1) as f32;

            let (rect, _) = ui.allocate_exact_size(vec2(inner_w, 130.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(4), BG_WELL);
            p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, BORDER), StrokeKind::Inside);

            let col_w = (rect.width() - 24.0) / 5.0;
            let base_y = rect.bottom() - 22.0;
            let max_bar_h = rect.height() - 42.0;

            for i in 0..5 {
                let x_center = rect.left() + 12.0 + col_w * (i as f32 + 0.5);
                let bh = (buckets[i] as f32 / max_c) * max_bar_h;
                let bar_w = (col_w * 0.55).max(16.0);
                if bh > 1.0 {
                    let br = Rect::from_min_max(
                        pos2(x_center - bar_w * 0.5, base_y - bh),
                        pos2(x_center + bar_w * 0.5, base_y),
                    );
                    p.rect_filled(br, CornerRadius::same(2), colors[i]);
                }
                p.text(
                    pos2(x_center, base_y - bh - 4.0),
                    Align2::CENTER_BOTTOM,
                    format!("{}", buckets[i]),
                    FontId::monospace(10.5),
                    TEXT_PRIMARY,
                );
                p.text(
                    pos2(x_center, rect.bottom() - 8.0),
                    Align2::CENTER_CENTER,
                    labels[i],
                    FontId::monospace(9.5),
                    TEXT_SECONDARY,
                );
            }
        });
}

fn render_weapon_distance_matrix(
    ui: &mut Ui,
    width: f32,
    duels: &[&DuelEncounter],
    sp_id: Option<&str>,
) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            let inner_w = (width - 24.0).max(200.0);
            ui.set_width(inner_w);
            theme::section_header(ui, "Silah × Mesafe Matrisi", Some("Kazanma oranı %"));
            ui.add_space(6.0);

            // Rows: Rifle, Sniper, Pistol, SMG | Cols: 0-400, 400-900, 900-1600, 1600+
            let classes = [
                WeaponClass::Rifle,
                WeaponClass::Sniper,
                WeaponClass::Pistol,
                WeaponClass::Smg,
            ];
            let mut wins = [[0_u32; 4]; 4];
            let mut total = [[0_u32; 4]; 4];

            for d in duels {
                let is_b = sp_id == Some(d.player_b.as_str());
                let wep = if is_b { &d.weapon_b } else { &d.weapon_a };
                let wc = classify_weapon_name(wep);
                let Some(row_idx) = classes.iter().position(|c| *c == wc) else {
                    continue;
                };
                let col_idx = if d.distance_units < 400.0 {
                    0
                } else if d.distance_units < 900.0 {
                    1
                } else if d.distance_units < 1600.0 {
                    2
                } else {
                    3
                };
                let out = sp_id.map(|id| d.outcome_for(id)).unwrap_or(d.outcome_for_a);
                if out != DuelOutcome::Unresolved {
                    total[row_idx][col_idx] += 1;
                    if out == DuelOutcome::Win {
                        wins[row_idx][col_idx] += 1;
                    }
                }
            }

            Grid::new("duel_weapon_dist_grid")
                .num_columns(5)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(theme::ui_text("Sınıf", 10.5, TEXT_DIM));
                    for r_lbl in ["0–400u", "400–900u", "900–1600u", "1600u+"] {
                        ui.label(theme::mono_text(r_lbl, 10.0, TEXT_DIM));
                    }
                    ui.end_row();

                    for (ri, cls) in classes.iter().enumerate() {
                        ui.label(theme::ui_text(cls.label_tr(), 11.5, TEXT_PRIMARY));
                        for ci in 0..4 {
                            let t = total[ri][ci];
                            if t == 0 {
                                ui.label(theme::mono_text("—", 11.0, TEXT_DIM));
                            } else {
                                let w = wins[ri][ci];
                                let pct = w as f32 * 100.0 / t as f32;
                                let col = if pct >= 55.0 {
                                    GOOD
                                } else if pct >= 42.0 {
                                    TEXT_PRIMARY
                                } else {
                                    DANGER
                                };
                                theme::mono_badge(
                                    ui,
                                    &format!("{pct:.0}% ({w}/{t})"),
                                    col,
                                    theme::with_alpha(col, 20),
                                );
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

fn wrap_deg(mut deg: f32) -> f32 {
    while deg > 180.0 {
        deg -= 360.0;
    }
    while deg < -180.0 {
        deg += 360.0;
    }
    deg
}

fn classify_weapon_name(w: &str) -> WeaponClass {
    let lower = w.to_lowercase();
    if lower.contains("awp")
        || lower.contains("ssg08")
        || lower.contains("scar")
        || lower.contains("g3sg1")
    {
        WeaponClass::Sniper
    } else if lower.contains("ak")
        || lower.contains("m4")
        || lower.contains("galil")
        || lower.contains("famas")
        || lower.contains("aug")
        || lower.contains("sg55")
    {
        WeaponClass::Rifle
    } else if lower.contains("glock")
        || lower.contains("usp")
        || lower.contains("hkp2000")
        || lower.contains("p250")
        || lower.contains("deagle")
        || lower.contains("fiveseven")
        || lower.contains("tec9")
        || lower.contains("cz75")
        || lower.contains("elite")
        || lower.contains("revolver")
    {
        WeaponClass::Pistol
    } else if lower.contains("mp9")
        || lower.contains("mac10")
        || lower.contains("mp7")
        || lower.contains("mp5")
        || lower.contains("ump")
        || lower.contains("p90")
        || lower.contains("bizon")
    {
        WeaponClass::Smg
    } else if lower.contains("nova")
        || lower.contains("xm1014")
        || lower.contains("mag7")
        || lower.contains("sawedoff")
    {
        WeaponClass::Shotgun
    } else {
        WeaponClass::Other
    }
}
