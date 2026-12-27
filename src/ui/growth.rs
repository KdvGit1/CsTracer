use crate::model::ProgressSnapshot;
use crate::theme::{
    self, ACCENT_GOLD, BG_WELL, BORDER, DANGER, GOOD, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
    WARN,
};
use crate::ui::{GrowthMetric, UiAction, UiContext, UiState};
use eframe::egui::{
    Align, Align2, ComboBox, CornerRadius, FontId, Grid, Layout, Pos2, Rect, ScrollArea, Sense,
    Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{BTreeMap, BTreeSet};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // 1. Top Filter & Export Bar
    let mut map_set: BTreeSet<String> = BTreeSet::new();
    for s in uctx.snapshots {
        map_set.insert(s.map_name.clone());
    }

    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            for m in GrowthMetric::ALL {
                if theme::tab_chip(ui, m.label_tr(), state.growth.selected_metric == m).clicked() {
                    state.growth.selected_metric = m;
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "Markdown Rapor").clicked() {
                    actions.push(UiAction::ExportMarkdown);
                }
                if theme::accent_button(ui, "CSV Dışa Aktar").clicked() {
                    actions.push(UiAction::ExportCsv);
                }

                let map_lbl = if state.growth.map_filter == "Tümü" {
                    "Tüm Haritalar".to_owned()
                } else {
                    crate::ui::display_map_name(&state.growth.map_filter)
                };
                ComboBox::from_id_salt("growth_map_filter")
                    .width(135.0)
                    .selected_text(map_lbl)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.growth.map_filter == "Tümü", "Tüm Haritalar")
                            .clicked()
                        {
                            state.growth.map_filter = "Tümü".to_owned();
                        }
                        for raw in &map_set {
                            if ui
                                .selectable_label(
                                    state.growth.map_filter == *raw,
                                    crate::ui::display_map_name(raw),
                                )
                                .clicked()
                            {
                                state.growth.map_filter = raw.clone();
                            }
                        }
                    });
            });
        });
    });

    ui.add_space(10.0);

    // 2. Interactive Multi-Match Line & Area Chart
    let mut series: Vec<&ProgressSnapshot> = uctx
        .snapshots
        .iter()
        .filter(|s| state.growth.map_filter == "Tümü" || s.map_name == state.growth.map_filter)
        .collect();
    series.sort_by_key(|s| s.match_timestamp);

    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let metric = state.growth.selected_metric;
        let (target_val, unit) = metric_target_and_unit(metric);
        theme::section_header(
            ui,
            &format!("Gelişim Eğrisi — {}", metric.label_tr()),
            Some(&format!(
                "{} maç noktası  |  Hedef eşik: {:.1}{}",
                series.len(),
                target_val,
                unit
            )),
        );
        ui.add_space(8.0);

        if series.is_empty() {
            ui.label(theme::ui_text(
                "Zaman serisi grafiği için en az 1 analiz edilmiş maç ve sabitlenmiş oyuncu gereklidir.",
                12.5,
                TEXT_DIM,
            ));
        } else {
            render_line_chart(ui, &series, metric, target_val, unit);
        }
    });

    ui.add_space(10.0);

    // 3. Per-Map Performance Matrix + Resolved Milestones & Baseline Summary
    let total_w = ui.available_width();
    if total_w >= 860.0 {
        theme::split_2(
            ui,
            0.54,
            12.0,
            |ui| {
                render_map_performance_matrix(ui, uctx);
            },
            |ui| {
                render_milestones_and_baseline(ui, uctx);
            },
        );
    } else {
        render_map_performance_matrix(ui, uctx);
        ui.add_space(10.0);
        render_milestones_and_baseline(ui, uctx);
    }
}

fn metric_value(s: &ProgressSnapshot, metric: GrowthMetric) -> f32 {
    match metric {
        GrowthMetric::Rating21 => s.rating_2_1,
        GrowthMetric::Kast => s.kast_pct,
        GrowthMetric::Adr => s.adr,
        GrowthMetric::CounterStrafe => s.counter_strafe_pct,
        GrowthMetric::TtdMs => s.median_ttd_ms,
        GrowthMetric::HsPct => s.hs_pct,
        GrowthMetric::TradePct => s.trade_kill_pct,
        GrowthMetric::UtilDmg => s.util_dmg_per_round,
    }
}

