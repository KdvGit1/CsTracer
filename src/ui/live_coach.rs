use crate::model::{GamePerformanceState, LiveGsiState};
use crate::theme::{
    self, ACCENT_GOLD, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use crate::ui::{NavTab, UiAction, UiContext, UiState};
use eframe::egui::{
    Align, CornerRadius, Frame, Grid, Layout, Margin, Rect, ScrollArea, Sense, Stroke, Ui, pos2,
    vec2,
};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    let gsi = uctx.live_gsi;

    // 1. GSI Connection & Installer Card
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let dot_col = if gsi.connected {
                match gsi.performance_state {
                    GamePerformanceState::Active | GamePerformanceState::Spectating => GOOD,
                    _ => ACCENT_GOLD,
                }
            } else {
                TEXT_DIM
            };
            let (dr, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dr.center(), 4.2, dot_col);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(theme::ui_text("CS2 Game State Integration (GSI)", 13.0, TEXT_PRIMARY).strong());
                ui.label(theme::mono_text(
                    format!("{}  ·  Port: {}", uctx.gsi_status_text, uctx.settings.gsi_port),
                    11.0,
                    TEXT_SECONDARY,
                ));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::accent_button(ui, "GSI .cfg Kur").clicked() {
                    actions.push(UiAction::InstallGsi);
                }
                if theme::subtle_button(ui, "Mini HUD Aç").clicked() {
                    state.mini_hud_mode = true;
                    actions.push(UiAction::ToggleMiniHud);
                }
                if theme::subtle_button(ui, "Yol Ayarları").clicked() {
                    state.active_tab = NavTab::Settings;
                }
            });
        });
    });

    ui.add_space(10.0);

    if !gsi.connected {
        render_waiting_state(ui, uctx.settings.gsi_port, actions);
        return;
    }

    if gsi.is_training_map {
        render_training_mode(ui, gsi);
        return;
    }

    // 2. Live Match Scoreboard Banner
    render_live_scoreboard_banner(ui, gsi);
    ui.add_space(10.0);

    // 3. Anti-Repetition Tactical Advice Card
    render_advice_card(ui, gsi);
    ui.add_space(10.0);

    // 4. Two-Column Live Telemetry: Trigger Discipline + Player Status Strip
    let total_w = ui.available_width();
    if total_w >= 820.0 {
        let half_w = ((total_w - 10.0) / 2.0).max(280.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(half_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(half_w);
                render_trigger_discipline_card(ui, gsi);
            });
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(vec2(half_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(half_w);
                render_player_vitals_card(ui, gsi);
            });
        });
    } else {
        render_trigger_discipline_card(ui, gsi);
        ui.add_space(10.0);
        render_player_vitals_card(ui, gsi);
    }

    // 5. Spectator / Ally Table (when populated)
    if !gsi.spectator_allies.is_empty() {
        ui.add_space(10.0);
        render_spectator_allies(ui, gsi);
    }
}

fn render_waiting_state(ui: &mut Ui, port: u16, actions: &mut Vec<UiAction>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "CS2 Canlı Telemetri Bekleniyor",
            Some(&format!("127.0.0.1:{port}")),
        );
        ui.add_space(8.0);
        ui.label(theme::ui_text(
            "TRACER yerel HTTP GSI dinleyicisi aktif. CS2 açıldığında tur fazı, ekonomi çağrıları, bomba sayacı ve canlı hareket disiplini otomatik akar.",
            12.5,
            TEXT_SECONDARY,
        ));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::accent_button(ui, "gamestate_integration_tracer.cfg Kur").clicked() {
                actions.push(UiAction::InstallGsi);
            }
        });
    });
}

