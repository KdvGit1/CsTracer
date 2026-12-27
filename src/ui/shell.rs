use crate::model::GamePerformanceState;
use crate::theme::{self, ACCENT_GOLD, BG_ACTIVE, BG_CANVAS, BG_HOVER, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, DANGER, GOOD, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::ui::{
    NavTab, UiAction, UiContext, UiState, analysis, growth, home, live_coach, matches, settings,
    squad_view,
};
use eframe::egui::{
    self, Align, Align2, Area, CentralPanel, Color32, ComboBox, CornerRadius, Frame, Id, Layout,
    Margin, Order, Panel, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // 1. Full-height 184px Swiss Left Sidebar
    let left_resp = Panel::left("tracer_sidebar")
        .exact_size(184.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(BG_PANEL)
                .inner_margin(Margin::symmetric(10, 12)),
        )
        .show(ui, |ui| {
            render_sidebar(ui, state, uctx);
        });
    ui.painter().line_segment(
        [
            left_resp.response.rect.right_top(),
            left_resp.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, BORDER),
    );

    // 2. 38px Top Telemetry Bar
    let top_resp = Panel::top("tracer_topbar")
        .exact_size(38.0)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(BG_PANEL)
                .inner_margin(Margin::symmetric(14, 5)),
        )
        .show(ui, |ui| {
            render_topbar(ui, state, uctx, actions);
        });
    ui.painter().line_segment(
        [
            top_resp.response.rect.left_bottom(),
            top_resp.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, BORDER),
    );

    // 3. Central Workspace
    CentralPanel::default()
        .frame(
            Frame::new()
                .fill(BG_CANVAS)
                .inner_margin(Margin::symmetric(16, 12)),
        )
        .show(ui, |ui| {
            render_status_strips(ui, uctx, actions);

            match state.active_tab {
                NavTab::Home => {
                    ScrollArea::vertical()
                        .id_salt("scroll_home")
                        .auto_shrink([false, false])
                        .show(ui, |ui| home::render(ui, state, uctx, actions));
                }
                NavTab::Matches => {
                    ScrollArea::vertical()
                        .id_salt("scroll_matches")
                        .auto_shrink([false, false])
                        .show(ui, |ui| matches::render(ui, state, uctx, actions));
                }
                NavTab::Analysis => {
                    analysis::render(ui, state, uctx, actions);
                }
                NavTab::Growth => {
                    ScrollArea::vertical()
                        .id_salt("scroll_growth")
                        .auto_shrink([false, false])
                        .show(ui, |ui| growth::render(ui, state, uctx, actions));
                }
                NavTab::Live => {
                    ScrollArea::vertical()
                        .id_salt("scroll_live")
                        .auto_shrink([false, false])
                        .show(ui, |ui| live_coach::render(ui, state, uctx, actions));
                }
                NavTab::Squad => {
                    ScrollArea::vertical()
                        .id_salt("scroll_squad")
                        .auto_shrink([false, false])
                        .show(ui, |ui| squad_view::render(ui, state, uctx, actions));
                }
                NavTab::Settings => {
                    ScrollArea::vertical()
                        .id_salt("scroll_settings")
                        .auto_shrink([false, false])
                        .show(ui, |ui| settings::render(ui, state, uctx, actions));
                }
            }
        });

    if state.show_notifications_drawer {
        render_notifications_popover(ui, state, uctx, actions);
    }
}

fn render_sidebar(ui: &mut Ui, state: &mut UiState, uctx: &UiContext<'_>) {
    // Brand Header
    ui.horizontal(|ui| {
        let (logo_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        theme::paint_tracer_logo(ui.painter(), logo_rect.center(), 26.0);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(theme::ui_text("TRACER", 14.5, TEXT_PRIMARY).strong());
            ui.label(theme::mono_text("CS2 TELEMETRİ", 9.5, TEXT_DIM));
        });
    });

    ui.add_space(10.0);
    theme::hairline_h(ui);
    ui.add_space(10.0);

    // Primary Nav Items
    for tab in NavTab::PRIMARY {
        let active = state.active_tab == tab;
        let show_live_dot = tab == NavTab::Live && uctx.live_gsi.connected;
        if nav_item_button(ui, tab, active, show_live_dot) {
            state.active_tab = tab;
        }
        ui.add_space(2.0);
    }

    // Bottom Settings & Version Footer
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(theme::mono_text("v2.0 RUST", 10.5, TEXT_DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let unread = uctx.notifications.iter().filter(|n| !n.read).count();
                if unread > 0 {
                    theme::mono_badge(
                        ui,
                        &format!("{unread} yeni"),
                        ACCENT_GOLD,
                        theme::with_alpha(ACCENT_GOLD, 24),
                    );
                }
            });
        });

        ui.add_space(6.0);
        theme::hairline_h(ui);
        ui.add_space(6.0);

        let active = state.active_tab == NavTab::Settings;
        if nav_item_button(ui, NavTab::Settings, active, false) {
            state.active_tab = NavTab::Settings;
        }
    });
}

