use crate::model::{BuyType, RuleState, RuleStatus, Severity, TeamSide};
use chrono::{DateTime, Local};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui,
    Vec2, Visuals, pos2, vec2,
};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Core Swiss-Engineered Obsidian Telemetry Palette
// ---------------------------------------------------------------------------

pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x11);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x12, 0x15, 0x1C);
pub const BG_WELL: Color32 = Color32::from_rgb(0x0E, 0x11, 0x17);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x18, 0x1C, 0x26);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x1C, 0x22, 0x30);

pub const BORDER: Color32 = Color32::from_rgb(0x1F, 0x24, 0x30);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x2D, 0x35, 0x48);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF4);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x94, 0xA0, 0xB4);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x5A, 0x65, 0x7A);

pub const ACCENT_GOLD: Color32 = Color32::from_rgb(0xE5, 0xA9, 0x3B);
pub const CT_BLUE: Color32 = Color32::from_rgb(0x4A, 0x9E, 0xFF);
pub const T_SAND: Color32 = Color32::from_rgb(0xE0, 0x8A, 0x3C);

pub const GOOD: Color32 = Color32::from_rgb(0x34, 0xC7, 0x7B);
pub const WARN: Color32 = Color32::from_rgb(0xE5, 0xA9, 0x3B);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x53, 0x53);

pub const RADIUS_CARD: u8 = 5;
pub const RADIUS_SMALL: u8 = 4;

#[inline]
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { ((x as f32) + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

// ---------------------------------------------------------------------------
// Fonts & Theme Setup
// ---------------------------------------------------------------------------

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut prop_candidates: Vec<(&str, &str)> = Vec::new();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "win_segoe_ui".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        prop_candidates.push(("win_segoe_ui", "segoeui"));
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\arial.ttf") {
        fonts
            .font_data
            .insert("win_arial".to_owned(), Arc::new(FontData::from_owned(bytes)));
        prop_candidates.push(("win_arial", "arial"));
    }

    if let Some(prop_list) = fonts.families.get_mut(&FontFamily::Proportional) {
        for (idx, (key, _)) in prop_candidates.iter().enumerate() {
            prop_list.insert(idx, (*key).to_owned());
        }
    }

    let mut mono_candidates: Vec<&str> = Vec::new();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\CascadiaMono.ttf") {
        fonts.font_data.insert(
            "win_cascadia_mono".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        mono_candidates.push("win_cascadia_mono");
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "win_consola".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        mono_candidates.push("win_consola");
    }

    if let Some(mono_list) = fonts.families.get_mut(&FontFamily::Monospace) {
        for (idx, key) in mono_candidates.iter().enumerate() {
            mono_list.insert(idx, (*key).to_owned());
        }
        // Append proportional Turkish font as last fallback for monospace labels containing TR glyphs.
        for (key, _) in &prop_candidates {
            mono_list.push((*key).to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = Color32::from_rgb(0x14, 0x18, 0x20);
    visuals.text_edit_bg_color = Some(BG_WELL);
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(TEXT_SECONDARY);
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = DANGER;
    visuals.hyperlink_color = CT_BLUE;

    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.slider_trailing_fill = true;

    visuals.selection.bg_fill = with_alpha(ACCENT_GOLD, 44);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_GOLD);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = BG_WELL;
    visuals.widgets.inactive.weak_bg_fill = BG_PANEL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_GOLD);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT_GOLD);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_ACTIVE;
    visuals.widgets.open.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_SMALL);
    visuals.widgets.open.expansion = 0.0;

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.window_margin = Margin::same(12);
        style.spacing.menu_margin = Margin::same(8);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size = vec2(32.0, 24.0);
        style.spacing.combo_width = 160.0;
        style.spacing.text_edit_width = 200.0;
        style.animation_time = 0.10;

        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(16.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(12.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );
    });
}

// ---------------------------------------------------------------------------
// Frame & Layout Primitives
// ---------------------------------------------------------------------------

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(13))
}

