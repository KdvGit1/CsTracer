use crate::assets::{self, RadarMapMeta};
use crate::model::{KillEvent, MatchRecord, PlayerMatchStats, TeamSide, UtilityKind};
use crate::theme::{
    self, ACCENT_GOLD, BG_PANEL, BG_WELL, BORDER, BORDER_STRONG, CT_BLUE, DANGER, GOOD, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY, T_SAND,
};
use crate::ui::{UiState};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, ComboBox, Context, CornerRadius, FontId, Frame,
    Layout, Margin, Painter, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use std::collections::{BTreeMap, VecDeque};

// ---------------------------------------------------------------------------
// Lazy, Low-RAM LRU Radar Texture Cache (capped at 3 decoded PNGs)
// ---------------------------------------------------------------------------

pub struct RadarTextureCache {
    entries: BTreeMap<(String, bool), TextureHandle>,
    order: VecDeque<(String, bool)>,
    max_entries: usize,
}

impl Default for RadarTextureCache {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            max_entries: 3,
        }
    }
}

impl RadarTextureCache {
    pub fn get_or_load(
        &mut self,
        ctx: &Context,
        map_name: &str,
        lower: bool,
    ) -> Option<&TextureHandle> {
        let key = (map_name.to_owned(), lower);
        if self.entries.contains_key(&key) {
            return self.entries.get(&key);
        }

        let png_bytes = assets::get_radar_png(map_name, lower)?;
        let decoded =
            image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png).ok()?;
        let rgba = decoded.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());

        while self.entries.len() >= self.max_entries {
            if let Some(evict) = self.order.pop_front() {
                self.entries.remove(&evict);
            } else {
                break;
            }
        }

        let tex = ctx.load_texture(
            format!("radar:{map_name}:{lower}"),
            color_image,
            TextureOptions::LINEAR,
        );
        self.order.push_back(key.clone());
        self.entries.insert(key.clone(), tex);
        self.entries.get(&key)
    }
}

// ---------------------------------------------------------------------------
// Shared Coordinate Helpers
// ---------------------------------------------------------------------------

pub struct MapProjector {
    meta: Option<&'static RadarMapMeta>,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
}

impl MapProjector {
    pub fn for_match(m: &MatchRecord) -> Self {
        let meta = assets::get_radar_meta(&m.map_name);
        if meta.is_some() {
            return Self {
                meta,
                min_x: -3000.0,
                max_x: 3000.0,
                min_y: -3000.0,
                max_y: 3000.0,
            };
        }
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        let mut observe = |x: f32, y: f32| {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        };
        for k in &m.kills {
            observe(k.attacker_pos[0], k.attacker_pos[1]);
            observe(k.victim_pos[0], k.victim_pos[1]);
        }
        for p in &m.players {
            for rp in &p.route_paths {
                for pt in &rp.points {
                    observe(pt.x, pt.y);
                }
            }
        }
        if min_x >= max_x || min_y >= max_y {
            min_x = -2500.0;
            max_x = 2500.0;
            min_y = -2500.0;
            max_y = 2500.0;
        }
        let pad_x = (max_x - min_x).max(400.0) * 0.12;
        let pad_y = (max_y - min_y).max(400.0) * 0.12;
        Self {
            meta: None,
            min_x: min_x - pad_x,
            max_x: max_x + pad_x,
            min_y: min_y - pad_y,
            max_y: max_y + pad_y,
        }
    }

    pub fn for_map_name(map_name: &str) -> Self {
        Self {
            meta: assets::get_radar_meta(map_name),
            min_x: -3000.0,
            max_x: 3000.0,
            min_y: -3000.0,
            max_y: 3000.0,
        }
    }

    pub fn world_to_uv(&self, x: f32, y: f32) -> (f32, f32) {
        if let Some(meta) = self.meta {
            let (u, v, _) = assets::world_to_radar(x, y, 0.0, meta);
            return (u, v);
        }
        let u = ((x - self.min_x) / (self.max_x - self.min_x).max(1.0)).clamp(0.04, 0.96);
        let v = (1.0 - (y - self.min_y) / (self.max_y - self.min_y).max(1.0)).clamp(0.04, 0.96);
        (u, v)
    }

    pub fn has_lower(&self) -> bool {
        self.meta.is_some_and(|m| m.lower_image.is_some())
    }

