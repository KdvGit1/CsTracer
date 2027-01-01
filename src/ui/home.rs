use crate::model::{
    CoachFinding, JumpTarget, LongitudinalBaseline, MatchListEntry, SkillTier,
};
use crate::theme::{
    self, ACCENT_GOLD, BG_HOVER, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD,
    TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY, WARN,
};
use crate::ui::{NavTab, UiAction, UiContext, UiState};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Grid, Layout, Margin, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    // Empty welcome onboarding when no matches analyzed yet
    if uctx.matches.is_empty() && uctx.coach_report.is_none() {
        render_empty_home(ui, state, uctx, actions);
        return;
    }

    // Header row with SkillTier + career count
    ui.horizontal(|ui| {
        theme::section_header(ui, "Oyuncu Telemetri Özeti", Some("Son 5 Maç vs Önceki 5 Maç"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tier = uctx
                .coach_report
                .map(|r| r.inferred_tier)
                .unwrap_or(SkillTier::Developing);
            theme::badge(
                ui,
                tier.label_tr(),
                ACCENT_GOLD,
                theme::with_alpha(ACCENT_GOLD, 24),
            );
            let total_matches = uctx
                .baseline
                .map(|b| b.career_matches)
                .unwrap_or(uctx.matches.len());
            theme::mono_badge(
                ui,
                &format!("{total_matches} maç"),
                TEXT_SECONDARY,
                BG_WELL,
            );
        });
    });

    ui.add_space(8.0);
    render_hero_strip(ui, uctx);
    ui.add_space(12.0);

    // Two-column main workspace: ~62% Adaptive Coach Feed, ~38% Recent 5 + Map Pool
    let total_w = ui.available_width();
    if total_w >= 860.0 {
        theme::split_2_seq(ui, 0.60, 12.0, |left_ui, right_ui| {
            render_coach_feed(left_ui, state, uctx, actions);
            render_recent_matches_card(right_ui, state, uctx, actions);
            right_ui.add_space(10.0);
            render_map_pool_matrix(right_ui, uctx);
        });
    } else {
        render_coach_feed(ui, state, uctx, actions);
        ui.add_space(10.0);
        render_recent_matches_card(ui, state, uctx, actions);
        ui.add_space(10.0);
        render_map_pool_matrix(ui, uctx);
    }
}