/// Renders two strictly bounded side-by-side columns using exact `max_rect` scopes
/// so inner cards calling `ui.set_width(ui.available_width())` never overflow or squeeze siblings.
pub fn split_2(
    ui: &mut Ui,
    left_ratio: f32,
    gap: f32,
    left_fn: impl FnOnce(&mut Ui),
    right_fn: impl FnOnce(&mut Ui),
) {
    let (mut left_ui, mut right_ui, top_left, total_w) = split_2_uis(ui, left_ratio, gap);
    left_fn(&mut left_ui);
    let left_h = (left_ui.min_rect().bottom() - top_left.y).max(0.0);
    right_fn(&mut right_ui);
    let right_h = (right_ui.min_rect().bottom() - top_left.y).max(0.0);
    let used = Rect::from_min_size(top_left, vec2(total_w, left_h.max(right_h)));
    ui.advance_cursor_after_rect(used);
}

/// Same as `split_2`, passing a single closure `(left_ui, right_ui)` so callers can sequentially
/// borrow `&mut state` and `&mut actions` without split-closure conflicts.
pub fn split_2_seq(
    ui: &mut Ui,
    left_ratio: f32,
    gap: f32,
    render: impl FnOnce(&mut Ui, &mut Ui),
) {
    let (mut left_ui, mut right_ui, top_left, total_w) = split_2_uis(ui, left_ratio, gap);
    render(&mut left_ui, &mut right_ui);
    let left_h = (left_ui.min_rect().bottom() - top_left.y).max(0.0);
    let right_h = (right_ui.min_rect().bottom() - top_left.y).max(0.0);
    let used = Rect::from_min_size(top_left, vec2(total_w, left_h.max(right_h)));
    ui.advance_cursor_after_rect(used);
}

fn split_2_uis(ui: &mut Ui, left_ratio: f32, gap: f32) -> (Ui, Ui, eframe::egui::Pos2, f32) {
    let total_w = ui.available_width().max(2.0);
    let left_w = ((total_w - gap) * left_ratio).floor().max(120.0);
    let right_w = (total_w - gap - left_w).max(120.0);
    let top_left = ui.cursor().min;
    let bottom_limit = ui.max_rect().bottom().max(top_left.y + 4000.0);

    let left_rect = Rect::from_min_max(top_left, pos2(top_left.x + left_w, bottom_limit));
    let right_rect = Rect::from_min_max(
        pos2(top_left.x + left_w + gap, top_left.y),
        pos2(top_left.x + left_w + gap + right_w, bottom_limit),
    );

    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    left_ui.set_width(left_w);
    left_ui.set_max_width(left_w);

    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    right_ui.set_width(right_w);
    right_ui.set_max_width(right_w);

    (left_ui, right_ui, top_left, total_w)
}

/// Renders an exact-width row of `cols` equal columns with `gap` spacing between them.
pub fn equal_row<T>(
    ui: &mut Ui,
    items: &[T],
    gap: f32,
    mut render_item: impl FnMut(&mut Ui, usize, &T, f32),
) {
    if items.is_empty() {
        return;
    }
    let total_w = ui.available_width().max(1.0);
    let n = items.len();
    let col_w = ((total_w - gap * (n as f32 - 1.0)) / n as f32).floor().max(80.0);
    let top_left = ui.cursor().min;
    let bottom_limit = ui.max_rect().bottom().max(top_left.y + 4000.0);
    let mut max_h = 0.0_f32;

    for (i, item) in items.iter().enumerate() {
        let x = top_left.x + i as f32 * (col_w + gap);
        let col_rect = Rect::from_min_max(pos2(x, top_left.y), pos2(x + col_w, bottom_limit));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(col_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_width(col_w);
        child.set_max_width(col_w);
        render_item(&mut child, i, item, col_w);
        max_h = max_h.max(child.min_rect().bottom() - top_left.y);
    }

    let used = Rect::from_min_size(top_left, vec2(total_w, max_h.max(0.0)));
    ui.advance_cursor_after_rect(used);
}

pub fn compact_card_frame() -> Frame {
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SMALL))
        .inner_margin(Margin::symmetric(10, 8))
}

pub fn well_frame() -> Frame {
    Frame::new()
        .fill(BG_WELL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SMALL))
        .inner_margin(Margin::same(10))
}

pub fn hairline_h(ui: &mut Ui) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0, BORDER));
}

pub fn hairline_v(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter()
        .line_segment([rect.center_top(), rect.center_bottom()], Stroke::new(1.0, BORDER));
}

#[inline]
pub fn mono_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(FontId::monospace(size))
        .color(color)
}

#[inline]
pub fn ui_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(FontId::proportional(size))
        .color(color)
}

pub fn section_header(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.horizontal(|ui| {
        let (bar_rect, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(1), ACCENT_GOLD);
        ui.label(ui_text(title, 13.5, TEXT_PRIMARY).strong());
        if let Some(sub) = subtitle {
            ui.label(ui_text(sub, 11.5, TEXT_DIM));
        }
    });
}