fn metric_target_and_unit(metric: GrowthMetric) -> (f32, &'static str) {
    match metric {
        GrowthMetric::Rating21 => (1.10, ""),
        GrowthMetric::Kast => (74.0, "%"),
        GrowthMetric::Adr => (82.0, ""),
        GrowthMetric::CounterStrafe => (86.0, "%"),
        GrowthMetric::TtdMs => (240.0, " ms"),
        GrowthMetric::HsPct => (50.0, "%"),
        GrowthMetric::TradePct => (25.0, "%"),
        GrowthMetric::UtilDmg => (22.0, ""),
    }
}

fn render_line_chart(
    ui: &mut Ui,
    series: &[&ProgressSnapshot],
    metric: GrowthMetric,
    target_val: f32,
    unit: &str,
) {
    let w = ui.available_width().max(260.0);
    let h = 230.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);

    p.rect_filled(rect, CornerRadius::same(4), BG_WELL);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );

    let pad_l = 52.0;
    let pad_r = 20.0;
    let pad_t = 18.0;
    let pad_b = 26.0;
    let plot = Rect::from_min_max(
        pos2(rect.left() + pad_l, rect.top() + pad_t),
        pos2(rect.right() - pad_r, rect.bottom() - pad_b),
    );

    let values: Vec<f32> = series.iter().map(|s| metric_value(s, metric)).collect();
    let mut min_v = values
        .iter()
        .copied()
        .chain(std::iter::once(target_val))
        .fold(f32::MAX, f32::min);
    let mut max_v = values
        .iter()
        .copied()
        .chain(std::iter::once(target_val))
        .fold(f32::MIN, f32::max);

    if (max_v - min_v).abs() < 0.1 {
        min_v = (min_v - 1.0).max(0.0);
        max_v += 1.0;
    } else {
        let span = max_v - min_v;
        min_v = (min_v - span * 0.15).max(0.0);
        max_v += span * 0.15;
    }

    let y_for = |val: f32| -> f32 {
        let frac = ((val - min_v) / (max_v - min_v).max(0.001)).clamp(0.0, 1.0);
        plot.bottom() - frac * plot.height()
    };

    // Horizontal reference lines
    for step in 0..=4 {
        let frac = step as f32 / 4.0;
        let val = min_v + (max_v - min_v) * frac;
        let y = plot.bottom() - frac * plot.height();
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, BORDER));
        let lbl = match metric {
            GrowthMetric::Rating21 => format!("{val:.2}"),
            GrowthMetric::TtdMs => format!("{val:.0}"),
            _ => format!("{val:.1}"),
        };
        p.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            lbl,
            FontId::monospace(9.5),
            TEXT_DIM,
        );
    }

    // Target Benchmark Dashed Line
    let target_y = y_for(target_val);
    let mut x = plot.left();
    while x < plot.right() {
        let x2 = (x + 6.0).min(plot.right());
        p.line_segment(
            [pos2(x, target_y), pos2(x2, target_y)],
            Stroke::new(1.2, theme::with_alpha(GOOD, 175)),
        );
        x += 10.0;
    }
    p.text(
        pos2(plot.right() - 2.0, target_y - 3.0),
        Align2::RIGHT_BOTTOM,
        format!("Hedef {target_val:.1}{unit}"),
        FontId::monospace(9.5),
        GOOD,
    );

    // Points & Area Fill
    let n = series.len();
    let pts: Vec<Pos2> = series
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let x = if n <= 1 {
                plot.center().x
            } else {
                plot.left() + (i as f32 / (n - 1) as f32) * plot.width()
            };
            pos2(x, y_for(metric_value(s, metric)))
        })
        .collect();

    if pts.len() >= 2 {
        let area_col = theme::with_alpha(ACCENT_GOLD, 26);
        for i in 0..(pts.len() - 1) {
            let a = pts[i];
            let b = pts[i + 1];
            let quad = vec![
                a,
                b,
                pos2(b.x, plot.bottom()),
                pos2(a.x, plot.bottom()),
            ];
            p.add(Shape::convex_polygon(quad, area_col, Stroke::NONE));
        }
        p.line(pts.clone(), Stroke::new(2.0, ACCENT_GOLD));
    }

    // Match Nodes
    for (i, pt) in pts.iter().enumerate() {
        let col = match series[i].won {
            Some(true) => GOOD,
            Some(false) => DANGER,
            None => TEXT_SECONDARY,
        };
        p.circle_filled(*pt, 4.0, col);
        p.circle_stroke(*pt, 4.0, Stroke::new(1.0, theme::BG_CANVAS));

        if n <= 16 || i == 0 || i == n - 1 || i % ((n / 8).max(1)) == 0 {
            p.text(
                pos2(pt.x, rect.bottom() - 11.0),
                Align2::CENTER_CENTER,
                format!("#{}", i + 1),
                FontId::monospace(9.0),
                TEXT_DIM,
            );
        }
    }

    // Interactive Hover Crosshair
    if let Some(hp) = resp.hover_pos() {
        if plot.expand(12.0).contains(hp) {
            let mut best_idx = 0;
            let mut best_dist = f32::MAX;
            for (i, pt) in pts.iter().enumerate() {
                let d = (pt.x - hp.x).abs();
                if d < best_dist {
                    best_dist = d;
                    best_idx = i;
                }
            }
            let snap_pt = pts[best_idx];
            let snap = series[best_idx];
            let val = metric_value(snap, metric);

            p.line_segment(
                [pos2(snap_pt.x, plot.top()), pos2(snap_pt.x, plot.bottom())],
                Stroke::new(1.0, theme::with_alpha(TEXT_SECONDARY, 140)),
            );
            p.circle_stroke(snap_pt, 7.0, Stroke::new(1.5, ACCENT_GOLD));

            let wl_txt = match snap.won {
                Some(true) => "Galibiyet",
                Some(false) => "Mağlubiyet",
                None => "Berabere",
            };
            resp.on_hover_text(format!(
                "{} — {} ({wl_txt})\n{}: {:.2}{unit}\nRating: {:.2}  |  KAST: {:.1}%  |  ADR: {:.1}\nCounter-Strafe: {:.1}%  |  TTD: {:.0} ms\nRol: {}",
                crate::ui::display_map_name(&snap.map_name),
                theme::format_unix_tr(snap.match_timestamp),
                metric.label_tr(),
                val,
                snap.rating_2_1,
                snap.kast_pct,
                snap.adr,
                snap.counter_strafe_pct,
                snap.median_ttd_ms,
                snap.role.label_tr()
            ));
        }
    }
}