fn render_training_mode(ui: &mut Ui, gsi: &LiveGsiState) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::badge(ui, "ATÖLYE / ANTRENMAN MODU", ACCENT_GOLD, theme::with_alpha(ACCENT_GOLD, 26));
            ui.label(
                theme::ui_text(crate::ui::display_map_name(&gsi.map_name), 15.0, TEXT_PRIMARY)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::mono_text(&gsi.local_name, 12.0, TEXT_SECONDARY));
            });
        });
        ui.add_space(10.0);

        let avail = ui.available_width();
        let cw = ((avail - 32.0) / 5.0).max(115.0);
        let total = (gsi.live_stable_shots + gsi.live_moving_shots).max(1);
        let stable_pct = gsi.live_stable_shots as f32 * 100.0 / total as f32;

        ui.horizontal_wrapped(|ui| {
            theme::kpi_tile(
                ui,
                cw,
                "ANTRENMAN ATIŞ",
                &format!("{}", gsi.training_shots),
                TEXT_PRIMARY,
                None,
                TEXT_DIM,
                None,
            );
            theme::kpi_tile(
                ui,
                cw,
                "ANTRENMAN KILL",
                &format!("{}", gsi.training_kills),
                GOOD,
                None,
                TEXT_DIM,
                None,
            );
            theme::kpi_tile(
                ui,
                cw,
                "STABİL ATIŞ",
                &format!("{stable_pct:.1}%"),
                if stable_pct >= 84.0 { GOOD } else { WARN },
                None,
                TEXT_DIM,
                Some(&format!("{} stabil", gsi.live_stable_shots)),
            );
            theme::kpi_tile(
                ui,
                cw,
                "HAREKETLİ ATIŞ",
                &format!("{}", gsi.live_moving_shots),
                if gsi.live_moving_shots == 0 { GOOD } else { DANGER },
                None,
                TEXT_DIM,
                Some("Anlık kayma tespiti"),
            );
            theme::kpi_tile(
                ui,
                cw,
                "ANLIK HIZ",
                &format!("{:.0} u/s", gsi.est_speed),
                if gsi.est_speed <= 85.0 { GOOD } else { WARN },
                None,
                TEXT_DIM,
                gsi.active_weapon.as_ref().map(|w| w.name.as_str()),
            );
        });
    });
}

fn render_live_scoreboard_banner(ui: &mut Ui, gsi: &LiveGsiState) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::badge(
                ui,
                &crate::ui::display_map_name(&gsi.map_name),
                TEXT_PRIMARY,
                BG_WELL,
            );
            Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER_STRONG))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::mono_text(format!("CT {}", gsi.ct_score), 16.0, CT_BLUE).strong());
                        ui.label(theme::mono_text(":", 15.0, TEXT_DIM));
                        ui.label(theme::mono_text(format!("{} T", gsi.t_score), 16.0, T_SAND).strong());
                    });
                });

            theme::mono_badge(
                ui,
                &format!("Tur R{}", gsi.round),
                ACCENT_GOLD,
                theme::with_alpha(ACCENT_GOLD, 22),
            );
            let phase_txt = match gsi.round_phase.as_str() {
                "freezetime" => "SATIN ALMA (FREEZETIME)",
                "live" => "CANLI TUR",
                "over" => "TUR BİTTİ",
                other => other,
            };
            theme::badge(ui, phase_txt, TEXT_PRIMARY, BG_WELL);

            if let Some(secs) = gsi.phase_ends_in {
                theme::mono_badge(ui, &format!("{secs:.1}s"), TEXT_SECONDARY, BG_WELL);
            }

            if gsi.consecutive_losses > 0 {
                theme::mono_badge(
                    ui,
                    &format!("Kayıp Serisi: {} (Bonus ${})", gsi.consecutive_losses, gsi.loss_bonus),
                    T_SAND,
                    BG_WELL,
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !gsi.bomb_state.is_empty() && gsi.bomb_state != "none" {
                    let (b_txt, b_col) = match gsi.bomb_state.as_str() {
                        "planted" => (
                            format!(
                                "BOMBA KURULU {}",
                                gsi.bomb_countdown
                                    .map(|c| format!("{c:.1}s"))
                                    .unwrap_or_default()
                            ),
                            DANGER,
                        ),
                        "defused" => ("BOMBA İMHA EDİLDİ".to_owned(), CT_BLUE),
                        "exploded" => ("BOMBA PATLADI".to_owned(), T_SAND),
                        other => (other.to_uppercase(), ACCENT_GOLD),
                    };
                    theme::badge(ui, &b_txt, b_col, theme::with_alpha(b_col, 28));
                }
            });
        });

        // Bomb countdown bar when planted
        if gsi.bomb_state == "planted" {
            if let Some(rem) = gsi.bomb_countdown {
                ui.add_space(6.0);
                let frac = (rem / 40.0).clamp(0.0, 1.0);
                let bar_col = if rem <= 10.0 { DANGER } else { T_SAND };
                theme::paint_progress_bar(ui, ui.available_width(), 6.0, frac, bar_col, BG_WELL);
            }
        }
    });
}