pub fn badge(ui: &mut Ui, label: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, with_alpha(fg, 90)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(ui_text(label, 10.5, fg).strong());
        });
}

pub fn mono_badge(ui: &mut Ui, label: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, with_alpha(fg, 80)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(mono_text(label, 11.0, fg).strong());
        });
}

pub fn accent_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(ui_text(label, 12.0, ACCENT_GOLD).strong())
            .fill(with_alpha(ACCENT_GOLD, 24))
            .stroke(Stroke::new(1.0, with_alpha(ACCENT_GOLD, 160)))
            .corner_radius(CornerRadius::same(RADIUS_SMALL)),
    )
}

pub fn subtle_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(ui_text(label, 12.0, TEXT_PRIMARY))
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(CornerRadius::same(RADIUS_SMALL)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(ui_text(label, 12.0, DANGER).strong())
            .fill(with_alpha(DANGER, 22))
            .stroke(Stroke::new(1.0, with_alpha(DANGER, 150)))
            .corner_radius(CornerRadius::same(RADIUS_SMALL)),
    )
}

pub fn tab_chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let (fill, stroke, text_col) = if active {
        (
            with_alpha(ACCENT_GOLD, 26),
            Stroke::new(1.0, ACCENT_GOLD),
            ACCENT_GOLD,
        )
    } else {
        (BG_WELL, Stroke::new(1.0, BORDER), TEXT_SECONDARY)
    };
    ui.add(
        egui::Button::new(ui_text(label, 12.0, text_col).strong())
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(RADIUS_SMALL)),
    )
}

pub fn kpi_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    value_text: &str,
    value_color: Color32,
    delta_text: Option<&str>,
    delta_color: Color32,
    sub_text: Option<&str>,
) {
    ui.allocate_ui_with_layout(
        vec2(width, 76.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            Frame::new()
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .inner_margin(Margin::symmetric(11, 9))
                .show(ui, |ui| {
                    ui.set_min_width((width - 24.0).max(40.0));
                    ui.set_min_height(56.0);
                    ui.horizontal(|ui| {
                        ui.label(ui_text(label, 10.5, TEXT_DIM).strong());
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if let Some(d) = delta_text {
                                    ui.label(mono_text(d, 10.5, delta_color).strong());
                                }
                            },
                        );
                    });
                    ui.add_space(2.0);
                    ui.label(mono_text(value_text, 20.0, value_color).strong());
                    if let Some(sub) = sub_text {
                        ui.label(ui_text(sub, 10.5, TEXT_SECONDARY));
                    }
                });
        },
    );
}

pub fn paint_progress_bar(
    ui: &mut Ui,
    width: f32,
    height: f32,
    frac: f32,
    fill: Color32,
    track: Color32,
) {
    let frac = frac.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(10.0), height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), track);
    if frac > 0.005 {
        let filled = Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
        p.rect_filled(filled, CornerRadius::same(2), fill);
    }
}

pub fn paint_coach_micro_bar(
    ui: &mut Ui,
    width: f32,
    current: f32,
    baseline: Option<f32>,
    target: f32,
    unit: &str,
    accent: Color32,
) {
    let max_val = current
        .max(target)
        .max(baseline.unwrap_or(0.0))
        .max(1.0)
        * 1.15;
    let bar_h = 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(60.0), bar_h + 14.0), Sense::hover());
    let track = Rect::from_min_size(pos2(rect.left(), rect.top() + 3.0), vec2(rect.width(), bar_h));
    let p = ui.painter();

    p.rect_filled(track, CornerRadius::same(2), BG_WELL);
    p.rect_stroke(
        track,
        CornerRadius::same(2),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );

    let cur_frac = (current / max_val).clamp(0.0, 1.0);
    let fill_rect = Rect::from_min_size(track.min, vec2(track.width() * cur_frac, track.height()));
    p.rect_filled(fill_rect, CornerRadius::same(2), with_alpha(accent, 190));

    if let Some(base) = baseline {
        let bx = track.left() + track.width() * (base / max_val).clamp(0.0, 1.0);
        p.line_segment(
            [pos2(bx, track.top() - 2.0), pos2(bx, track.bottom() + 2.0)],
            Stroke::new(1.5, TEXT_SECONDARY),
        );
    }

    let tx = track.left() + track.width() * (target / max_val).clamp(0.0, 1.0);
    p.line_segment(
        [pos2(tx, track.top() - 3.0), pos2(tx, track.bottom() + 3.0)],
        Stroke::new(2.0, GOOD),
    );

    let base_str = baseline
        .map(|b| format!("Baz: {b:.1}{unit}"))
        .unwrap_or_else(|| "Baz: —".to_string());
    let caption = format!("Mevcut: {current:.1}{unit}   |   {base_str}   |   Hedef: {target:.1}{unit}");
    p.text(
        pos2(rect.left(), track.bottom() + 2.0),
        Align2::LEFT_TOP,
        caption,
        FontId::monospace(10.0),
        TEXT_SECONDARY,
    );

    resp.on_hover_text(format!(
        "Mevcut: {current:.2}{unit}\n{base_str}\nHedef: {target:.2}{unit}"
    ));
}

