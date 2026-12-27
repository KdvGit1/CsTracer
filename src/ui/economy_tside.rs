use crate::model::{
    JumpTarget, MatchRecord, PlayerMatchStats, RoundEconomyEntry, RuleStatus, SideSplit,
    TSideRuleScore, TeamSide,
};
use crate::theme::{
    self, ACCENT_GOLD, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use crate::ui::{UiAction, UiState};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Grid, Layout, Margin, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
    actions: &mut Vec<UiAction>,
) {
    let Some(p) = selected_player else {
        ui.label(theme::ui_text("Oyuncu seçilmedi.", 13.0, TEXT_DIM));
        return;
    };

    // 1. MR12 Economy Bar Chart & Summary Pills
    render_economy_chart_card(ui, state, m, p);
    ui.add_space(12.0);

    // 2. CT vs T Side-by-Side Comparison
    render_side_comparison(ui, &p.ct_side, &p.t_side);
    ui.add_space(12.0);

    // 3. 10-Rule T-Side Discipline Grid (2x5)
    render_tside_rules_grid(ui, state, m, &p.t_rules, actions);
}

fn render_economy_chart_card(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    p: &PlayerMatchStats,
) {
    let econ = &p.economy;
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            theme::section_header(
                ui,
                "MR12 Ekonomi & Satın Alma Disiplini",
                Some("Başlangıç parası vs harcama · Uyarı işaretleri (!F Solo Force, !R Reset, !K Kit)"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::mono_badge(
                    ui,
                    &format!("Ort. Başlangıç: ${:.0}", econ.avg_start_money),
                    ACCENT_GOLD,
                    BG_WELL,
                );
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            theme::mono_badge(
                ui,
                &format!("Full Buy: {}/{}", econ.full_buy_wins, econ.full_buy_rounds),
                GOOD,
                theme::with_alpha(GOOD, 22),
            );
            theme::mono_badge(
                ui,
                &format!("Force: {}/{}", econ.force_wins, econ.force_rounds),
                T_SAND,
                theme::with_alpha(T_SAND, 22),
            );
            theme::mono_badge(
                ui,
                &format!("Eco: {}/{}", econ.eco_wins, econ.eco_rounds),
                TEXT_SECONDARY,
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Solo Force: {}", econ.solo_desync_forces),
                if econ.solo_desync_forces > 0 { DANGER } else { GOOD },
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Kötü Reset: {}", econ.bad_reset_forces),
                if econ.bad_reset_forces > 0 { WARN } else { GOOD },
                BG_WELL,
            );
            theme::mono_badge(
                ui,
                &format!("Eksik Kit: {}", econ.missing_kits_on_full_buy),
                if econ.missing_kits_on_full_buy > 0 { CT_BLUE } else { GOOD },
                BG_WELL,
            );
        });

        ui.add_space(8.0);

        if m.rounds.is_empty() {
            ui.label(theme::ui_text("Tur bazlı ekonomi verisi bulunamadı.", 12.0, TEXT_DIM));
            return;
        }

        // Collect per-round economy entries
        let entries: Vec<(u8, TeamSide, TeamSide, Option<&RoundEconomyEntry>)> = m
            .rounds
            .iter()
            .map(|r| {
                let re = r.player_round_money.get(&p.steam_id);
                (r.round, r.winner, re.map(|e| e.side).unwrap_or(TeamSide::Unknown), re)
            })
            .collect();

        let max_money = entries
            .iter()
            .filter_map(|(_, _, _, re)| re.map(|e| e.start_money.max(e.cash_spent)))
            .max()
            .unwrap_or(10000)
            .max(6000) as f32;

        let chart_w = ui.available_width().max(320.0);
        let chart_h = 190.0;

        ScrollArea::horizontal()
            .id_salt("econ_chart_hscroll")
            .show(ui, |ui| {
                let min_bar_pitch = 26.0;
                let total_chart_w = chart_w.max(entries.len() as f32 * min_bar_pitch + 54.0);
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(total_chart_w, chart_h), Sense::click());
                let ptr = ui.painter_at(rect);

                ptr.rect_filled(rect, CornerRadius::same(4), BG_WELL);
                ptr.rect_stroke(
                    rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0, BORDER),
                    StrokeKind::Inside,
                );

                let pad_left = 44.0;
                let pad_right = 12.0;
                let pad_top = 24.0;
                let pad_bottom = 26.0;
                let plot_rect = Rect::from_min_max(
                    pos2(rect.left() + pad_left, rect.top() + pad_top),
                    pos2(rect.right() - pad_right, rect.bottom() - pad_bottom),
                );

                // Horizontal dollar reference lines
                for dollar in [0_u32, 4000, 8000, 12000, 16000] {
                    if dollar as f32 > max_money * 1.05 {
                        continue;
                    }
                    let y = plot_rect.bottom() - (dollar as f32 / max_money) * plot_rect.height();
                    ptr.line_segment(
                        [pos2(plot_rect.left(), y), pos2(plot_rect.right(), y)],
                        Stroke::new(1.0, BORDER),
                    );
                    ptr.text(
                        pos2(plot_rect.left() - 6.0, y),
                        Align2::RIGHT_CENTER,
                        format!("${}k", dollar / 1000),
                        FontId::monospace(9.5),
                        TEXT_DIM,
                    );
                }

                let step_w = plot_rect.width() / entries.len().max(1) as f32;
                let hover_pos = resp.hover_pos();
                let mut hovered_entry: Option<(u8, TeamSide, &RoundEconomyEntry)> = None;

                for (i, (round_num, winner, side, re_opt)) in entries.iter().enumerate() {
                    if i == 12 {
                        let hx = plot_rect.left() + i as f32 * step_w;
                        ptr.line_segment(
                            [pos2(hx, plot_rect.top() - 8.0), pos2(hx, plot_rect.bottom())],
                            Stroke::new(1.5, BORDER_STRONG),
                        );
                    }

                    let col_x = plot_rect.left() + i as f32 * step_w;
                    let col_rect = Rect::from_min_max(
                        pos2(col_x + 2.0, plot_rect.top()),
                        pos2(col_x + step_w - 2.0, plot_rect.bottom()),
                    );

                    let is_hl = state.highlighted_round == Some(*round_num);
                    if is_hl {
                        ptr.rect_filled(
                            col_rect,
                            CornerRadius::same(2),
                            theme::with_alpha(ACCENT_GOLD, 22),
                        );
                    }

                    if let Some(re) = re_opt {
                        let buy_col = theme::buy_type_color(re.buy_type);
                        let start_h = (re.start_money as f32 / max_money) * plot_rect.height();
                        let spent_h = (re.cash_spent as f32 / max_money) * plot_rect.height();

                        let bar_w = (step_w * 0.62).clamp(8.0, 22.0);
                        let cx = col_rect.center().x;

                        // Background bar = Start Money
                        let start_rect = Rect::from_min_max(
                            pos2(cx - bar_w * 0.5, plot_rect.bottom() - start_h),
                            pos2(cx + bar_w * 0.5, plot_rect.bottom()),
                        );
                        ptr.rect_filled(
                            start_rect,
                            CornerRadius::same(2),
                            theme::with_alpha(buy_col, 48),
                        );
                        ptr.rect_stroke(
                            start_rect,
                            CornerRadius::same(2),
                            Stroke::new(1.0, theme::with_alpha(buy_col, 140)),
                            StrokeKind::Inside,
                        );

                        // Foreground bar = Cash Spent
                        if spent_h > 1.0 {
                            let spent_rect = Rect::from_min_max(
                                pos2(cx - bar_w * 0.36, plot_rect.bottom() - spent_h),
                                pos2(cx + bar_w * 0.36, plot_rect.bottom()),
                            );
                            ptr.rect_filled(spent_rect, CornerRadius::same(2), buy_col);
                        }

                        // Warning Marker above bar
                        let warn_marker = if re.solo_desync_force {
                            Some(("!F", DANGER))
                        } else if re.bad_reset_force {
                            Some(("!R", WARN))
                        } else if re.missing_kit_full_buy {
                            Some(("!K", CT_BLUE))
                        } else if re.passive_save {
                            Some(("S", TEXT_SECONDARY))
                        } else {
                            None
                        };
                        if let Some((tag, tcol)) = warn_marker {
                            ptr.text(
                                pos2(cx, (plot_rect.bottom() - start_h - 4.0).max(rect.top() + 11.0)),
                                Align2::CENTER_BOTTOM,
                                tag,
                                FontId::monospace(9.0),
                                tcol,
                            );
                        }

                        if hover_pos.is_some_and(|hp| col_rect.contains(hp)) {
                            hovered_entry = Some((*round_num, *winner, re));
                            if resp.clicked() {
                                state.highlighted_round = Some(*round_num);
                            }
                        }
                    }

                    // Bottom Round Number & Side Pip
                    let side_col = theme::side_color(*side);
                    ptr.text(
                        pos2(col_rect.center().x, rect.bottom() - 12.0),
                        Align2::CENTER_CENTER,
                        format!("{round_num}"),
                        FontId::monospace(9.5),
                        if is_hl { ACCENT_GOLD } else { side_col },
                    );
                }

                if let Some((rnum, winner, re)) = hovered_entry {
                    let mut flags = Vec::new();
                    if re.solo_desync_force {
                        flags.push("Solo Force (Takımla Uyumsuz)");
                    }
                    if re.bad_reset_force {
                        flags.push("Kötü Reset Force");
                    }
                    if re.missing_kit_full_buy {
                        flags.push("Full Buy'da Eksik Kit");
                    }
                    if re.passive_save {
                        flags.push("Pasif Save");
                    }
                    if re.died_holding_grenade {
                        flags.push("Elinde Bomba İle Öldü");
                    }
                    let flag_txt = if flags.is_empty() {
                        "Ekonomi uyumlu".to_owned()
                    } else {
                        flags.join(" · ")
                    };
                    resp.on_hover_text(format!(
                        "Tur R{rnum} ({}) — Kazanan: {}\nBaşlangıç: ${}  |  Harcama: ${}  |  Ekipman: ${}\nKişisel Buy: {}  |  Takım Buy: {}\nKit: {}  |  Kullanılmayan Util: ${}\nUyarı: {flag_txt}",
                        re.side.label_tr(),
                        winner.label_tr(),
                        re.start_money,
                        re.cash_spent,
                        re.equip_value,
                        re.buy_type.label_tr(),
                        re.team_buy_type.label_tr(),
                        if re.had_defuse_kit { "Var" } else { "Yok" },
                        re.unused_util_value_on_death
                    ));
                }
            });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (lbl, col) in [
                ("Full Buy", GOOD),
                ("Anti-Eco", CT_BLUE),
                ("Force", T_SAND),
                ("Eco", TEXT_DIM),
                ("Tabanca", ACCENT_GOLD),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(2), col);
                    ui.label(theme::ui_text(lbl, 11.0, TEXT_SECONDARY));
                });
            }
        });
    });
}