fn render_advice_card(ui: &mut Ui, gsi: &LiveGsiState) {
    let Some(advice) = &gsi.advice else {
        theme::compact_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::ui_text(
                "Aktif taktik öneri bekleniyor — tur fazı değiştiğinde otomatik güncellenir.",
                12.5,
                TEXT_DIM,
            ));
        });
        return;
    };

    let tone_col = theme::severity_color(advice.tone);
    let resp = Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, theme::with_alpha(tone_col, 130)))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(13))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                theme::mono_badge(
                    ui,
                    &format!("R{}", advice.round),
                    TEXT_SECONDARY,
                    BG_WELL,
                );
                theme::badge(
                    ui,
                    &advice.category,
                    tone_col,
                    theme::with_alpha(tone_col, 24),
                );
                if !advice.buy_call.is_empty() {
                    theme::badge(
                        ui,
                        &advice.buy_call,
                        ACCENT_GOLD,
                        theme::with_alpha(ACCENT_GOLD, 28),
                    );
                }
            });
            ui.add_space(6.0);
            ui.label(theme::ui_text(&advice.headline, 15.0, TEXT_PRIMARY).strong());
            ui.add_space(3.0);
            ui.label(theme::ui_text(&advice.detail, 12.5, TEXT_SECONDARY));
            if !advice.utility_tip.is_empty() {
                ui.add_space(6.0);
                Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(theme::mono_text("UTİLİTY", 10.5, CT_BLUE).strong());
                            ui.label(theme::ui_text(&advice.utility_tip, 12.0, TEXT_PRIMARY));
                        });
                    });
            }
        });

    let r = resp.response.rect;
    let stripe = Rect::from_min_size(pos2(r.left() + 1.0, r.top() + 5.0), vec2(3.0, r.height() - 10.0));
    ui.painter().rect_filled(stripe, CornerRadius::same(1), tone_col);
}

fn format_cs_item(raw: &str) -> String {
    let key = raw.strip_prefix("weapon_").unwrap_or(raw).to_lowercase();
    match key.as_str() {
        "m4a1_silencer" => "M4A1-S".to_owned(),
        "m4a1" => "M4A4".to_owned(),
        "usp_silencer" => "USP-S".to_owned(),
        "ak47" => "AK-47".to_owned(),
        "awp" => "AWP".to_owned(),
        "deagle" => "Desert Eagle".to_owned(),
        "glock" => "Glock-18".to_owned(),
        "p250" => "P250".to_owned(),
        "fiveseven" => "Five-SeveN".to_owned(),
        "cz75a" => "CZ75-Auto".to_owned(),
        "tec9" => "Tec-9".to_owned(),
        "hkp2000" => "P2000".to_owned(),
        "ssg08" => "SSG 08".to_owned(),
        "smokegrenade" => "Smoke".to_owned(),
        "flashbang" => "Flash".to_owned(),
        "hegrenade" => "HE".to_owned(),
        "molotov" => "Molotov".to_owned(),
        "incgrenade" => "Yanıcı".to_owned(),
        "decoy" => "Decoy".to_owned(),
        "knife" | "knife_t" => "Bıçak".to_owned(),
        "c4" => "C4".to_owned(),
        other => other.replace('_', " ").to_uppercase(),
    }
}

fn render_trigger_discipline_card(ui: &mut Ui, gsi: &LiveGsiState) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Canlı Tetik & Hareket Disiplini", None);
        ui.add_space(8.0);

        let raw_total = gsi.live_stable_shots + gsi.live_moving_shots;
        let (stable_pct, moving_pct, ratio_txt, ratio_col) = if raw_total == 0 {
            (0.0_f32, 0.0_f32, "— (atış bekleniyor)".to_owned(), TEXT_DIM)
        } else {
            let sp = gsi.live_stable_shots as f32 * 100.0 / raw_total as f32;
            let mp = 100.0 - sp;
            (
                sp,
                mp,
                format!("{sp:.1}% stabil"),
                if sp >= 84.0 { GOOD } else { WARN },
            )
        };

        ui.horizontal(|ui| {
            ui.label(theme::ui_text("Anlık Counter-Strafe Oranı", 12.0, TEXT_SECONDARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::mono_text(ratio_txt, 13.0, ratio_col));
            });
        });
        theme::paint_progress_bar(
            ui,
            ui.available_width(),
            8.0,
            if raw_total == 0 { 0.0 } else { stable_pct / 100.0 },
            if stable_pct >= 84.0 { GOOD } else { WARN },
            BG_WELL,
        );

        ui.add_space(10.0);
        Grid::new("live_trigger_grid")
            .num_columns(4)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                ui.label(theme::ui_text("Stabil Atış", 11.5, TEXT_DIM));
                ui.label(theme::mono_text(format!("{}", gsi.live_stable_shots), 13.0, GOOD));
                ui.label(theme::ui_text("Hareketli Atış", 11.5, TEXT_DIM));
                ui.label(theme::mono_text(
                    format!("{} ({:.0}%)", gsi.live_moving_shots, moving_pct),
                    13.0,
                    if gsi.live_moving_shots > 3 { DANGER } else { TEXT_PRIMARY },
                ));
                ui.end_row();

                ui.label(theme::ui_text("Panik Reload", 11.5, TEXT_DIM));
                ui.label(theme::mono_text(
                    format!("{}", gsi.live_unnecessary_reloads),
                    13.0,
                    if gsi.live_unnecessary_reloads > 2 { WARN } else { GOOD },
                ));
                ui.label(theme::ui_text("Anlık Hız", 11.5, TEXT_DIM));
                ui.label(theme::mono_text(
                    format!("{:.0} u/s", gsi.est_speed),
                    13.0,
                    if gsi.est_speed <= 85.0 { GOOD } else { DANGER },
                ));
                ui.end_row();
            });
    });
}