fn render_empty_home(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::ui_text("TRACER v2.0 — Saf Rust CS2 Analitik ve Koçluk", 16.0, TEXT_PRIMARY).strong());
        ui.add_space(4.0);
        ui.label(theme::ui_text(
            "Henüz analiz edilmiş maç bulunmuyor. Bir CS2 .dem dosyasını pencereye sürükleyin veya yerel demo klasörlerini tarayın.",
            13.0,
            TEXT_SECONDARY,
        ));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if theme::accent_button(ui, "+ .dem Dosyası Seç").clicked() {
                actions.push(UiAction::OpenDemoDialog);
            }
            if theme::subtle_button(ui, "Yerel Demoları Tara").clicked() {
                actions.push(UiAction::ScanLocalDemos);
            }
            if theme::subtle_button(ui, "GSI & Ayarları Yapılandır").clicked() {
                state.active_tab = NavTab::Settings;
            }
        });
    });

    if !uctx.discovered_demos.is_empty() {
        ui.add_space(12.0);
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::section_header(
                ui,
                "Bulunan Yerel Demolar",
                Some("Tek tıkla analiz başlatabilirsiniz"),
            );
            ui.add_space(8.0);
            for d in uctx.discovered_demos.iter().take(6) {
                ui.horizontal(|ui| {
                    ui.label(theme::mono_text(&d.file_name, 12.0, TEXT_PRIMARY));
                    if let Some(map) = &d.map_hint {
                        theme::badge(ui, map, CT_BLUE, theme::with_alpha(CT_BLUE, 24));
                    }
                    ui.label(theme::mono_text(
                        theme::format_bytes(d.size_bytes),
                        11.0,
                        TEXT_DIM,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::accent_button(ui, "Analiz Et").clicked() {
                            actions.push(UiAction::AnalyzeDemoFile(PathBuf::from(&d.path)));
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
    }
}

fn render_hero_strip(ui: &mut Ui, uctx: &UiContext<'_>) {
    let base: LongitudinalBaseline = uctx.baseline.cloned().unwrap_or_default();
    let latest = uctx.snapshots.last();

    let (rating, r_prev) = if base.last5_rating > 0.0 {
        (base.last5_rating, base.prev5_rating)
    } else {
        (latest.map(|s| s.rating_2_1).unwrap_or(0.0), 0.0)
    };
    let (kast, k_prev) = if base.last5_kast > 0.0 {
        (base.last5_kast, base.prev5_kast)
    } else {
        (latest.map(|s| s.kast_pct).unwrap_or(0.0), 0.0)
    };
    let (adr, a_prev) = if base.last5_adr > 0.0 {
        (base.last5_adr, base.prev5_adr)
    } else {
        (latest.map(|s| s.adr).unwrap_or(0.0), 0.0)
    };
    let (cs_pct, cs_prev) = if base.last5_counter_strafe > 0.0 {
        (base.last5_counter_strafe, base.prev5_counter_strafe)
    } else {
        (latest.map(|s| s.counter_strafe_pct).unwrap_or(0.0), 0.0)
    };
    let (ttd, t_prev) = if base.last5_ttd_ms > 0.0 {
        (base.last5_ttd_ms, base.prev5_ttd_ms)
    } else {
        (latest.map(|s| s.median_ttd_ms).unwrap_or(0.0), 0.0)
    };
    let (hs, h_prev) = if base.last5_hs_pct > 0.0 {
        (base.last5_hs_pct, base.prev5_hs_pct)
    } else {
        (latest.map(|s| s.hs_pct).unwrap_or(0.0), 0.0)
    };

    let gap = 8.0;

    let delta_fmt = |cur: f32, prev: f32, unit: &str, lower_better: bool, decimals: usize| -> (Option<String>, Color32) {
        if prev <= 0.001 || cur <= 0.001 {
            return (None, TEXT_DIM);
        }
        let d = cur - prev;
        if d.abs() < 0.05 {
            return (Some(format!("= 0{unit}")), TEXT_DIM);
        }
        let arrow = if d > 0.0 { "▲" } else { "▼" };
        let good = if lower_better { d < 0.0 } else { d > 0.0 };
        let col = if good { GOOD } else { DANGER };
        let text = match decimals {
            2 => format!("{arrow} {:+.2}{unit}", d),
            1 => format!("{arrow} {:+.1}{unit}", d),
            _ => format!("{arrow} {:+.0}{unit}", d),
        };
        (Some(text), col)
    };

    let slots = [0u8, 1, 2, 3, 4, 5];
    theme::equal_row(ui, &slots, gap, |ui, idx, _, col_w| match idx {
        0 => {
            let (d_r, c_r) = delta_fmt(rating, r_prev, "", false, 2);
            theme::kpi_tile(
                ui,
                col_w,
                "RATING 2.1",
                &format!("{rating:.2}"),
                theme::rating_color(rating),
                d_r.as_deref(),
                c_r,
                Some(&format!("Kariyer: {:.2}", base.career_rating)),
            );
        }
        1 => {
            let (d_k, c_k) = delta_fmt(kast, k_prev, "%", false, 1);
            theme::kpi_tile(
                ui,
                col_w,
                "KAST %",
                &format!("{kast:.1}%"),
                if kast >= 72.0 { GOOD } else if kast >= 64.0 { TEXT_PRIMARY } else { WARN },
                d_k.as_deref(),
                c_k,
                Some(&format!("Kariyer: {:.1}%", base.career_kast)),
            );
        }
        2 => {
            let (d_a, c_a) = delta_fmt(adr, a_prev, "", false, 1);
            theme::kpi_tile(
                ui,
                col_w,
                "ADR",
                &format!("{adr:.1}"),
                if adr >= 82.0 { GOOD } else if adr >= 68.0 { TEXT_PRIMARY } else { WARN },
                d_a.as_deref(),
                c_a,
                Some(&format!("Kariyer: {:.1}", base.career_adr)),
            );
        }
        3 => {
            let (d_cs, c_cs) = delta_fmt(cs_pct, cs_prev, "%", false, 1);
            theme::kpi_tile(
                ui,
                col_w,
                "COUNTER-STRAFE",
                &format!("{cs_pct:.1}%"),
                if cs_pct >= 84.0 { GOOD } else if cs_pct >= 72.0 { WARN } else { DANGER },
                d_cs.as_deref(),
                c_cs,
                Some(&format!("Kariyer: {:.1}%", base.career_counter_strafe)),
            );
        }
        4 => {
            let (d_t, c_t) = delta_fmt(ttd, t_prev, "ms", true, 0);
            theme::kpi_tile(
                ui,
                col_w,
                "MEDYAN TTD",
                &format!("{ttd:.0} ms"),
                if ttd > 0.0 && ttd <= 240.0 {
                    GOOD
                } else if ttd <= 330.0 {
                    TEXT_PRIMARY
                } else {
                    WARN
                },
                d_t.as_deref(),
                c_t,
                Some(&format!("Kariyer: {:.0} ms", base.career_ttd_ms)),
            );
        }
        _ => {
            let (d_h, c_h) = delta_fmt(hs, h_prev, "%", false, 1);
            theme::kpi_tile(
                ui,
                col_w,
                "HS %",
                &format!("{hs:.1}%"),
                TEXT_PRIMARY,
                d_h.as_deref(),
                c_h,
                Some("Kafa vuruş oranı"),
            );
        }
    });
}

fn render_coach_feed(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Adaptif Kişisel Koç Akışı",
            Some("Boylamsal kural motoru bulguları"),
        );
        ui.add_space(8.0);

        let Some(report) = uctx.coach_report else {
            ui.label(theme::ui_text(
                "Koç raporu oluşturmak için analiz edilmiş bir maç seçin veya kendi SteamID'nizi sabitleyin.",
                12.5,
                TEXT_SECONDARY,
            ));
            return;
        };

        // Overall verdict banner
        Frame::new()
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::badge(
                        ui,
                        &crate::ui::display_map_name(&report.map_name),
                        CT_BLUE,
                        theme::with_alpha(CT_BLUE, 24),
                    );
                    theme::mono_badge(
                        ui,
                        &format!("{} kural geçmişi", report.rule_history_count),
                        TEXT_SECONDARY,
                        BG_PANEL,
                    );
                });
                ui.add_space(4.0);
                ui.label(theme::ui_text(&report.overall_verdict, 12.5, TEXT_PRIMARY));
            });

        ui.add_space(8.0);

        if report.findings.is_empty() {
            ui.label(theme::ui_text(
                "Bu maçta kritik bir mekanik veya taktik ihlal tespit edilmedi.",
                12.5,
                GOOD,
            ));
        } else {
            for finding in report.findings.iter().take(6) {
                if let Some(jump) = render_coach_finding_card(ui, finding) {
                    state.apply_jump(
                        &jump,
                        Some(&report.match_id),
                        uctx.selected_match,
                        actions,
                    );
                }
                ui.add_space(8.0);
            }
        }

        if !report.strengths.is_empty() || !report.resolved_milestones.is_empty() {
            theme::hairline_h(ui);
            ui.add_space(8.0);
            if !report.strengths.is_empty() {
                ui.label(theme::ui_text("Öne Çıkan Güçlü Yönler", 11.5, GOOD).strong());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for s in &report.strengths {
                        theme::badge(ui, s, GOOD, theme::with_alpha(GOOD, 22));
                    }
                });
                ui.add_space(6.0);
            }
            if !report.resolved_milestones.is_empty() {
                ui.label(theme::ui_text("Çözülen Kilometre Taşları", 11.5, ACCENT_GOLD).strong());
                ui.add_space(4.0);
                for m in &report.resolved_milestones {
                    ui.label(theme::ui_text(format!("+ {m}"), 11.5, TEXT_SECONDARY));
                }
            }
        }
    });
}