// ---------------------------------------------------------------------------
// Vector Icons & Brand Logo (Zero Emoji)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavIconKind {
    Home,
    Matches,
    Analysis,
    Growth,
    Live,
    Squad,
    Settings,
}

pub fn paint_tracer_logo(painter: &Painter, center: Pos2, size: f32) {
    let r = size * 0.5;
    let ring = Stroke::new(1.4, ACCENT_GOLD);
    let dim_stroke = Stroke::new(1.1, with_alpha(ACCENT_GOLD, 160));
    painter.rect_stroke(
        Rect::from_center_size(center, Vec2::splat(size)),
        CornerRadius::same(4),
        Stroke::new(1.2, BORDER_STRONG),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(size)),
        CornerRadius::same(4),
        with_alpha(ACCENT_GOLD, 18),
    );
    // Sharp crosshair ticks
    painter.line_segment([pos2(center.x - r * 0.72, center.y), pos2(center.x - r * 0.35, center.y)], dim_stroke);
    painter.line_segment([pos2(center.x + r * 0.35, center.y), pos2(center.x + r * 0.72, center.y)], dim_stroke);
    painter.line_segment([pos2(center.x, center.y + r * 0.35), pos2(center.x, center.y + r * 0.72)], dim_stroke);
    // Geometric T-reticle
    painter.line_segment(
        [pos2(center.x - r * 0.45, center.y - r * 0.32), pos2(center.x + r * 0.45, center.y - r * 0.32)],
        Stroke::new(2.0, ACCENT_GOLD),
    );
    painter.line_segment(
        [pos2(center.x, center.y - r * 0.32), pos2(center.x, center.y + r * 0.32)],
        ring,
    );
}