fn render_player_vitals_card(ui: &mut Ui, gsi: &LiveGsiState) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_header(ui, "Oyuncu Durumu", Some(&gsi.local_name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::badge(
                    ui,
                    gsi.local_team.label_tr(),
                    theme::side_color(gsi.local_team),
                    BG_WELL,
                );
            });
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            theme::mono_badge(
                ui,
                &format!("HP {}", gsi.health),
                if gsi.health <= 25 { DANGER } else { GOOD },
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Zırh {}{}", gsi.armor, if gsi.helmet { "+K" } else { "" }),
                CT_BLUE,
                BG_WELL,
            );
            theme::mono_badge(ui, &format!("${}", gsi.money), ACCENT_GOLD, BG_WELL);
            theme::mono_badge(
                ui,
                &format!("Ekipman ${}", gsi.equip_value),
                TEXT_SECONDARY,
                BG_WELL,
            );
            if gsi.defuse_kit {
                theme::badge(ui, "Kit", CT_BLUE, theme::with_alpha(CT_BLUE, 26));
            }
            if gsi.flashed > 20 {
                theme::badge(ui, "Kör!", WARN, theme::with_alpha(WARN, 32));
            }
            if gsi.smoked > 20 {
                theme::badge(ui, "Smoke İçi", TEXT_SECONDARY, BG_WELL);
            }
            if gsi.burning > 20 {
                theme::badge(ui, "Yanıyor!", DANGER, theme::with_alpha(DANGER, 36));
            }
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(w) = &gsi.active_weapon {
                let ammo = match (w.ammo_clip, w.ammo_reserve) {
                    (Some(c), Some(r)) => format!(" [{c}/{r}]"),
                    _ => String::new(),
                };
                ui.label(theme::mono_text(
                    format!("Silah: {}{ammo}", format_cs_item(&w.name)),
                    12.0,
                    TEXT_PRIMARY,
                ));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::mono_text(
                    format!(
                        "Maç: {}/{}/{}  |  Tur: {}K ({} dmg)",
                        gsi.match_kills,
                        gsi.match_deaths,
                        gsi.match_assists,
                        gsi.round_kills,
                        gsi.round_totaldmg
                    ),
                    11.5,
                    TEXT_SECONDARY,
                ));
            });
        });

        if !gsi.grenades.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::ui_text("Bombalar:", 11.0, TEXT_DIM));
                for g in &gsi.grenades {
                    theme::mono_badge(ui, &format_cs_item(g), TEXT_PRIMARY, BG_WELL);
                }
            });
        }
    });
}

fn render_spectator_allies(ui: &mut Ui, gsi: &LiveGsiState) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Takım Arkadaşları (İzleme / Ekonomi)", None);
        ui.add_space(6.0);

        ScrollArea::horizontal()
            .id_salt("live_allies_hscroll")
            .show(ui, |ui| {
                Grid::new("live_allies_grid")
                    .num_columns(7)
                    .striped(true)
                    .spacing([16.0, 5.0])
                    .show(ui, |ui| {
                        for h in ["Oyuncu", "Taraf", "Can", "Zırh", "Para", "Silah", "Bombalar"] {
                            ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                        }
                        ui.end_row();

                        for a in &gsi.spectator_allies {
                            ui.label(theme::ui_text(&a.name, 12.0, TEXT_PRIMARY));
                            ui.label(theme::mono_text(
                                a.team.label_tr(),
                                11.5,
                                theme::side_color(a.team),
                            ));
                            ui.label(theme::mono_text(
                                format!("{}", a.health),
                                11.5,
                                if a.health == 0 {
                                    TEXT_DIM
                                } else if a.health <= 25 {
                                    DANGER
                                } else {
                                    GOOD
                                },
                            ));
                            ui.label(theme::mono_text(format!("{}", a.armor), 11.5, TEXT_SECONDARY));
                            ui.label(theme::mono_text(format!("${}", a.money), 11.5, ACCENT_GOLD));
                            ui.label(theme::mono_text(&a.weapon, 11.5, TEXT_PRIMARY));
                            ui.label(theme::mono_text(
                                if a.grenades.is_empty() {
                                    "—".to_owned()
                                } else {
                                    a.grenades.join(", ")
                                },
                                11.0,
                                TEXT_SECONDARY,
                            ));
                            ui.end_row();
                        }
                    });
            });
    });
}