fn nav_item_button(ui: &mut Ui, tab: NavTab, active: bool, live_dot: bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let hovered = resp.hovered();

    let bg = if active {
        BG_ACTIVE
    } else if hovered {
        BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        TEXT_PRIMARY
    } else if hovered {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let icon_col = if active { ACCENT_GOLD } else { fg };

    let p = ui.painter();
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(4), bg);
    }
    if active {
        let stripe = Rect::from_min_size(
            pos2(rect.left(), rect.top() + 4.0),
            vec2(2.0, rect.height() - 8.0),
        );
        p.rect_filled(stripe, CornerRadius::same(1), ACCENT_GOLD);
    }

    let icon_center = pos2(rect.left() + 18.0, rect.center().y);
    theme::paint_nav_icon(p, icon_center, tab.icon_kind(), icon_col);

    p.text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        tab.label_tr(),
        egui::FontId::proportional(13.0),
        fg,
    );

    if live_dot {
        p.circle_filled(pos2(rect.right() - 12.0, rect.center().y), 3.5, GOOD);
    }

    resp.clicked()
}

fn render_topbar(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal_centered(|ui| {
        // Left: Breadcrumb + Player Badge/Selector
        let page_title = match state.active_tab {
            NavTab::Analysis => format!(
                "{} / {}",
                state.active_tab.label_tr(),
                state.analysis_sub_tab.label_tr()
            ),
            other => other.label_tr().to_owned(),
        };
        ui.label(theme::ui_text(page_title, 13.0, TEXT_PRIMARY).strong());
        ui.add_space(6.0);
        theme::hairline_v(ui, 16.0);
        ui.add_space(6.0);

        let current_player_label = if let Some(m) = uctx.selected_match {
            crate::ui::resolve_selected_player(
                m,
                uctx.selected_player_steam_id,
                &uctx.settings.player_steam_id,
            )
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Oyuncu Seç".to_owned())
        } else if !uctx.settings.player_name.is_empty() {
            uctx.settings.player_name.clone()
        } else if !uctx.settings.player_steam_id.is_empty() {
            uctx.settings.player_steam_id.clone()
        } else {
            "Oyuncu Tanımlanmadı".to_owned()
        };

        if let Some(m) = uctx.selected_match {
            ComboBox::from_id_salt("topbar_player_combo")
                .width(156.0)
                .selected_text(theme::ui_text(current_player_label, 12.0, ACCENT_GOLD))
                .show_ui(ui, |ui| {
                    for p in &m.players {
                        let is_sel = uctx.selected_player_steam_id == Some(p.steam_id.as_str());
                        let label = format!("{}  [{}]", p.name, p.start_team.label_tr());
                        if ui.selectable_label(is_sel, label).clicked() {
                            actions.push(UiAction::SelectPlayer(p.steam_id.clone()));
                        }
                    }
                });
        } else {
            let badge_resp = ui.add(
                egui::Button::new(theme::ui_text(
                    format!("Oyuncu: {current_player_label}"),
                    11.5,
                    TEXT_SECONDARY,
                ))
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(4)),
            );
            if badge_resp.clicked() {
                state.active_tab = NavTab::Settings;
            }
        }

        // Right-aligned Telemetry & Utility Cluster
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Tray Hide
            if theme::subtle_button(ui, "Tepsiye Küçült").clicked() {
                actions.push(UiAction::HideToTray);
            }

            // Mini HUD toggle
            if theme::subtle_button(ui, "Mini HUD").clicked() {
                state.mini_hud_mode = true;
                actions.push(UiAction::ToggleMiniHud);
            }

            // + Demo Aç
            if theme::accent_button(ui, "+ Demo Aç").clicked() {
                actions.push(UiAction::OpenDemoDialog);
            }

            // Notification Bell Icon (Custom Painter)
            let unread = uctx.notifications.iter().filter(|n| !n.read).count();
            let (bell_rect, bell_resp) = ui.allocate_exact_size(vec2(28.0, 24.0), Sense::click());
            let bell_bg = if state.show_notifications_drawer || bell_resp.hovered() {
                BG_HOVER
            } else {
                BG_WELL
            };
            ui.painter().rect_filled(bell_rect, CornerRadius::same(4), bell_bg);
            ui.painter().rect_stroke(
                bell_rect,
                CornerRadius::same(4),
                Stroke::new(1.0, BORDER),
                StrokeKind::Inside,
            );
            paint_bell_icon(
                ui.painter(),
                bell_rect.center(),
                if unread > 0 { ACCENT_GOLD } else { TEXT_SECONDARY },
            );
            if unread > 0 {
                ui.painter().circle_filled(
                    pos2(bell_rect.right() - 5.0, bell_rect.top() + 5.0),
                    3.0,
                    DANGER,
                );
            }
            if bell_resp.on_hover_text("Bildirimler").clicked() {
                state.show_notifications_drawer = !state.show_notifications_drawer;
            }

            // RAM Telemetry Pill
            Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(theme::mono_text(
                        format!("{:.0} MB", uctx.ram_mb),
                        11.0,
                        TEXT_SECONDARY,
                    ));
                });

            // Live CS2 GSI Status Pill
            let (gsi_dot_col, gsi_label) = if uctx.live_gsi.connected {
                match uctx.live_gsi.performance_state {
                    GamePerformanceState::Active | GamePerformanceState::Spectating => {
                        (GOOD, "GSI: Aktif")
                    }
                    _ => (ACCENT_GOLD, "GSI: Bağlı"),
                }
            } else {
                (TEXT_DIM, "GSI: Beklemede")
            };
            let gsi_frame = Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 3.2, gsi_dot_col);
                        ui.label(theme::ui_text(gsi_label, 11.0, TEXT_PRIMARY));
                    });
                });
            if gsi_frame
                .response
                .interact(Sense::click())
                .on_hover_text(uctx.gsi_status_text)
                .clicked()
            {
                state.active_tab = NavTab::Live;
            }
        });
    });
}

