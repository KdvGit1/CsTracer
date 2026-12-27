use crate::model::{HitboxBreakdown, MatchRecord, PlayerMatchStats, WeaponClass};
use crate::theme::{
    self, ACCENT_GOLD, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND, WARN,
};
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Grid, Layout, Margin, Pos2, Rect,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn render(ui: &mut Ui, _m: &MatchRecord, selected_player: Option<&PlayerMatchStats>) {
    let Some(p) = selected_player else {
        ui.label(theme::ui_text("Oyuncu seçilmedi.", 13.0, TEXT_DIM));
        return;
    };

    let aim = &p.aim;

    // 1. Top Aim & Movement Telemetry Strip — strict 5 equal columns on one row
    let kpis = [0u8, 1, 2, 3, 4];
    theme::equal_row(ui, &kpis, 8.0, |ui, idx, _, col_w| match idx {
        0 => theme::kpi_tile(
            ui,
            col_w,
            "COUNTER-STRAFE",
            &format!("{:.1}%", aim.counter_strafe_pct),
            if aim.counter_strafe_pct >= 84.0 {
                GOOD
            } else if aim.counter_strafe_pct >= 72.0 {
                WARN
            } else {
                DANGER
            },
            None,
            TEXT_DIM,
            Some(&format!("{} toplam atış", aim.total_shots)),
        ),
        1 => theme::kpi_tile(
            ui,
            col_w,
            "HAREKETLİ ATIŞ",
            &format!("{:.1}%", aim.moving_shot_pct),
            if aim.moving_shot_pct <= 14.0 {
                GOOD
            } else if aim.moving_shot_pct <= 24.0 {
                WARN
            } else {
                DANGER
            },
            None,
            TEXT_DIM,
            Some(&format!("{} havada atış", aim.airborne_shots)),
        ),
        2 => theme::kpi_tile(
            ui,
            col_w,
            "MEDYAN TTD",
            &format!("{:.0} ms", aim.median_ttd_ms),
            if aim.median_ttd_ms > 0.0 && aim.median_ttd_ms <= 240.0 {
                GOOD
            } else if aim.median_ttd_ms <= 330.0 {
                TEXT_PRIMARY
            } else {
                WARN
            },
            Some(&format!("Hızlı: {:.0}%", aim.fast_reaction_pct)),
            CT_BLUE,
            Some(&format!("Ort: {:.0} ms ({} örn.)", aim.avg_ttd_ms, aim.ttd_samples)),
        ),
        3 => theme::kpi_tile(
            ui,
            col_w,
            "KARŞILIKLI DÜELLO",
            &format!("{:.1}%", aim.mutual_duel_win_pct),
            if aim.mutual_duel_win_pct >= 54.0 {
                GOOD
            } else if aim.mutual_duel_win_pct >= 45.0 {
                TEXT_PRIMARY
            } else {
                DANGER
            },
            None,
            TEXT_DIM,
            Some(&format!("{} / {} kazanıldı", aim.mutual_duels_won, aim.mutual_duels)),
        ),
        _ => theme::kpi_tile(
            ui,
            col_w,
            "GEREKSİZ RELOAD",
            &format!("{}", aim.unnecessary_reloads),
            if aim.unnecessary_reloads <= 2 {
                GOOD
            } else if aim.unnecessary_reloads <= 5 {
                WARN
            } else {
                DANGER
            },
            None,
            TEXT_DIM,
            Some("Yüksek şarjörle yenileme"),
        ),
    });

    ui.add_space(12.0);

    // 2. Two-Column Core Section: strict bounded max_rect split
    let total_w = ui.available_width();
    if total_w >= 860.0 {
        theme::split_2(
            ui,
            0.55,
            12.0,
            |ui| {
                render_movement_and_spray(ui, p);
            },
            |ui| {
                render_hitbox_card(ui, &p.hitbox);
            },
        );
    } else {
        render_movement_and_spray(ui, p);
        ui.add_space(10.0);
        render_hitbox_card(ui, &p.hitbox);
    }

    ui.add_space(12.0);

    // 3. Weapon Mastery Table
    render_weapon_mastery(ui, p);
}