fn render_side_comparison(ui: &mut Ui, ct: &SideSplit, t: &SideSplit) {
    let total_w = ui.available_width();

    if total_w >= 640.0 {
        theme::split_2(
            ui,
            0.50,
            12.0,
            |ui| {
                let w = ui.available_width();
                render_side_card(ui, w, "CT Tarafı Performansı", CT_BLUE, ct);
            },
            |ui| {
                let w = ui.available_width();
                render_side_card(ui, w, "T Tarafı Performansı", T_SAND, t);
            },
        );
    } else {
        render_side_card(ui, total_w, "CT Tarafı Performansı", CT_BLUE, ct);
        ui.add_space(8.0);
        render_side_card(ui, total_w, "T Tarafı Performansı", T_SAND, t);
    }
}

fn render_side_card(ui: &mut Ui, width: f32, title: &str, col: Color32, s: &SideSplit) {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            let inner_w = (width - 26.0).max(200.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
                ui.painter().rect_filled(bar, CornerRadius::same(1), col);
                ui.label(theme::ui_text(title, 13.5, TEXT_PRIMARY).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        theme::mono_text(format!("Rating {:.2}", s.rating), 13.5, theme::rating_color(s.rating))
                            .strong(),
                    );
                });
            });
            ui.add_space(8.0);

            Grid::new(format!("side_split_{title}"))
                .num_columns(4)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label(theme::ui_text("Tur Sayısı", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{}", s.rounds), 12.0, TEXT_PRIMARY));
                    ui.label(theme::ui_text("K / D / A", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(
                        format!("{} / {} / {}", s.kills, s.deaths, s.assists),
                        12.0,
                        TEXT_PRIMARY,
                    ));
                    ui.end_row();

                    ui.label(theme::ui_text("ADR", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{:.1}", s.adr), 12.0, TEXT_PRIMARY));
                    ui.label(theme::ui_text("KAST %", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{:.1}%", s.kast_pct), 12.0, TEXT_PRIMARY));
                    ui.end_row();

                    ui.label(theme::ui_text("Counter-Strafe", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(
                        format!("{:.1}%", s.counter_strafe_pct),
                        12.0,
                        if s.counter_strafe_pct >= 84.0 { GOOD } else { WARN },
                    ));
                    ui.label(theme::ui_text("Trade %", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{:.1}%", s.trade_pct), 12.0, TEXT_PRIMARY));
                    ui.end_row();

                    ui.label(theme::ui_text("HS %", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(format!("{:.1}%", s.hs_pct), 12.0, ACCENT_GOLD));
                    ui.label(theme::ui_text("Açılış K/D", 11.5, TEXT_DIM));
                    ui.label(theme::mono_text(
                        format!("{}/{}", s.opening_kills, s.opening_deaths),
                        12.0,
                        if s.opening_kills >= s.opening_deaths { GOOD } else { DANGER },
                    ));
                    ui.end_row();
                });

            ui.add_space(6.0);
            theme::hairline_h(ui);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::ui_text("En Verimli:", 11.0, TEXT_DIM));
                theme::badge(
                    ui,
                    if s.top_kill_zone.is_empty() { "—" } else { &s.top_kill_zone },
                    GOOD,
                    theme::with_alpha(GOOD, 22),
                );
                ui.label(theme::ui_text("En Riskli:", 11.0, TEXT_DIM));
                theme::badge(
                    ui,
                    if s.top_death_zone.is_empty() { "—" } else { &s.top_death_zone },
                    DANGER,
                    theme::with_alpha(DANGER, 22),
                );
            });
        });
}

fn render_tside_rules_grid(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    rules: &[TSideRuleScore],
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "10-Kural T-Tarafı Disiplin Matrisi",
            Some("Skorlar, durum şeritleri ve kanıt turlarına hızlı geçiş"),
        );
        ui.add_space(8.0);

        if rules.is_empty() {
            ui.label(theme::ui_text("T-Tarafı kural puanlaması bulunamadı.", 12.5, TEXT_DIM));
            return;
        }

        let avail = ui.available_width();
        let cols = if avail >= 980.0 {
            5
        } else if avail >= 600.0 {
            2
        } else {
            1
        };

        for chunk in rules.chunks(cols) {
            theme::equal_row(ui, chunk, 8.0, |ui, _, rule, col_w| {
                render_tside_rule_card(ui, state, m, rule, col_w, actions);
            });
            ui.add_space(8.0);
        }
    });
}