/// Shared CoachFinding card renderer used on both Genel Bakış and Maç Analizi -> Özet & Koç.
/// Returns `Some(JumpTarget)` when the user clicks "İncele →".
pub fn render_coach_finding_card(ui: &mut Ui, finding: &CoachFinding) -> Option<JumpTarget> {
    let mut clicked_jump: Option<JumpTarget> = None;
    let sev_col = theme::severity_color(finding.severity);
    let (state_fg, state_bg) = theme::rule_state_colors(finding.state);

    let frame_resp = Frame::new()
        .fill(BG_WELL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Top badge & title row
            ui.horizontal_wrapped(|ui| {
                theme::badge(ui, finding.state.label_tr(), state_fg, state_bg);
                theme::badge(
                    ui,
                    finding.domain.label_tr(),
                    TEXT_SECONDARY,
                    BG_PANEL,
                );
                theme::badge(
                    ui,
                    finding.severity.label_tr(),
                    sev_col,
                    theme::with_alpha(sev_col, 24),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::accent_button(ui, "İncele →").clicked() {
                        clicked_jump = Some(finding.jump_target.clone());
                    }
                });
            });

            ui.add_space(5.0);
            ui.label(theme::ui_text(&finding.title, 13.5, TEXT_PRIMARY).strong());
            ui.add_space(3.0);
            ui.label(theme::ui_text(&finding.diagnosis, 12.0, TEXT_SECONDARY));
            ui.add_space(6.0);

            // Micro telemetry bar (Current vs Baseline vs Target)
            let bar_w = (ui.available_width() - 8.0).max(120.0);
            theme::paint_coach_micro_bar(
                ui,
                bar_w,
                finding.metric_current,
                finding.metric_baseline,
                finding.metric_target,
                &finding.metric_unit,
                sev_col,
            );
            ui.add_space(5.0);

            // Evidence chips (rounds & zone)
            if !finding.evidence_rounds.is_empty() || finding.evidence_zone.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::ui_text("Kanıt:", 11.0, TEXT_DIM));
                    if let Some(zone) = &finding.evidence_zone {
                        theme::badge(ui, zone, ACCENT_GOLD, theme::with_alpha(ACCENT_GOLD, 20));
                    }
                    for r in finding.evidence_rounds.iter().take(8) {
                        theme::mono_badge(ui, &format!("R{r}"), TEXT_PRIMARY, BG_PANEL);
                    }
                });
                ui.add_space(5.0);
            }

            // Drill Action Box
            Frame::new()
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(theme::mono_text("DRİLL", 10.0, ACCENT_GOLD).strong());
                        ui.label(theme::ui_text(&finding.drill_title, 11.5, TEXT_PRIMARY).strong());
                    });
                    ui.label(theme::ui_text(&finding.drill_action, 11.5, TEXT_SECONDARY));
                });
        });

    // Left 3px severity stripe painted inside card border
    let r = frame_resp.response.rect;
    let stripe = Rect::from_min_size(pos2(r.left() + 1.0, r.top() + 4.0), vec2(2.5, r.height() - 8.0));
    ui.painter().rect_filled(stripe, CornerRadius::same(1), sev_col);

    clicked_jump
}