fn render_map_performance_matrix(ui: &mut Ui, uctx: &UiContext<'_>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Harita Bazlı Performans Matrisi",
            Some("Kazanma oranı ve veto adayları"),
        );
        ui.add_space(8.0);

        struct Agg {
            cnt: usize,
            wins: usize,
            rating: f32,
            adr: f32,
            kast: f32,
        }
        let mut by_map: BTreeMap<String, Agg> = BTreeMap::new();
        for s in uctx.snapshots {
            let e = by_map.entry(s.map_name.clone()).or_insert(Agg {
                cnt: 0,
                wins: 0,
                rating: 0.0,
                adr: 0.0,
                kast: 0.0,
            });
            e.cnt += 1;
            if s.won == Some(true) {
                e.wins += 1;
            }
            e.rating += s.rating_2_1;
            e.adr += s.adr;
            e.kast += s.kast_pct;
        }

        if by_map.is_empty() {
            ui.label(theme::ui_text("Harita bazlı gelişim verisi henüz yok.", 12.0, TEXT_DIM));
            return;
        }

        let mut rows: Vec<(String, usize, f32, f32, f32, f32)> = by_map
            .into_iter()
            .map(|(m, a)| {
                let c = a.cnt.max(1) as f32;
                (
                    m,
                    a.cnt,
                    a.wins as f32 * 100.0 / c,
                    a.rating / c,
                    a.adr / c,
                    a.kast / c,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));

        ScrollArea::horizontal()
            .id_salt("growth_map_matrix_hscroll")
            .show(ui, |ui| {
                Grid::new("growth_map_matrix_grid")
                    .num_columns(7)
                    .striped(true)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in ["Harita", "Maç", "Gal%", "Rating", "ADR", "KAST%", "Öneri"] {
                            ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                        }
                        ui.end_row();

                        for (map, cnt, win_pct, avg_r, avg_adr, avg_kast) in rows {
                            ui.label(theme::ui_text(
                                crate::ui::display_map_name(&map),
                                12.0,
                                TEXT_PRIMARY,
                            ));
                            ui.label(theme::mono_text(format!("{cnt}"), 11.5, TEXT_SECONDARY));
                            ui.label(theme::mono_text(
                                format!("{win_pct:.0}%"),
                                11.5,
                                if win_pct >= 55.0 { GOOD } else if win_pct < 40.0 { DANGER } else { TEXT_PRIMARY },
                            ));
                            ui.label(theme::mono_text(
                                format!("{avg_r:.2}"),
                                12.0,
                                theme::rating_color(avg_r),
                            ));
                            ui.label(theme::mono_text(format!("{avg_adr:.1}"), 11.5, TEXT_SECONDARY));
                            ui.label(theme::mono_text(format!("{avg_kast:.1}%"), 11.5, TEXT_SECONDARY));

                            let (tag, col) = if avg_r >= 1.12 && win_pct >= 52.0 {
                                ("Güçlü", GOOD)
                            } else if avg_r < 0.92 || (cnt >= 2 && win_pct < 38.0) {
                                ("Veto Adayı", DANGER)
                            } else {
                                ("Dengeli", WARN)
                            };
                            theme::badge(ui, tag, col, theme::with_alpha(col, 24));
                            ui.end_row();
                        }
                    });
            });
    });
}