    pub fn is_on_selected_floor(&self, z: f32, lower_selected: bool) -> bool {
        if let Some(meta) = self.meta {
            if meta.lower_image.is_some() {
                if let Some(max_z) = meta.lower_max_z {
                    return if lower_selected {
                        z < max_z
                    } else {
                        z >= max_z
                    };
                }
            }
        }
        true
    }
}

pub fn paint_radar_texture_or_grid(
    painter: &Painter,
    dest_rect: Rect,
    uv_rect: Rect,
    cache: &mut RadarTextureCache,
    ctx: &Context,
    map_name: &str,
    lower: bool,
) {
    painter.rect_filled(dest_rect, CornerRadius::same(4), BG_WELL);
    if let Some(tex) = cache.get_or_load(ctx, map_name, lower) {
        painter.image(tex.id(), dest_rect, uv_rect, Color32::WHITE);
    } else {
        // Calibrated dark tactical grid fallback
        let grid_col = theme::with_alpha(BORDER_STRONG, 120);
        for i in 1..8 {
            let t = i as f32 / 8.0;
            let x = dest_rect.left() + dest_rect.width() * t;
            let y = dest_rect.top() + dest_rect.height() * t;
            painter.line_segment(
                [pos2(x, dest_rect.top()), pos2(x, dest_rect.bottom())],
                Stroke::new(1.0, grid_col),
            );
            painter.line_segment(
                [pos2(dest_rect.left(), y), pos2(dest_rect.right(), y)],
                Stroke::new(1.0, grid_col),
            );
        }
        painter.text(
            pos2(dest_rect.left() + 10.0, dest_rect.bottom() - 10.0),
            Align2::LEFT_BOTTOM,
            format!("Radar önizleme yok: {map_name}"),
            FontId::monospace(10.5),
            TEXT_DIM,
        );
    }
}

// ---------------------------------------------------------------------------
// Radar View Renderer
// ---------------------------------------------------------------------------