fn render_recent_matches_card(
    ui: &mut Ui,
    state: &mut UiState,
    uctx: &UiContext<'_>,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_header(ui, "Son 5 Maç", None);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "Tümünü Gör").clicked() {
                    state.active_tab = NavTab::Matches;
                }
            });
        });
        ui.add_space(8.0);

        if uctx.matches.is_empty() {
            ui.label(theme::ui_text("Kayıtlı maç yok.", 12.0, TEXT_DIM));
            return;
        }

        for entry in uctx.matches.iter().take(5) {
            if render_recent_match_row(ui, entry) {
                actions.push(UiAction::SelectMatch(entry.id.clone()));
                state.active_tab = NavTab::Analysis;
                state.analysis_sub_tab = crate::ui::AnalysisSubTab::Summary;
            }
            ui.add_space(4.0);
        }
    });
}

fn render_recent_match_row(ui: &mut Ui, entry: &MatchListEntry) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
    let bg = if resp.hovered() { BG_HOVER } else { BG_WELL };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, BORDER), StrokeKind::Inside);

    let (wl_col, wl_tag) = match entry.my_won {
        Some(true) => (GOOD, "G"),
        Some(false) => (DANGER, "M"),
        None => (TEXT_DIM, "B"),
    };
    let stripe = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 4.0), vec2(3.0, rect.height() - 8.0));
    p.rect_filled(stripe, CornerRadius::same(1), wl_col);

    let map_label = crate::ui::display_map_name(&entry.map_name);
    p.text(
        pos2(rect.left() + 12.0, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        &map_label,
        egui::FontId::proportional(12.5),
        TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.left() + 12.0, rect.center().y + 8.0),
        Align2::LEFT_CENTER,
        &theme::format_unix_tr(entry.match_timestamp),
        egui::FontId::monospace(10.0),
        TEXT_DIM,
    );

    let score_str = format!("{}:{}", entry.ct_score, entry.t_score);
    p.text(
        pos2(rect.center().x - 10.0, rect.center().y),
        Align2::CENTER_CENTER,
        &format!("[{wl_tag}] {score_str}"),
        egui::FontId::monospace(12.0),
        wl_col,
    );

    let kd_str = match (entry.my_kills, entry.my_deaths) {
        (Some(k), Some(d)) => format!("{k}/{d}"),
        _ => "—".to_owned(),
    };
    let adr_str = entry
        .my_adr
        .map(|a| format!("{a:.0} ADR"))
        .unwrap_or_else(|| "—".to_owned());
    let rating_val = entry.my_rating.unwrap_or(0.0);
    let rating_str = if rating_val > 0.0 {
        format!("{rating_val:.2}")
    } else {
        "—".to_owned()
    };

    p.text(
        pos2(rect.right() - 62.0, rect.center().y - 7.0),
        Align2::RIGHT_CENTER,
        &kd_str,
        egui::FontId::monospace(11.5),
        TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.right() - 62.0, rect.center().y + 8.0),
        Align2::RIGHT_CENTER,
        &adr_str,
        egui::FontId::monospace(10.0),
        TEXT_SECONDARY,
    );
    p.text(
        pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        &rating_str,
        egui::FontId::monospace(13.5),
        if rating_val > 0.0 {
            theme::rating_color(rating_val)
        } else {
            TEXT_DIM
        },
    );

    resp.clicked()
}