pub fn paint_nav_icon(painter: &Painter, center: Pos2, kind: NavIconKind, color: Color32) {
    let s = Stroke::new(1.4, color);
    match kind {
        NavIconKind::Home => {
            let d = 2.6;
            let sz = vec2(4.2, 4.2);
            painter.rect_stroke(Rect::from_center_size(pos2(center.x - d, center.y - d), sz), CornerRadius::same(1), s, StrokeKind::Inside);
            painter.rect_stroke(Rect::from_center_size(pos2(center.x + d, center.y - d), sz), CornerRadius::same(1), s, StrokeKind::Inside);
            painter.rect_stroke(Rect::from_center_size(pos2(center.x - d, center.y + d), sz), CornerRadius::same(1), s, StrokeKind::Inside);
            painter.rect_stroke(Rect::from_center_size(pos2(center.x + d, center.y + d), sz), CornerRadius::same(1), s, StrokeKind::Inside);
        }
        NavIconKind::Matches => {
            for dy in [-4.0, 0.0, 4.0] {
                painter.circle_filled(pos2(center.x - 4.8, center.y + dy), 1.1, color);
                painter.line_segment(
                    [pos2(center.x - 2.0, center.y + dy), pos2(center.x + 5.5, center.y + dy)],
                    s,
                );
            }
        }
        NavIconKind::Analysis => {
            painter.circle_stroke(center, 4.5, s);
            painter.line_segment([pos2(center.x - 6.8, center.y), pos2(center.x - 2.2, center.y)], s);
            painter.line_segment([pos2(center.x + 2.2, center.y), pos2(center.x + 6.8, center.y)], s);
            painter.line_segment([pos2(center.x, center.y - 6.8), pos2(center.x, center.y - 2.2)], s);
            painter.line_segment([pos2(center.x, center.y + 2.2), pos2(center.x, center.y + 6.8)], s);
        }
        NavIconKind::Growth => {
            let pts = vec![
                pos2(center.x - 6.0, center.y + 4.0),
                pos2(center.x - 2.0, center.y + 0.5),
                pos2(center.x + 1.5, center.y + 2.0),
                pos2(center.x + 6.0, center.y - 4.5),
            ];
            painter.line(pts, s);
            painter.circle_filled(pos2(center.x + 6.0, center.y - 4.5), 1.6, color);
        }
        NavIconKind::Live => {
            painter.circle_stroke(center, 5.5, Stroke::new(1.2, with_alpha(color, 130)));
            painter.circle_filled(center, 2.4, color);
        }
        NavIconKind::Squad => {
            let top = pos2(center.x, center.y - 4.5);
            let bl = pos2(center.x - 5.0, center.y + 4.0);
            let br = pos2(center.x + 5.0, center.y + 4.0);
            painter.line_segment([top, bl], Stroke::new(1.1, with_alpha(color, 160)));
            painter.line_segment([top, br], Stroke::new(1.1, with_alpha(color, 160)));
            painter.line_segment([bl, br], Stroke::new(1.1, with_alpha(color, 160)));
            painter.circle_filled(top, 2.0, color);
            painter.circle_filled(bl, 2.0, color);
            painter.circle_filled(br, 2.0, color);
        }
        NavIconKind::Settings => {
            for (dy, knob_x) in [(-4.0, -2.2), (0.0, 2.4), (4.0, -1.0)] {
                painter.line_segment(
                    [pos2(center.x - 6.0, center.y + dy), pos2(center.x + 6.0, center.y + dy)],
                    Stroke::new(1.2, with_alpha(color, 170)),
                );
                painter.circle_filled(pos2(center.x + knob_x, center.y + dy), 1.9, color);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Domain Semantic Helpers & Formatters
// ---------------------------------------------------------------------------

pub fn rating_color(rating: f32) -> Color32 {
    if rating >= 1.15 {
        GOOD
    } else if rating >= 0.95 {
        TEXT_PRIMARY
    } else if rating >= 0.80 {
        WARN
    } else {
        DANGER
    }
}

pub fn severity_color(sev: Severity) -> Color32 {
    match sev {
        Severity::Info => CT_BLUE,
        Severity::Medium => WARN,
        Severity::High => T_SAND,
        Severity::Critical => DANGER,
    }
}

pub fn rule_state_colors(state: RuleState) -> (Color32, Color32) {
    match state {
        RuleState::New => (CT_BLUE, with_alpha(CT_BLUE, 28)),
        RuleState::Improving => (GOOD, with_alpha(GOOD, 28)),
        RuleState::Chronic => (T_SAND, with_alpha(T_SAND, 28)),
        RuleState::Escalated => (DANGER, with_alpha(DANGER, 32)),
        RuleState::Resolved => (GOOD, with_alpha(GOOD, 32)),
        RuleState::Cooldown => (TEXT_SECONDARY, with_alpha(TEXT_SECONDARY, 24)),
    }
}

pub fn rule_status_color(status: RuleStatus) -> Color32 {
    match status {
        RuleStatus::Pass => GOOD,
        RuleStatus::Warn => WARN,
        RuleStatus::Fail => DANGER,
    }
}

pub fn side_color(side: TeamSide) -> Color32 {
    match side {
        TeamSide::CT => CT_BLUE,
        TeamSide::T => T_SAND,
        TeamSide::Unknown => TEXT_DIM,
    }
}

pub fn buy_type_color(buy: BuyType) -> Color32 {
    match buy {
        BuyType::FullBuy => GOOD,
        BuyType::AntiEco => CT_BLUE,
        BuyType::Force => T_SAND,
        BuyType::Eco => TEXT_DIM,
        BuyType::Pistol => ACCENT_GOLD,
    }
}

pub fn format_unix_tr(ts: i64) -> String {
    if ts <= 0 {
        return "—".to_string();
    }
    match DateTime::from_timestamp(ts, 0) {
        Some(utc) => {
            let local = utc.with_timezone(&Local);
            local.format("%d.%m.%Y %H:%M").to_string()
        }
        None => "—".to_string(),
    }
}

pub fn format_duration(secs: f32) -> String {
    if secs <= 0.0 {
        return "—".to_string();
    }
    let total = secs.round() as u32;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

pub fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}