pub fn render(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
) {
    if state.radar.last_map_name != m.map_name {
        state.radar.last_map_name = m.map_name.clone();
        state.radar.pan = egui::Vec2::ZERO;
        state.radar.zoom = 1.0;
        state.radar.lower_floor = false;
    }

    let proj = MapProjector::for_match(m);

    // 1. Controls Toolbar
    theme::compact_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::ui_text("Taraf:", 11.5, TEXT_SECONDARY));
            for (lbl, side) in [
                ("Tümü", None),
                ("CT", Some(TeamSide::CT)),
                ("T", Some(TeamSide::T)),
            ] {
                if theme::tab_chip(ui, lbl, state.radar.side_filter == side).clicked() {
                    state.radar.side_filter = side;
                }
            }

            if proj.has_lower() {
                ui.add_space(6.0);
                theme::hairline_v(ui, 18.0);
                ui.add_space(6.0);
                if theme::tab_chip(ui, "Üst Kat", !state.radar.lower_floor).clicked() {
                    state.radar.lower_floor = false;
                }
                if theme::tab_chip(ui, "Alt Kat", state.radar.lower_floor).clicked() {
                    state.radar.lower_floor = true;
                }
            }

            ui.add_space(6.0);
            theme::hairline_v(ui, 18.0);
            ui.add_space(6.0);
            ui.label(theme::ui_text("Tur:", 11.5, TEXT_SECONDARY));
            let round_txt = state
                .radar
                .selected_round
                .map(|r| format!("R{r}"))
                .unwrap_or_else(|| "Tümü".to_owned());
            ComboBox::from_id_salt("radar_round_combo")
                .width(86.0)
                .selected_text(theme::mono_text(round_txt, 11.5, ACCENT_GOLD))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.radar.selected_round.is_none(), "Tümü")
                        .clicked()
                    {
                        state.radar.selected_round = None;
                    }
                    for r in &m.rounds {
                        if ui
                            .selectable_label(
                                state.radar.selected_round == Some(r.round),
                                format!("R{} ({})", r.round, r.winner.label_tr()),
                            )
                            .clicked()
                        {
                            state.radar.selected_round = Some(r.round);
                        }
                    }
                });

            ui.add_space(6.0);
            ui.checkbox(&mut state.radar.show_kills, "Kill/Ölüm");
            ui.checkbox(&mut state.radar.show_heatmap, "Isı Haritası");
            ui.checkbox(&mut state.radar.show_routes, "Rotalar");
            ui.checkbox(&mut state.radar.show_utility, "Utility");
            ui.checkbox(&mut state.radar.show_bomb, "Bomba");

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::subtle_button(ui, "Görünümü Sıfırla").clicked() {
                    state.radar.pan = egui::Vec2::ZERO;
                    state.radar.zoom = 1.0;
                    state.highlighted_zone = None;
                }
                ui.label(theme::mono_text(
                    format!("{:.1}x", state.radar.zoom),
                    11.5,
                    TEXT_DIM,
                ));
            });
        });
    });

    ui.add_space(8.0);

    // 2. Main Radar Canvas + Side Tactical Summary
    let avail = ui.available_size();
    let side_panel_w = if avail.x >= 960.0 { 280.0 } else { 230.0 };
    let canvas_area_w = (avail.x - side_panel_w - 14.0).max(340.0);
    let square_side = canvas_area_w.min(avail.y.max(420.0)).max(340.0);

    ui.horizontal_top(|ui| {
        // Left: Square Radar Viewport
        Frame::new()
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                let (canvas_rect, resp) =
                    ui.allocate_exact_size(vec2(square_side, square_side), Sense::click_and_drag());

                // Mouse drag pan & wheel zoom
                if resp.dragged() {
                    state.radar.pan += resp.drag_delta();
                }
                if resp.hovered() {
                    let scroll_y = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                    if scroll_y.abs() > 0.1 {
                        let old_zoom = state.radar.zoom;
                        let factor = (1.0 + scroll_y * 0.0022).clamp(0.8, 1.25);
                        let new_zoom = (old_zoom * factor).clamp(1.0, 6.0);
                        if let Some(pointer) = resp.hover_pos() {
                            let rel = pointer - (canvas_rect.center() + state.radar.pan);
                            state.radar.pan -= rel * (new_zoom / old_zoom - 1.0);
                        }
                        state.radar.zoom = new_zoom;
                    }
                }
                // Clamp pan
                let max_pan = square_side * (state.radar.zoom - 1.0) * 0.52 + 40.0;
                state.radar.pan.x = state.radar.pan.x.clamp(-max_pan, max_pan);
                state.radar.pan.y = state.radar.pan.y.clamp(-max_pan, max_pan);

                let map_rect = Rect::from_center_size(
                    canvas_rect.center() + state.radar.pan,
                    vec2(square_side * state.radar.zoom, square_side * state.radar.zoom),
                );
                let uv_full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let p = ui.painter_at(canvas_rect);

                paint_radar_texture_or_grid(
                    &p,
                    map_rect,
                    uv_full,
                    &mut state.radar_cache,
                    ui.ctx(),
                    &m.map_name,
                    state.radar.lower_floor,
                );

                let to_screen = |wx: f32, wy: f32| -> Pos2 {
                    let (u, v) = proj.world_to_uv(wx, wy);
                    pos2(
                        map_rect.left() + u * map_rect.width(),
                        map_rect.top() + v * map_rect.height(),
                    )
                };

                let sp_id = selected_player.map(|sp| sp.steam_id.as_str());

                // Layer 1: Death / Combat Soft Radial Heatmap
                if state.radar.show_heatmap {
                    for k in &m.kills {
                        if !round_and_side_match(k, state, sp_id) {
                            continue;
                        }
                        if !proj.is_on_selected_floor(k.victim_pos[2], state.radar.lower_floor) {
                            continue;
                        }
                        let pos = to_screen(k.victim_pos[0], k.victim_pos[1]);
                        let is_my_death = sp_id == Some(k.victim_steam_id.as_str());
                        let is_my_kill = sp_id == Some(k.attacker_steam_id.as_str());
                        let base_col = if is_my_death {
                            DANGER
                        } else if is_my_kill {
                            GOOD
                        } else {
                            ACCENT_GOLD
                        };
                        let r_outer = if is_my_death || is_my_kill { 22.0 } else { 15.0 };
                        p.circle_filled(pos, r_outer, theme::with_alpha(base_col, 24));
                        p.circle_filled(pos, r_outer * 0.58, theme::with_alpha(base_col, 42));
                        p.circle_filled(pos, r_outer * 0.28, theme::with_alpha(base_col, 85));
                    }
                }

                // Layer 2: Player Routes
                if state.radar.show_routes {
                    if let Some(sp) = selected_player {
                        for rp in &sp.route_paths {
                            if let Some(sel_r) = state.radar.selected_round {
                                if rp.round != sel_r {
                                    continue;
                                }
                            }
                            if let Some(sf) = state.radar.side_filter {
                                if rp.side != sf {
                                    continue;
                                }
                            }
                            let pts: Vec<Pos2> = rp
                                .points
                                .iter()
                                .filter(|pt| proj.is_on_selected_floor(pt.z, state.radar.lower_floor))
                                .map(|pt| to_screen(pt.x, pt.y))
                                .collect();
                            if pts.len() >= 2 {
                                let col = theme::with_alpha(theme::side_color(rp.side), 115);
                                p.line(pts.clone(), Stroke::new(1.5, col));
                                p.circle_filled(pts[0], 2.5, col);
                            }
                        }
                    }
                }

                // Hover detection tracking
                let hover_pos = resp.hover_pos();
                let mut hover_tip: Option<String> = None;

                // Layer 3: Utility Markers
                if state.radar.show_utility {
                    for u in &m.utility_events {
                        if let Some(sel_r) = state.radar.selected_round {
                            if u.round != sel_r {
                                continue;
                            }
                        }
                        if let Some(sf) = state.radar.side_filter {
                            if u.thrower_side != sf {
                                continue;
                            }
                        }
                        if !proj.is_on_selected_floor(u.pos[2], state.radar.lower_floor) {
                            continue;
                        }
                        let pos = to_screen(u.pos[0], u.pos[1]);
                        match u.kind {
                            UtilityKind::Smoke => {
                                p.circle_filled(
                                    pos,
                                    9.5,
                                    theme::with_alpha(Color32::from_rgb(0x94, 0xA0, 0xB4), 70),
                                );
                                p.circle_stroke(pos, 9.5, Stroke::new(1.2, TEXT_SECONDARY));
                            }
                            UtilityKind::Flash => {
                                p.circle_filled(pos, 3.8, theme::with_alpha(ACCENT_GOLD, 190));
                                p.line_segment(
                                    [pos2(pos.x - 6.0, pos.y), pos2(pos.x + 6.0, pos.y)],
                                    Stroke::new(1.1, ACCENT_GOLD),
                                );
                                p.line_segment(
                                    [pos2(pos.x, pos.y - 6.0), pos2(pos.x, pos.y + 6.0)],
                                    Stroke::new(1.1, ACCENT_GOLD),
                                );
                            }
                            UtilityKind::HeGrenade => {
                                p.circle_stroke(pos, 7.0, Stroke::new(1.4, T_SAND));
                                p.circle_filled(pos, 3.0, T_SAND);
                            }
                            UtilityKind::Molotov | UtilityKind::Incendiary => {
                                p.circle_filled(pos, 8.5, theme::with_alpha(DANGER, 55));
                                p.circle_stroke(pos, 8.5, Stroke::new(1.2, T_SAND));
                            }
                            UtilityKind::Decoy => {
                                p.circle_stroke(pos, 4.0, Stroke::new(1.0, TEXT_DIM));
                            }
                        }
                        if hover_pos.is_some_and(|hp| hp.distance(pos) <= 9.0) {
                            hover_tip = Some(format!(
                                "R{} · {:.1}s · {}\nBölge: {}\nKör: {} düşman / {} takım | Hasar: {}",
                                u.round,
                                u.time_sec,
                                u.kind.label_tr(),
                                u.zone,
                                u.enemies_blinded,
                                u.teammates_blinded,
                                u.damage_dealt
                            ));
                        }
                    }
                }

                // Layer 4: Bomb Plant Positions
                if state.radar.show_bomb {
                    for r in &m.rounds {
                        if let Some(sel_r) = state.radar.selected_round {
                            if r.round != sel_r {
                                continue;
                            }
                        }
                        if let Some(bp) = r.bomb_plant_pos {
                            if !proj.is_on_selected_floor(bp[2], state.radar.lower_floor) {
                                continue;
                            }
                            let pos = to_screen(bp[0], bp[1]);
                            let col = if r.bomb_defused {
                                CT_BLUE
                            } else if r.bomb_exploded {
                                DANGER
                            } else {
                                ACCENT_GOLD
                            };
                            let d = 6.5;
                            let diamond = vec![
                                pos2(pos.x, pos.y - d),
                                pos2(pos.x + d, pos.y),
                                pos2(pos.x, pos.y + d),
                                pos2(pos.x - d, pos.y),
                            ];
                            p.add(egui::Shape::convex_polygon(
                                diamond,
                                theme::with_alpha(col, 90),
                                Stroke::new(1.5, col),
                            ));
                            if let Some(site) = &r.bomb_site {
                                p.text(
                                    pos2(pos.x + 8.0, pos.y),
                                    Align2::LEFT_CENTER,
                                    format!("C4:{site}"),
                                    FontId::monospace(9.5),
                                    col,
                                );
                            }
                            if hover_pos.is_some_and(|hp| hp.distance(pos) <= 10.0) {
                                hover_tip = Some(format!(
                                    "R{} Bomba Kurulumu ({})\nSüre: {:.1}s",
                                    r.round,
                                    r.bomb_site.as_deref().unwrap_or("?"),
                                    r.bomb_plant_time_sec.unwrap_or(0.0)
                                ));
                            }
                        }
                    }
                }

                // Layer 5: Kill Vectors & Death Pins
                if state.radar.show_kills {
                    for k in &m.kills {
                        if !round_and_side_match(k, state, sp_id) {
                            continue;
                        }
                        let on_floor =
                            proj.is_on_selected_floor(k.victim_pos[2], state.radar.lower_floor);
                        let alpha: u8 = if on_floor { 230 } else { 45 };

                        let a_pos = to_screen(k.attacker_pos[0], k.attacker_pos[1]);
                        let v_pos = to_screen(k.victim_pos[0], k.victim_pos[1]);

                        let is_my_kill = sp_id == Some(k.attacker_steam_id.as_str());
                        let is_my_death = sp_id == Some(k.victim_steam_id.as_str());

                        let vec_col = if is_my_kill {
                            theme::with_alpha(GOOD, alpha)
                        } else if is_my_death {
                            theme::with_alpha(DANGER, alpha)
                        } else {
                            theme::with_alpha(TEXT_SECONDARY, alpha / 2)
                        };

                        p.line_segment(
                            [a_pos, v_pos],
                            Stroke::new(if is_my_kill || is_my_death { 1.8 } else { 1.0 }, vec_col),
                        );
                        // Attacker dot
                        p.circle_filled(
                            a_pos,
                            if is_my_kill { 4.2 } else { 2.8 },
                            theme::with_alpha(theme::side_color(k.attacker_side), alpha),
                        );
                        if k.headshot && is_my_kill {
                            p.circle_stroke(a_pos, 6.2, Stroke::new(1.1, ACCENT_GOLD));
                        }

                        // Victim X pin
                        let xr = if is_my_death { 4.5 } else { 3.2 };
                        let x_col = if is_my_death {
                            theme::with_alpha(DANGER, alpha)
                        } else {
                            theme::with_alpha(theme::side_color(k.victim_side), alpha)
                        };
                        p.line_segment(
                            [pos2(v_pos.x - xr, v_pos.y - xr), pos2(v_pos.x + xr, v_pos.y + xr)],
                            Stroke::new(1.6, x_col),
                        );
                        p.line_segment(
                            [pos2(v_pos.x - xr, v_pos.y + xr), pos2(v_pos.x + xr, v_pos.y - xr)],
                            Stroke::new(1.6, x_col),
                        );

                        if hover_pos
                            .is_some_and(|hp| hp.distance(v_pos) <= 9.0 || hp.distance(a_pos) <= 8.0)
                        {
                            let mut tags = Vec::new();
                            if k.headshot {
                                tags.push("HS");
                            }
                            if k.through_smoke {
                                tags.push("Smoke");
                            }
                            if k.wallbang {
                                tags.push("Wallbang");
                            }
                            if k.is_opening {
                                tags.push("Açılış");
                            }
                            if k.is_trade {
                                tags.push("Trade");
                            }
                            let tag_str = if tags.is_empty() {
                                String::new()
                            } else {
                                format!("\nEtiketler: {}", tags.join(", "))
                            };
                            hover_tip = Some(format!(
                                "R{} · {:.1}s · {}\n{} → {} ({})\nMesafe: {:.0} u{}",
                                k.round,
                                k.time_sec,
                                k.victim_zone,
                                k.attacker_name,
                                k.victim_name,
                                k.weapon,
                                k.distance_units,
                                tag_str
                            ));
                        }
                    }
                }

                // Zone highlight callout banner
                if let Some(hz) = &state.highlighted_zone {
                    let banner = Rect::from_min_size(
                        pos2(canvas_rect.left() + 10.0, canvas_rect.top() + 10.0),
                        vec2(190.0, 24.0),
                    );
                    p.rect_filled(banner, CornerRadius::same(4), theme::with_alpha(BG_PANEL, 230));
                    p.rect_stroke(
                        banner,
                        CornerRadius::same(4),
                        Stroke::new(1.0, ACCENT_GOLD),
                        StrokeKind::Inside,
                    );
                    p.text(
                        banner.center(),
                        Align2::CENTER_CENTER,
                        format!("Odak Bölge: {hz}"),
                        FontId::proportional(11.5),
                        ACCENT_GOLD,
                    );
                }

                if let Some(tip) = hover_tip {
                    resp.on_hover_text(tip);
                } else {
                    resp.on_hover_text("Sürükle: Kaydır  |  Tekerlek: Yakınlaştır");
                }
            });

        ui.add_space(6.0);

        // Right: Legend & Zone Analytics Card
        ui.allocate_ui_with_layout(
            vec2(side_panel_w, square_side),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(side_panel_w);
                ScrollArea::vertical()
                    .id_salt("radar_side_scroll")
                    .max_height(square_side)
                    .show(ui, |ui| {
                        render_radar_sidebar(ui, state, m, selected_player);
                    });
            },
        );
    });
}