fn render_map_pool_matrix(ui: &mut Ui, uctx: &UiContext<'_>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Harita Havuzu Matrisi", Some("En güçlü ve en zayıf haritalar"));
        ui.add_space(8.0);

        struct MapAgg {
            matches: usize,
            wins: usize,
            rating_sum: f32,
            rating_cnt: usize,
        }
        let mut by_map: BTreeMap<String, MapAgg> = BTreeMap::new();
        for m in uctx.matches {
            let entry = by_map.entry(m.map_name.clone()).or_insert(MapAgg {
                matches: 0,
                wins: 0,
                rating_sum: 0.0,
                rating_cnt: 0,
            });
            entry.matches += 1;
            if m.my_won == Some(true) {
                entry.wins += 1;
            }
            if let Some(r) = m.my_rating {
                entry.rating_sum += r;
                entry.rating_cnt += 1;
            }
        }

        if by_map.is_empty() {
            ui.label(theme::ui_text("Harita verisi bekleniyor.", 12.0, TEXT_DIM));
            return;
        }

        let mut rows: Vec<(String, usize, f32, f32)> = by_map
            .into_iter()
            .map(|(map, agg)| {
                let win_pct = if agg.matches > 0 {
                    agg.wins as f32 * 100.0 / agg.matches as f32
                } else {
                    0.0
                };
                let avg_r = if agg.rating_cnt > 0 {
                    agg.rating_sum / agg.rating_cnt as f32
                } else {
                    1.0
                };
                (map, agg.matches, win_pct, avg_r)
            })
            .collect();
        rows.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));

        Grid::new("home_map_pool_grid")
            .num_columns(5)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(theme::ui_text("Harita", 11.0, TEXT_DIM));
                ui.label(theme::ui_text("Maç", 11.0, TEXT_DIM));
                ui.label(theme::ui_text("Gal%", 11.0, TEXT_DIM));
                ui.label(theme::ui_text("Rating", 11.0, TEXT_DIM));
                ui.label(theme::ui_text("Durum", 11.0, TEXT_DIM));
                ui.end_row();

                for (map, cnt, win_pct, avg_r) in rows.iter().take(7) {
                    ui.label(theme::ui_text(
                        crate::ui::display_map_name(map),
                        12.0,
                        TEXT_PRIMARY,
                    ));
                    ui.label(theme::mono_text(format!("{cnt}"), 11.5, TEXT_SECONDARY));
                    ui.label(theme::mono_text(
                        format!("{win_pct:.0}%"),
                        11.5,
                        if *win_pct >= 55.0 {
                            GOOD
                        } else if *win_pct <= 40.0 {
                            DANGER
                        } else {
                            TEXT_PRIMARY
                        },
                    ));
                    ui.label(theme::mono_text(
                        format!("{avg_r:.2}"),
                        12.0,
                        theme::rating_color(*avg_r),
                    ));
                    let (tag, col) = if *avg_r >= 1.10 && *win_pct >= 50.0 {
                        ("Güçlü", GOOD)
                    } else if *avg_r < 0.92 || (*cnt >= 2 && *win_pct < 38.0) {
                        ("Zayıf", DANGER)
                    } else {
                        ("Dengeli", WARN)
                    };
                    theme::badge(ui, tag, col, theme::with_alpha(col, 24));
                    ui.end_row();
                }
            });
    });
}