fn render_movement_and_spray(ui: &mut Ui, p: &PlayerMatchStats) {
    let aim = &p.aim;

    // Counter-strafing per weapon class
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Silah Sınıfına Göre Counter-Strafe Disiplini",
            Some("Stabil atış vs hareketli atış oranı"),
        );
        ui.add_space(8.0);

        let classes = if aim.weapon_class_movement.is_empty() {
            Vec::new()
        } else {
            let mut v = aim.weapon_class_movement.clone();
            v.sort_by_key(|c| match c.class {
                WeaponClass::Rifle => 0,
                WeaponClass::Sniper => 1,
                WeaponClass::Pistol => 2,
                WeaponClass::Smg => 3,
                WeaponClass::Shotgun => 4,
                WeaponClass::Other => 5,
            });
            v
        };

        if classes.is_empty() {
            ui.label(theme::ui_text("Silah sınıfı atış verisi yok.", 12.0, TEXT_DIM));
        } else {
            for wcm in classes {
                ui.horizontal(|ui| {
                    ui.label(theme::ui_text(wcm.class.label_tr(), 12.5, TEXT_PRIMARY).strong());
                    ui.label(theme::mono_text(
                        format!("({} atış)", wcm.shots),
                        11.0,
                        TEXT_DIM,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cs_col = if wcm.counter_strafe_pct >= 84.0 {
                            GOOD
                        } else if wcm.counter_strafe_pct >= 70.0 {
                            WARN
                        } else {
                            DANGER
                        };
                        ui.label(theme::mono_text(
                            format!(
                                "Stabil {:.1}%  |  Hareketli {:.1}%",
                                wcm.counter_strafe_pct, wcm.moving_shot_pct
                            ),
                            11.5,
                            cs_col,
                        ));
                    });
                });
                let w = ui.available_width();
                let (bar_r, _) = ui.allocate_exact_size(vec2(w, 8.0), Sense::hover());
                let ptr = ui.painter();
                ptr.rect_filled(bar_r, CornerRadius::same(2), BG_WELL);
                let stable_frac = (wcm.counter_strafe_pct / 100.0).clamp(0.0, 1.0);
                let moving_frac = (wcm.moving_shot_pct / 100.0).clamp(0.0, 1.0 - stable_frac);
                if stable_frac > 0.005 {
                    ptr.rect_filled(
                        Rect::from_min_size(
                            bar_r.min,
                            vec2(bar_r.width() * stable_frac, bar_r.height()),
                        ),
                        CornerRadius::same(2),
                        GOOD,
                    );
                }
                if moving_frac > 0.005 {
                    ptr.rect_filled(
                        Rect::from_min_size(
                            pos2(bar_r.left() + bar_r.width() * stable_frac, bar_r.top()),
                            vec2(bar_r.width() * moving_frac, bar_r.height()),
                        ),
                        CornerRadius::same(2),
                        DANGER,
                    );
                }
                ui.add_space(6.0);
            }
        }
    });

    ui.add_space(10.0);

    // Early vs Late Spray & Angle Error Gauges
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "Spray Kontrolü & Crosshair Yerleşimi",
            Some("İlk 1–3 mermi vs 4+ mermi ve açı sapması"),
        );
        ui.add_space(8.0);

        // Early vs Late Spray Comparison Bars
        let spray_rows = [
            (
                "Erken Burst (1–3. Mermi)",
                aim.early_spray_acc_pct,
                aim.early_spray_hits,
                aim.early_spray_shots,
                CT_BLUE,
            ),
            (
                "Geç Spray (4+ Mermi)",
                aim.late_spray_acc_pct,
                aim.late_spray_hits,
                aim.late_spray_shots,
                ACCENT_GOLD,
            ),
        ];

        for (lbl, pct, hits, shots, col) in spray_rows {
            ui.horizontal(|ui| {
                ui.label(theme::ui_text(lbl, 12.0, TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::mono_text(
                        format!("{pct:.1}%  ({hits}/{shots})"),
                        12.0,
                        col,
                    ));
                });
            });
            theme::paint_progress_bar(ui, ui.available_width(), 9.0, pct / 100.0, col, BG_WELL);
            ui.add_space(6.0);
        }

        ui.add_space(6.0);
        theme::hairline_h(ui);
        ui.add_space(8.0);

        // Radial / Reticle Angle Error Gauges (strict 50/50 split)
        theme::split_2(
            ui,
            0.50,
            10.0,
            |ui| {
                let w = ui.available_width();
                paint_angle_gauge(
                    ui,
                    w,
                    "Kafa Açı Hatası",
                    aim.head_error_deg,
                    &format!("{} örnek", aim.head_error_samples),
                    2.5,
                    5.0,
                );
            },
            |ui| {
                let w = ui.available_width();
                paint_angle_gauge(
                    ui,
                    w,
                    "Gövde Açı Hatası",
                    aim.body_error_deg,
                    "İlk temas sapması",
                    3.0,
                    6.0,
                );
            },
        );
    });
}