fn round_and_side_match(k: &KillEvent, state: &UiState, sp_id: Option<&str>) -> bool {
    if let Some(sel_r) = state.radar.selected_round {
        if k.round != sel_r {
            return false;
        }
    }
    if let Some(sf) = state.radar.side_filter {
        let matches_player_side = if let Some(pid) = sp_id {
            (k.attacker_steam_id == pid && k.attacker_side == sf)
                || (k.victim_steam_id == pid && k.victim_side == sf)
        } else {
            k.attacker_side == sf || k.victim_side == sf
        };
        if !matches_player_side {
            return false;
        }
    }
    true
}

fn render_radar_sidebar(
    ui: &mut Ui,
    state: &mut UiState,
    m: &MatchRecord,
    selected_player: Option<&PlayerMatchStats>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Harita Göstergeleri", None);
        ui.add_space(6.0);

        for (lbl, col) in [
            ("Seçili Oyuncu Kill Vektörü", GOOD),
            ("Seçili Oyuncu Ölüm Noktası (×)", DANGER),
            ("CT Tarafı / Smoke & C4 İmha", CT_BLUE),
            ("T Tarafı / HE & Yanıcı", T_SAND),
            ("Bomba / Hedef Odak", ACCENT_GOLD),
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, col);
                ui.label(theme::ui_text(lbl, 11.5, TEXT_SECONDARY));
            });
        }
    });

    ui.add_space(8.0);

    // Zone breakdown for inspected player
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_header(ui, "Bölge Yoğunluğu", Some("Kill & Ölüm dağılımı"));
        ui.add_space(6.0);

        let sp_id = selected_player.map(|p| p.steam_id.as_str());
        let mut zone_stats: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for k in &m.kills {
            if !round_and_side_match(k, state, sp_id) {
                continue;
            }
            let z = if k.victim_zone.is_empty() {
                "Diğer".to_owned()
            } else {
                k.victim_zone.clone()
            };
            let entry = zone_stats.entry(z).or_insert((0, 0));
            if sp_id.is_none_or(|id| k.attacker_steam_id == id) {
                entry.0 += 1;
            }
            if sp_id.is_none_or(|id| k.victim_steam_id == id) {
                entry.1 += 1;
            }
        }

        let mut rows: Vec<(String, u32, u32)> = zone_stats
            .into_iter()
            .map(|(z, (k, d))| (z, k, d))
            .collect();
        rows.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)));

        if rows.is_empty() {
            ui.label(theme::ui_text("Bölge olayı yok.", 11.5, TEXT_DIM));
        } else {
            for (zone, kills, deaths) in rows.into_iter().take(10) {
                let is_hl = state.highlighted_zone.as_deref() == Some(zone.as_str());
                let row_resp = Frame::new()
                    .fill(if is_hl {
                        theme::with_alpha(ACCENT_GOLD, 24)
                    } else {
                        BG_WELL
                    })
                    .stroke(Stroke::new(1.0, if is_hl { ACCENT_GOLD } else { BORDER }))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(theme::ui_text(&zone, 11.5, TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(theme::mono_text(format!("{deaths}Ö"), 11.0, DANGER));
                                ui.label(theme::mono_text("/", 11.0, TEXT_DIM));
                                ui.label(theme::mono_text(format!("{kills}K"), 11.0, GOOD));
                            });
                        });
                    })
                    .response
                    .interact(Sense::click());
                if row_resp.clicked() {
                    state.highlighted_zone = if is_hl { None } else { Some(zone) };
                }
                ui.add_space(3.0);
            }
        }
    });
}