fn render_milestones_and_baseline(ui: &mut Ui, uctx: &UiContext<'_>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Çözülen Koçluk Kilometre Taşları", None);
        ui.add_space(6.0);

        if let Some(report) = uctx.coach_report {
            if report.resolved_milestones.is_empty() {
                ui.label(theme::ui_text(
                    "Henüz kapanmış kural kilometre taşı yok; aktif hedefler Genel Bakış'ta izleniyor.",
                    12.0,
                    TEXT_SECONDARY,
                ));
            } else {
                for m in &report.resolved_milestones {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            theme::badge(ui, "ÇÖZÜLDÜ", GOOD, theme::with_alpha(GOOD, 24));
                        });
                        ui.add(eframe::egui::Label::new(theme::ui_text(m, 11.5, TEXT_PRIMARY)).wrap());
                    });
                    ui.add_space(5.0);
                }
            }
        } else {
            ui.label(theme::ui_text("Koç raporu bekleniyor.", 12.0, TEXT_DIM));
        }

        ui.add_space(10.0);
        theme::hairline_h(ui);
        ui.add_space(8.0);
        theme::section_header(ui, "Kariyer Baz Özeti", None);
        ui.add_space(6.0);

        if let Some(b) = uctx.baseline {
            Grid::new("growth_baseline_summary")
                .num_columns(3)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    ui.label(theme::ui_text("Metrik", 11.0, TEXT_DIM));
                    ui.label(theme::ui_text("Son 5", 11.0, TEXT_DIM));
                    ui.label(theme::ui_text("Kariyer", 11.0, TEXT_DIM));
                    ui.end_row();

                    for (lbl, l5, car) in [
                        ("Rating 2.1", format!("{:.2}", b.last5_rating), format!("{:.2}", b.career_rating)),
                        ("KAST %", format!("{:.1}%", b.last5_kast), format!("{:.1}%", b.career_kast)),
                        ("ADR", format!("{:.1}", b.last5_adr), format!("{:.1}", b.career_adr)),
                        ("Counter-Strafe", format!("{:.1}%", b.last5_counter_strafe), format!("{:.1}%", b.career_counter_strafe)),
                        ("TTD", format!("{:.0} ms", b.last5_ttd_ms), format!("{:.0} ms", b.career_ttd_ms)),
                        ("Kafa Sapması", "—".to_owned(), format!("{:.2}°", b.career_head_error)),
                        ("İzole Ölüm", "—".to_owned(), format!("{:.1}%", b.career_untraded_solo)),
                        ("Util / Tur", "—".to_owned(), format!("{:.1}", b.career_util_dmg)),
                    ] {
                        ui.label(theme::ui_text(lbl, 11.5, TEXT_SECONDARY));
                        ui.label(theme::mono_text(l5, 11.5, ACCENT_GOLD));
                        ui.label(theme::mono_text(car, 11.5, TEXT_PRIMARY));
                        ui.end_row();
                    }
                });
        } else {
            ui.label(theme::ui_text("Kariyer baz verisi henüz oluşturulmadı.", 12.0, TEXT_DIM));
        }
    });
}