fn paint_angle_gauge(
    ui: &mut Ui,
    width: f32,
    title: &str,
    deg: f32,
    sub: &str,
    good_thresh: f32,
    warn_thresh: f32,
) {
    let col = if deg <= 0.01 {
        TEXT_DIM
    } else if deg <= good_thresh {
        GOOD
    } else if deg <= warn_thresh {
        WARN
    } else {
        DANGER
    };

    Frame::new()
        .fill(BG_WELL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let inner_w = (width - 18.0).max(100.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.label(theme::ui_text(title, 11.5, TEXT_SECONDARY).strong());
            ui.add_space(4.0);

            let (rect, _) = ui.allocate_exact_size(vec2(inner_w, 86.0), Sense::hover());
            let p = ui.painter();
            let center = pos2(rect.center().x, rect.center().y + 4.0);
            let r = 34.0;

            // Reference concentric reticle rings
            p.circle_stroke(center, r, Stroke::new(1.0, BORDER_STRONG));
            p.circle_stroke(center, r * 0.58, Stroke::new(1.0, BORDER));
            p.line_segment(
                [pos2(center.x - r - 4.0, center.y), pos2(center.x + r + 4.0, center.y)],
                Stroke::new(1.0, BORDER),
            );
            p.line_segment(
                [pos2(center.x, center.y - r - 4.0), pos2(center.x, center.y + r + 4.0)],
                Stroke::new(1.0, BORDER),
            );

            // Deviation arc (mapped 0..15 deg -> 0..TAU*0.75)
            let norm = (deg / 15.0).clamp(0.0, 1.0);
            let segments = 28;
            let start_ang = -std::f32::consts::FRAC_PI_2;
            let sweep = norm * std::f32::consts::TAU * 0.85;
            if norm > 0.01 {
                let pts: Vec<Pos2> = (0..=segments)
                    .map(|i| {
                        let t = i as f32 / segments as f32;
                        let a = start_ang + sweep * t;
                        pos2(center.x + a.cos() * r, center.y + a.sin() * r)
                    })
                    .collect();
                p.line(pts, Stroke::new(3.0, col));
            }

            // Offset reticle dot proportional to error
            let dot_r = norm * (r * 0.72);
            let dot_pos = pos2(center.x + dot_r * 0.78, center.y - dot_r * 0.52);
            p.line_segment([center, dot_pos], Stroke::new(1.2, theme::with_alpha(col, 160)));
            p.circle_filled(dot_pos, 3.2, col);
            p.circle_filled(center, 2.0, TEXT_PRIMARY);

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(theme::mono_text(format!("{deg:.2}°"), 15.0, col).strong());
                ui.add_space(8.0);
                ui.add(eframe::egui::Label::new(theme::ui_text(sub, 10.5, TEXT_DIM)).truncate());
            });
        });
}