fn render_status_strips(ui: &mut Ui, uctx: &UiContext<'_>, actions: &mut Vec<UiAction>) {
    if let Some((stage_label, progress)) = uctx.parse_status {
        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.5, ACCENT_GOLD);
                    ui.label(theme::ui_text(stage_label, 12.0, TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let pct = (progress.clamp(0.0, 1.0) * 100.0).round();
                        ui.label(theme::mono_text(format!("{pct:.0}%"), 11.5, ACCENT_GOLD));
                    });
                });
                ui.add_space(4.0);
                let w = ui.available_width();
                let frac = if progress < 0.0 { 0.35 } else { progress };
                theme::paint_progress_bar(ui, w, 4.0, frac, ACCENT_GOLD, BG_WELL);
            });
        ui.add_space(8.0);
    }

    if let Some(toast) = uctx.status_toast {
        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0, theme::with_alpha(ACCENT_GOLD, 110)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.0, ACCENT_GOLD);
                    ui.label(theme::ui_text(toast, 12.0, TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(theme::mono_text("×", 13.0, TEXT_SECONDARY))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ClearToast);
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }
}

fn render_notifications_popover(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    let screen = ui.ctx().content_rect();
    let anchor = pos2((screen.right() - 350.0).max(20.0), screen.top() + 44.0);
    Area::new(Id::unique("tracer_notif_popover"))
        .order(Order::Foreground)
        .fixed_pos(anchor)
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0, BORDER_STRONG))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(326.0);
                    ui.horizontal(|ui| {
                        ui.label(theme::ui_text("Bildirimler", 13.0, TEXT_PRIMARY).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::subtle_button(ui, "Kapat").clicked() {
                                state.show_notifications_drawer = false;
                            }
                            if !uctx.notifications.is_empty()
                                && theme::subtle_button(ui, "Okundu İşaretle").clicked()
                            {
                                actions.push(UiAction::MarkNotificationsRead);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    theme::hairline_h(ui);
                    ui.add_space(6.0);
                    if uctx.notifications.is_empty() {
                        ui.label(theme::ui_text("Yeni bildirim yok.", 12.0, TEXT_DIM));
                    } else {
                        ScrollArea::vertical()
                            .id_salt("notif_list_scroll")
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for n in uctx.notifications.iter().take(20) {
                                    Frame::new()
                                        .fill(BG_WELL)
                                        .stroke(Stroke::new(1.0, BORDER))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let col = if n.read { TEXT_DIM } else { ACCENT_GOLD };
                                                ui.label(theme::mono_text(&n.category, 10.5, col).strong());
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(theme::mono_text(
                                                            theme::format_unix_tr(n.timestamp),
                                                            10.0,
                                                            TEXT_DIM,
                                                        ));
                                                    },
                                                );
                                            });
                                            ui.label(theme::ui_text(&n.message, 11.5, TEXT_PRIMARY));
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                    }
                });
        });
}

fn paint_bell_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.3, color);
    painter.line_segment(
        [pos2(center.x - 4.5, center.y + 3.0), pos2(center.x + 4.5, center.y + 3.0)],
        s,
    );
    painter.line_segment(
        [pos2(center.x - 3.5, center.y + 3.0), pos2(center.x - 2.8, center.y - 2.2)],
        s,
    );
    painter.line_segment(
        [pos2(center.x + 3.5, center.y + 3.0), pos2(center.x + 2.8, center.y - 2.2)],
        s,
    );
    painter.line_segment(
        [pos2(center.x - 2.8, center.y - 2.2), pos2(center.x + 2.8, center.y - 2.2)],
        s,
    );
    painter.circle_filled(pos2(center.x, center.y - 4.2), 1.1, color);
    painter.circle_filled(pos2(center.x, center.y + 4.5), 1.2, color);
}
