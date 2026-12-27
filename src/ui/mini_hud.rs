use crate::theme::{
    self, ACCENT_GOLD, BG_CANVAS, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD,
    TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use crate::ui::{UiAction, UiContext, UiState};
use eframe::egui::{Align, CentralPanel, CornerRadius, Frame, Layout, Margin, Sense, Stroke, Ui, vec2};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    let gsi = uctx.live_gsi;

    CentralPanel::default()
        .frame(
            Frame::new()
                .fill(BG_CANVAS)
                .stroke(Stroke::new(1.0, BORDER_STRONG))
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| {
            // 1. Top Micro Bar: Logo dot + Score + RAM + Return button
            ui.horizontal(|ui| {
                let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                let dot_col = if gsi.connected { GOOD } else { TEXT_DIM };
                ui.painter().circle_filled(dot_r.center(), 3.2, dot_col);

                if gsi.connected {
                    ui.label(theme::mono_text(format!("CT {}", gsi.ct_score), 13.0, CT_BLUE).strong());
                    ui.label(theme::mono_text(":", 12.0, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{} T", gsi.t_score), 13.0, T_SAND).strong());
                    ui.label(theme::mono_text(format!("R{}", gsi.round), 11.5, ACCENT_GOLD));
                } else {
                    ui.label(theme::ui_text("TRACER HUD", 12.0, TEXT_PRIMARY).strong());
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::accent_button(ui, "Tam Pencereye Dön").clicked() {
                        state.mini_hud_mode = false;
                        actions.push(UiAction::ToggleMiniHud);
                    }
                    ui.label(theme::mono_text(
                        format!("{:.0}MB", uctx.ram_mb),
                        10.5,
                        TEXT_DIM,
                    ));
                });
            });

            ui.add_space(5.0);
            theme::hairline_h(ui);
            ui.add_space(5.0);

            if !gsi.connected {
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(theme::ui_text("CS2 GSI Bekleniyor...", 12.5, TEXT_PRIMARY).strong());
                        ui.label(theme::mono_text(
                            format!("Port {} dinleniyor", uctx.settings.gsi_port),
                            11.0,
                            TEXT_SECONDARY,
                        ));
                        ui.add_space(6.0);
                        if theme::subtle_button(ui, "GSI .cfg Kur").clicked() {
                            actions.push(UiAction::InstallGsi);
                        }
                    });
                return;
            }

            // 2. Phase, Money & Bomb Strip
            Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let phase_lbl = match gsi.round_phase.as_str() {
                            "freezetime" => "FREEZE",
                            "live" => "CANLI",
                            "over" => "SONUÇ",
                            other => other,
                        };
                        ui.label(theme::mono_text(phase_lbl, 11.0, TEXT_PRIMARY).strong());
                        if let Some(secs) = gsi.phase_ends_in {
                            ui.label(theme::mono_text(format!("{secs:.0}s"), 11.0, TEXT_SECONDARY));
                        }
                        ui.label(theme::mono_text(format!("${}", gsi.money), 11.5, ACCENT_GOLD));

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if gsi.bomb_state == "planted" {
                                let rem = gsi.bomb_countdown.unwrap_or(0.0);
                                ui.label(
                                    theme::mono_text(format!("C4 {rem:.1}s"), 11.5, DANGER).strong(),
                                );
                            } else if let Some(adv) = &gsi.advice {
                                if !adv.buy_call.is_empty() {
                                    theme::mono_badge(
                                        ui,
                                        &adv.buy_call,
                                        ACCENT_GOLD,
                                        theme::with_alpha(ACCENT_GOLD, 24),
                                    );
                                }
                            }
                        });
                    });
                });

            ui.add_space(6.0);

            // 3. Concise Live Tip
            Frame::new()
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(9, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(adv) = &gsi.advice {
                        let tone_col = theme::severity_color(adv.tone);
                        ui.label(theme::ui_text(&adv.headline, 12.0, tone_col).strong());
                        if !adv.utility_tip.is_empty() {
                            ui.label(theme::ui_text(&adv.utility_tip, 11.0, TEXT_SECONDARY));
                        }
                    } else if gsi.is_training_map {
                        ui.label(theme::ui_text(
                            format!(
                                "Antrenman: {} atış · {} kill",
                                gsi.training_shots, gsi.training_kills
                            ),
                            12.0,
                            ACCENT_GOLD,
                        ));
                    } else {
                        ui.label(theme::ui_text("Tur telemetrisi izleniyor...", 11.5, TEXT_DIM));
                    }
                });

            ui.add_space(6.0);

            // 4. Bottom Micro Trigger Ratio Bar
            let total = (gsi.live_stable_shots + gsi.live_moving_shots).max(1);
            let moving_pct = gsi.live_moving_shots as f32 * 100.0 / total as f32;
            let stable_pct = 100.0 - moving_pct;
            ui.horizontal(|ui| {
                ui.label(theme::mono_text(
                    format!("Stabil: {} ({stable_pct:.0}%)", gsi.live_stable_shots),
                    10.5,
                    if stable_pct >= 84.0 { GOOD } else { WARN },
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::mono_text(
                        format!(
                            "Hareketli: {} ({moving_pct:.0}%)  ·  {:.0}u/s",
                            gsi.live_moving_shots, gsi.est_speed
                        ),
                        10.5,
                        if moving_pct <= 15.0 { TEXT_SECONDARY } else { DANGER },
                    ));
                });
            });
            ui.add_space(2.0);
            theme::paint_progress_bar(
                ui,
                ui.available_width(),
                4.0,
                stable_pct / 100.0,
                if stable_pct >= 84.0 { GOOD } else { WARN },
                BG_WELL,
            );
        });
}