fn render_hitbox_card(ui: &mut Ui, hb: &HitboxBreakdown) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(
            ui,
            "5-Bölge Hitbox Dağılımı",
            Some(&format!("Toplam {} isabetli vuruş", hb.total_hits())),
        );
        ui.add_space(8.0);

        let canvas_w = ui.available_width().max(260.0);
        let canvas_h = 340.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(canvas_w, canvas_h), Sense::hover());
        let p = ui.painter_at(rect);

        // Recessed background & subtle tactical scan grid
        p.rect_filled(rect, CornerRadius::same(4), BG_WELL);
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        let grid_col = theme::with_alpha(BORDER, 110);
        for step in 1..6 {
            let y = rect.top() + rect.height() * (step as f32 / 6.0);
            p.line_segment([pos2(rect.left() + 8.0, y), pos2(rect.right() - 8.0, y)], Stroke::new(1.0, grid_col));
        }

        let cx = rect.center().x;
        let top = rect.top() + 26.0;
        let s = (rect.height() - 48.0) / 290.0; // normalized operator scale (~290 units tall)

        let total_hits = hb.total_hits().max(1);
        let head_pct = hb.pct(hb.head_hits);
        let chest_pct = hb.pct(hb.chest_hits);
        let stomach_pct = hb.pct(hb.stomach_hits);
        let arms_pct = hb.pct(hb.arms_hits);
        let legs_pct = hb.pct(hb.legs_hits);
        let max_pct = head_pct
            .max(chest_pct)
            .max(stomach_pct)
            .max(arms_pct)
            .max(legs_pct)
            .max(15.0);

        let heat_color = |hits: u32, pct: f32| -> Color32 {
            if hits == 0 {
                return Color32::from_rgb(0x18, 0x1D, 0x28);
            }
            let t = (pct / max_pct).clamp(0.0, 1.0);
            let slate = Color32::from_rgb(0x2B, 0x35, 0x48);
            if t < 0.5 {
                theme::lerp_color(slate, ACCENT_GOLD, t * 2.0)
            } else {
                theme::lerp_color(ACCENT_GOLD, DANGER, (t - 0.5) * 2.0)
            }
        };

        let hover_pos = resp.hover_pos();

        // Operator Polygon Definitions (symmetrical around cx)
        let pt = |dx: f32, dy: f32| -> Pos2 { pos2(cx + dx * s, top + dy * s) };

        // 1. Head (Helmet + Neck)
        let head_poly = vec![
            pt(-13.0, 4.0),
            pt(0.0, 0.0),
            pt(13.0, 4.0),
            pt(15.0, 24.0),
            pt(9.0, 38.0),
            pt(-9.0, 38.0),
            pt(-15.0, 24.0),
        ];

        // 2. Chest (Upper Torso + Shoulders)
        let chest_poly = vec![
            pt(-36.0, 44.0),
            pt(-11.0, 39.0),
            pt(11.0, 39.0),
            pt(36.0, 44.0),
            pt(30.0, 102.0),
            pt(-30.0, 102.0),
        ];

        // 3. Stomach (Midsection & Pelvis)
        let stomach_poly = vec![
            pt(-29.0, 104.0),
            pt(29.0, 104.0),
            pt(26.0, 152.0),
            pt(0.0, 162.0),
            pt(-26.0, 152.0),
        ];

        // 4. Arms (Left & Right)
        let arm_l_poly = vec![
            pt(-39.0, 47.0),
            pt(-31.0, 62.0),
            pt(-38.0, 114.0),
            pt(-45.0, 148.0),
            pt(-57.0, 144.0),
            pt(-52.0, 100.0),
        ];
        let arm_r_poly = vec![
            pt(39.0, 47.0),
            pt(52.0, 100.0),
            pt(57.0, 144.0),
            pt(45.0, 148.0),
            pt(38.0, 114.0),
            pt(31.0, 62.0),
        ];

        // 5. Legs (Left & Right)
        let leg_l_poly = vec![
            pt(-26.0, 155.0),
            pt(-4.0, 164.0),
            pt(-10.0, 232.0),
            pt(-14.0, 286.0),
            pt(-28.0, 286.0),
            pt(-28.0, 224.0),
        ];
        let leg_r_poly = vec![
            pt(4.0, 164.0),
            pt(26.0, 155.0),
            pt(28.0, 224.0),
            pt(28.0, 286.0),
            pt(14.0, 286.0),
            pt(10.0, 232.0),
        ];

        let mut hovered_zone: Option<(&str, u32, u32, f32)> = None;

        let draw_zone = |polys: Vec<Vec<Pos2>>,
                         name: &'static str,
                         hits: u32,
                         dmg: u32,
                         pct: f32,
                         hovered_out: &mut Option<(&'static str, u32, u32, f32)>| {
            let fill = heat_color(hits, pct);
            let mut is_hov = false;
            for poly in &polys {
                let bb = Rect::from_points(poly);
                if hover_pos.is_some_and(|hp| bb.contains(hp)) {
                    is_hov = true;
                }
            }
            let stroke = if is_hov {
                *hovered_out = Some((name, hits, dmg, pct));
                Stroke::new(1.6, TEXT_PRIMARY)
            } else {
                Stroke::new(1.0, BORDER_STRONG)
            };
            for poly in polys {
                p.add(Shape::convex_polygon(poly, fill, stroke));
            }
        };

        draw_zone(vec![head_poly], "Kafa", hb.head_hits, hb.head_dmg, head_pct, &mut hovered_zone);
        draw_zone(vec![chest_poly], "Göğüs", hb.chest_hits, hb.chest_dmg, chest_pct, &mut hovered_zone);
        draw_zone(vec![stomach_poly], "Karın", hb.stomach_hits, hb.stomach_dmg, stomach_pct, &mut hovered_zone);
        draw_zone(vec![arm_l_poly, arm_r_poly], "Kollar", hb.arms_hits, hb.arms_dmg, arms_pct, &mut hovered_zone);
        draw_zone(vec![leg_l_poly, leg_r_poly], "Bacaklar", hb.legs_hits, hb.legs_dmg, legs_pct, &mut hovered_zone);

        // Crisp Callout Leader Lines & Telemetry Labels
        let draw_callout = |anchor: Pos2, elbow_x: f32, align_right: bool, title: &str, pct: f32, hits: u32, dmg: u32| {
            let fill = heat_color(hits, pct);
            let line_col = if hits > 0 { BORDER_STRONG } else { BORDER };
            let end = pos2(elbow_x, anchor.y);
            p.circle_filled(anchor, 2.5, if hits > 0 { fill } else { TEXT_DIM });
            p.line_segment([anchor, end], Stroke::new(1.0, line_col));

            let align = if align_right { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
            let tx = if align_right { end.x + 6.0 } else { end.x - 6.0 };
            p.text(
                pos2(tx, anchor.y - 6.0),
                align,
                format!("{title}  {pct:.1}%"),
                FontId::monospace(11.0),
                if hits > 0 { TEXT_PRIMARY } else { TEXT_DIM },
            );
            p.text(
                pos2(tx, anchor.y + 7.0),
                align,
                format!("{hits} vuruş · {dmg} dmg"),
                FontId::monospace(9.5),
                TEXT_SECONDARY,
            );
        };

        let left_label_x = (cx - 72.0 * s).max(rect.left() + 105.0);
        let right_label_x = (cx + 72.0 * s).min(rect.right() - 105.0);

        draw_callout(pt(14.0, 18.0), right_label_x, true, "Kafa", head_pct, hb.head_hits, hb.head_dmg);
        draw_callout(pt(-28.0, 68.0), left_label_x, false, "Göğüs", chest_pct, hb.chest_hits, hb.chest_dmg);
        draw_callout(pt(24.0, 126.0), right_label_x, true, "Karın", stomach_pct, hb.stomach_hits, hb.stomach_dmg);
        draw_callout(pt(-48.0, 122.0), left_label_x, false, "Kollar", arms_pct, hb.arms_hits, hb.arms_dmg);
        draw_callout(pt(22.0, 224.0), right_label_x, true, "Bacaklar", legs_pct, hb.legs_hits, hb.legs_dmg);

        // Heat Legend Strip at Bottom
        let leg_w = 130.0;
        let leg_rect = Rect::from_min_size(
            pos2(rect.left() + 12.0, rect.bottom() - 18.0),
            vec2(leg_w, 6.0),
        );
        let steps = 16;
        for i in 0..steps {
            let t = i as f32 / (steps - 1) as f32;
            let c = if t < 0.5 {
                theme::lerp_color(Color32::from_rgb(0x2B, 0x35, 0x48), ACCENT_GOLD, t * 2.0)
            } else {
                theme::lerp_color(ACCENT_GOLD, DANGER, (t - 0.5) * 2.0)
            };
            let sw = leg_w / steps as f32;
            p.rect_filled(
                Rect::from_min_size(pos2(leg_rect.left() + i as f32 * sw, leg_rect.top()), vec2(sw + 0.5, 6.0)),
                CornerRadius::ZERO,
                c,
            );
        }
        p.text(
            pos2(leg_rect.right() + 8.0, leg_rect.center().y),
            Align2::LEFT_CENTER,
            format!("Yoğunluk (0% → {max_pct:.0}%)"),
            FontId::monospace(9.5),
            TEXT_DIM,
        );

        let _ = total_hits;

        if let Some((zname, zhits, zdmg, zpct)) = hovered_zone {
            resp.on_hover_text(format!(
                "{zname}\nİsabet: {zhits} ({zpct:.1}%)\nToplam Hasar: {zdmg}"
            ));
        }
    });
}