fn render_tside_rule_card(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    rule: &TSideRuleScore,
    width: f32,
    actions: &mut Vec<UiAction>,
) {
    let is_hl = state.highlighted_tside_rule.as_deref() == Some(rule.id.as_str());
    let st_col = theme::rule_status_color(rule.status);
    let st_txt = match rule.status {
        RuleStatus::Pass => "GEÇTİ",
        RuleStatus::Warn => "DİKKAT",
        RuleStatus::Fail => "ZAYIF",
    };

    let resp = Frame::new()
        .fill(BG_WELL)
        .stroke(Stroke::new(
            if is_hl { 1.5 } else { 1.0 },
            if is_hl { ACCENT_GOLD } else { BORDER },
        ))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 9))
        .show(ui, |ui| {
            let inner_w = (width - 22.0).max(120.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.set_min_height(142.0);

            ui.horizontal(|ui| {
                theme::badge(ui, st_txt, st_col, theme::with_alpha(st_col, 24));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::mono_text(format!("{:.0}/100", rule.score), 12.0, st_col).strong());
                });
            });
            ui.add_space(4.0);
            ui.label(theme::ui_text(&rule.title, 12.0, TEXT_PRIMARY).strong());
            ui.add_space(3.0);
            theme::paint_progress_bar(ui, inner_w, 5.0, rule.score / 100.0, st_col, BG_PANEL);
            ui.add_space(4.0);
            ui.label(theme::mono_text(&rule.metric_text, 10.5, ACCENT_GOLD));
            ui.add_space(3.0);
            ui.add(eframe::egui::Label::new(theme::ui_text(&rule.summary, 11.0, TEXT_SECONDARY)).wrap());

            if !rule.evidence_rounds.is_empty() {
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    for r in rule.evidence_rounds.iter().take(5) {
                        if ui
                            .add(
                                egui::Button::new(theme::mono_text(format!("R{r}"), 10.0, TEXT_PRIMARY))
                                    .fill(BG_PANEL)
                                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                                    .corner_radius(CornerRadius::same(3)),
                            )
                            .on_hover_text(format!("R{r} turunu haritada incele"))
                            .clicked()
                        {
                            state.apply_jump(
                                &JumpTarget::Radar {
                                    round: Some(*r),
                                    zone: None,
                                },
                                None,
                                Some(m),
                                actions,
                            );
                        }
                    }
                });
            }
        });

    let r = resp.response.rect;
    let stripe = Rect::from_min_size(pos2(r.left() + 1.0, r.top() + 4.0), vec2(2.5, r.height() - 8.0));
    ui.painter().rect_filled(stripe, CornerRadius::same(1), st_col);
}