fn render_weapon_mastery(ui: &mut Ui, p: &PlayerMatchStats) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Silah Ustalığı Tablosu", Some("Kill, isabet ve hareketli atış verimliliği"));
        ui.add_space(8.0);

        if p.weapons.is_empty() {
            ui.label(theme::ui_text("Silah bazlı istatistik bulunamadı.", 12.0, TEXT_DIM));
            return;
        }

        let mut weapons = p.weapons.clone();
        weapons.sort_by(|a, b| b.kills.cmp(&a.kills).then_with(|| b.damage.cmp(&a.damage)));

        ScrollArea::horizontal()
            .id_salt("weapon_mastery_hscroll")
            .show(ui, |ui| {
                Grid::new("weapon_mastery_grid")
                    .num_columns(9)
                    .striped(true)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for h in [
                            "Silah", "Sınıf", "Kill", "HS%", "Hasar", "İsabet%", "Hareketli%",
                            "Ort. Mesafe", "Verimlilik",
                        ] {
                            ui.label(theme::ui_text(h, 11.0, TEXT_DIM).strong());
                        }
                        ui.end_row();

                        for w in &weapons {
                            ui.label(theme::ui_text(&w.weapon, 12.5, TEXT_PRIMARY).strong());
                            theme::badge(ui, w.class.label_tr(), TEXT_SECONDARY, BG_WELL);
                            ui.label(theme::mono_text(format!("{}", w.kills), 12.0, TEXT_PRIMARY));
                            ui.label(theme::mono_text(format!("{:.0}%", w.hs_pct), 12.0, ACCENT_GOLD));
                            ui.label(theme::mono_text(format!("{}", w.damage), 12.0, TEXT_SECONDARY));
                            ui.label(theme::mono_text(
                                format!("{:.1}%", w.accuracy_pct),
                                12.0,
                                CT_BLUE,
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.1}%", w.moving_shot_pct),
                                12.0,
                                if w.moving_shot_pct <= 15.0 {
                                    GOOD
                                } else if w.moving_shot_pct <= 28.0 {
                                    WARN
                                } else {
                                    DANGER
                                },
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.0} u", w.avg_distance),
                                12.0,
                                TEXT_SECONDARY,
                            ));
                            ui.label(theme::mono_text(
                                format!("{:.2}", w.efficiency),
                                12.0,
                                if w.efficiency >= 1.2 {
                                    GOOD
                                } else if w.efficiency >= 0.8 {
                                    TEXT_PRIMARY
                                } else {
                                    T_SAND
                                },
                            ));
                            ui.end_row();
                        }
                    });
            });
    });
}
